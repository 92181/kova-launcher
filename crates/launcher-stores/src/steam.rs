use crate::provider::{PreparedLaunch, StorefrontProvider};
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use keyvalues_parser::{Obj, Vdf, Value};
use launcher_core::{
    DownloadStatus, DownloadTask, GameId, GameLaunchConfig, GameRecord, InstallState,
    LibraryStore, PlatformSupport, Storefront,
};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use tracing::debug;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamLoginUser {
    pub steam_id_64: String,
    pub account_name: String,
    pub persona_name: String,
    pub most_recent: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamAppManifest {
    pub app_id: String,
    pub name: String,
    pub install_dir: String,
    pub state_flags: u64,
    pub size_on_disk: u64,
    pub bytes_downloaded: u64,
    pub bytes_to_download: u64,
}

impl SteamAppManifest {
    pub fn is_fully_installed(&self) -> bool {
        (self.state_flags & 4) != 0 && !self.is_downloading()
    }

    pub fn is_downloading(&self) -> bool {
        (self.state_flags & 1024) != 0
            || (self.bytes_to_download > 0 && self.bytes_downloaded < self.bytes_to_download)
    }

    pub fn needs_update(&self) -> bool {
        (self.state_flags & 2) != 0
    }
}

pub struct SteamAdapter {
    store: LibraryStore,
}

impl SteamAdapter {
    pub fn new(store: LibraryStore) -> Self {
        Self { store }
    }

    pub fn locate_steam_root(&self) -> Option<PathBuf> {
        let cfg = self.store.config();
        if let Some(custom) = cfg.steam.custom_steam_path
            && custom.exists()
        {
            return Some(custom);
        }

        #[cfg(target_os = "windows")]
        {
            if let Some(reg_path) = read_windows_steam_path()
                && reg_path.exists()
            {
                return Some(reg_path);
            }
            let fallback = PathBuf::from(r"C:\Program Files (x86)\Steam");
            if fallback.exists() {
                return Some(fallback);
            }
        }

        #[cfg(target_os = "linux")]
        {
            if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
                for rel in [
                    ".local/share/Steam",
                    ".steam/steam",
                    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
                ] {
                    let candidate = home.join(rel);
                    if candidate.exists() {
                        return Some(candidate);
                    }
                }
            }
        }

        None
    }

    pub fn discover_login_users(&self) -> Vec<SteamLoginUser> {
        let Some(root) = self.locate_steam_root() else {
            return Vec::new();
        };
        let path = root.join("config").join("loginusers.vdf");
        let Ok(content) = std::fs::read_to_string(&path) else {
            return Vec::new();
        };
        parse_login_users(&content).unwrap_or_default()
    }

    pub fn discover_library_folders(&self) -> Vec<PathBuf> {
        let Some(root) = self.locate_steam_root() else {
            return Vec::new();
        };
        let vdf_path = root.join("steamapps").join("libraryfolders.vdf");
        let mut folders = vec![root.clone()];
        if let Ok(content) = std::fs::read_to_string(&vdf_path)
            && let Ok(parsed) = parse_library_folders(&content)
        {
            for path in parsed {
                if !folders.iter().any(|existing| existing == &path) {
                    folders.push(path);
                }
            }
        }
        folders
    }

    pub fn scan_local_manifests(&self) -> Vec<(PathBuf, SteamAppManifest)> {
        let mut results = Vec::new();
        for library in self.discover_library_folders() {
            let steamapps = library.join("steamapps");
            let Ok(entries) = std::fs::read_dir(&steamapps) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if name.starts_with("appmanifest_")
                    && name.ends_with(".acf")
                    && let Ok(content) = std::fs::read_to_string(&path)
                {
                    match parse_app_manifest(&content) {
                        Ok(manifest) => results.push((steamapps.clone(), manifest)),
                        Err(err) => {
                            debug!("Skipping malformed ACF {}: {err}", path.display());
                        }
                    }
                }
            }
        }
        results
    }

    pub fn poll_active_downloads(&self) -> Vec<DownloadTask> {
        let mut tasks = Vec::new();
        for (steamapps, manifest) in self.scan_local_manifests() {
            if manifest.is_downloading() {
                let game_id = GameId::new(Storefront::Steam, manifest.app_id.clone());
                tasks.push(DownloadTask {
                    task_id: format!("steam:{}", manifest.app_id),
                    game_id,
                    title: manifest.name.clone(),
                    storefront: Storefront::Steam,
                    status: DownloadStatus::Active,
                    downloaded_bytes: manifest.bytes_downloaded,
                    total_bytes: manifest.bytes_to_download,
                    speed_bps: 0,
                    eta_seconds: None,
                    is_read_only: true,
                    install_dir: Some(steamapps.join("common").join(&manifest.install_dir)),
                    updated_at: launcher_core::playtime::now_unix_seconds(),
                });
            }
        }
        tasks
    }

    pub fn is_app_running_via_steam(&self, app_id: &str) -> bool {
        #[cfg(target_os = "windows")]
        {
            if let Some(running) = read_windows_running_appid()
                && running.to_string() == app_id
            {
                return true;
            }
        }
        let _ = app_id;
        false
    }

    pub fn ensure_steam_running(&self) -> Result<()> {
        if let Some(root) = self.locate_steam_root() {
            #[cfg(target_os = "windows")]
            {
                let exe = root.join("steam.exe");
                if exe.exists() {
                    let mut cmd = std::process::Command::new(exe);
                    cmd.arg("-silent");
                    launcher_core::process::hide_console_std(&mut cmd);
                    let _ = cmd.spawn();
                }
            }
            #[cfg(target_os = "linux")]
            {
                let _ = root;
                let _ = std::process::Command::new("steam").arg("-silent").spawn();
            }
        }
        Ok(())
    }

    pub fn open_steam_uri(uri: &str) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            let mut cmd = std::process::Command::new("cmd");
            cmd.args(["/C", "start", "", uri]);
            launcher_core::process::hide_console_std(&mut cmd);
            cmd.spawn()
                .with_context(|| format!("failed to launch Steam URI {uri}"))?;
        }
        #[cfg(target_os = "linux")]
        {
            std::process::Command::new("xdg-open")
                .arg(uri)
                .spawn()
                .with_context(|| format!("failed to open Steam URI {uri}"))?;
        }
        Ok(())
    }
}

#[async_trait]
impl StorefrontProvider for SteamAdapter {
    fn storefront(&self) -> Storefront {
        Storefront::Steam
    }

    async fn sync_library(&self) -> Result<Vec<GameRecord>> {
        let mut by_id: HashMap<String, GameRecord> = HashMap::new();

        // 1. Always discover locally installed Steam games offline.
        for (steamapps, manifest) in self.scan_local_manifests() {
            let install_path = steamapps.join("common").join(&manifest.install_dir);
            let mut rec = GameRecord::new(Storefront::Steam, &manifest.app_id, &manifest.name);
            rec.install_state = if manifest.is_downloading() {
                InstallState::Downloading {
                    downloaded_bytes: manifest.bytes_downloaded,
                    total_bytes: manifest.bytes_to_download,
                    speed_bps: 0,
                }
            } else if manifest.needs_update() {
                InstallState::UpdateAvailable {
                    install_path: Some(install_path),
                    executable: None,
                    size_bytes: manifest.size_on_disk,
                }
            } else if manifest.is_fully_installed() {
                InstallState::Installed {
                    install_path,
                    executable: None,
                    size_bytes: manifest.size_on_disk,
                }
            } else {
                InstallState::NotInstalled
            };
            rec.cover_url = Some(steam_cover_url(&manifest.app_id));
            rec.hero_url = Some(steam_hero_url(&manifest.app_id));
            rec.platform_support = PlatformSupport::Both;
            by_id.insert(manifest.app_id, rec);
        }

        let games: Vec<GameRecord> = by_id.into_values().collect();
        self.store
            .merge_synced_games(Storefront::Steam, games.clone(), true)?;
        Ok(games)
    }

    async fn install(&self, game: &GameRecord, _install_dir: PathBuf) -> Result<()> {
        self.ensure_steam_running()?;
        let uri = format!("steam://install/{}", game.store_app_id);
        Self::open_steam_uri(&uri)
    }

    async fn pause_download(&self, _game_id: &GameId) -> Result<()> {
        bail!("Steam client manages pause/resume inside Steam")
    }

    async fn cancel_download(&self, _game_id: &GameId) -> Result<()> {
        bail!("Steam client manages download cancellation inside Steam")
    }

    async fn uninstall(&self, game: &GameRecord) -> Result<()> {
        self.ensure_steam_running()?;
        let uri = format!("steam://uninstall/{}", game.store_app_id);
        Self::open_steam_uri(&uri)
    }

    async fn prepare_launch(
        &self,
        game: &GameRecord,
        _launch_config: &GameLaunchConfig,
    ) -> Result<PreparedLaunch> {
        self.ensure_steam_running()?;
        let uri = format!("steam://rungameid/{}", game.store_app_id);
        Ok(PreparedLaunch {
            game_id: game.id.clone(),
            storefront: Storefront::Steam,
            title: game.title.clone(),
            executable: PathBuf::from(&uri),
            args: Vec::new(),
            working_dir: None,
            env_vars: BTreeMap::new(),
            is_uri_launch: true,
            uri: Some(uri),
            is_windows_binary: false,
        })
    }
}

pub fn steam_cover_url(app_id: &str) -> String {
    format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"
    )
}

pub fn steam_cover_fallbacks(app_id: &str) -> [String; 3] {
    [
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900_2x.jpg"),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_600x900.jpg"),
        format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/header.jpg"),
    ]
}

pub fn steam_hero_url(app_id: &str) -> String {
    format!(
        "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/library_hero.jpg"
    )
}

fn get_obj_str<'a>(obj: &'a Obj<'a>, key: &str) -> Option<&'a str> {
    obj.get(key)
        .and_then(|vals| vals.first())
        .and_then(Value::get_str)
}

fn get_obj<'a>(obj: &'a Obj<'a>, key: &str) -> Option<&'a Obj<'a>> {
    obj.get(key)
        .and_then(|vals| vals.first())
        .and_then(Value::get_obj)
}

#[allow(deprecated)]
pub fn parse_library_folders(content: &str) -> Result<Vec<PathBuf>> {
    let vdf = Vdf::parse(content).map_err(|e| anyhow::anyhow!("VDF parse error: {e}"))?;
    let root = vdf
        .value
        .get_obj()
        .context("libraryfolders.vdf root is not an object")?;

    let mut folders = Vec::new();
    for (key, vals) in root.iter() {
        if key.chars().all(|c| c.is_ascii_digit()) {
            for val in vals {
                if let Some(entry_obj) = val.get_obj()
                    && let Some(path_str) = get_obj_str(entry_obj, "path")
                {
                    let p = PathBuf::from(path_str.replace("\\\\", "\\"));
                    if !folders.contains(&p) {
                        folders.push(p);
                    }
                }
            }
        }
    }
    Ok(folders)
}

#[allow(deprecated)]
pub fn parse_login_users(content: &str) -> Result<Vec<SteamLoginUser>> {
    let vdf = Vdf::parse(content).map_err(|e| anyhow::anyhow!("VDF parse error: {e}"))?;
    let root = vdf
        .value
        .get_obj()
        .context("loginusers.vdf root is not an object")?;

    let mut users = Vec::new();
    for (steam_id, vals) in root.iter() {
        if let Some(obj) = vals.first().and_then(Value::get_obj) {
            let account_name = get_obj_str(obj, "AccountName").unwrap_or("").to_string();
            let persona_name = get_obj_str(obj, "PersonaName")
                .unwrap_or(&account_name)
                .to_string();
            let most_recent = get_obj_str(obj, "MostRecent")
                .or_else(|| get_obj_str(obj, "mostrecent"))
                .map(|v| v == "1")
                .unwrap_or(false);
            users.push(SteamLoginUser {
                steam_id_64: steam_id.to_string(),
                account_name,
                persona_name,
                most_recent,
            });
        }
    }
    users.sort_by(|a, b| b.most_recent.cmp(&a.most_recent));
    Ok(users)
}

#[allow(deprecated)]
pub fn parse_app_manifest(content: &str) -> Result<SteamAppManifest> {
    let vdf = Vdf::parse(content).map_err(|e| anyhow::anyhow!("ACF parse error: {e}"))?;
    let root = vdf
        .value
        .get_obj()
        .context("appmanifest root is not an object")?;
    let _ = get_obj(root, "AppState");

    let app_id = get_obj_str(root, "appid")
        .context("missing appid in appmanifest")?
        .to_string();
    let name = get_obj_str(root, "name")
        .unwrap_or("Unknown Steam App")
        .to_string();
    let install_dir = get_obj_str(root, "installdir")
        .unwrap_or("")
        .to_string();
    let state_flags = get_obj_str(root, "StateFlags")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let size_on_disk = get_obj_str(root, "SizeOnDisk")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let bytes_downloaded = get_obj_str(root, "BytesDownloaded")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let bytes_to_download = get_obj_str(root, "BytesToDownload")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);

    Ok(SteamAppManifest {
        app_id,
        name,
        install_dir,
        state_flags,
        size_on_disk,
        bytes_downloaded,
        bytes_to_download,
    })
}

#[cfg(target_os = "windows")]
fn read_windows_steam_path() -> Option<PathBuf> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows::core::w;

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }

        let mut buf = [0u16; 512];
        let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
        let mut reg_type = REG_SZ;
        let res = RegGetValueW(
            hkey,
            None,
            w!("SteamPath"),
            RRF_RT_REG_SZ,
            Some(&mut reg_type),
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res.is_err() {
            return None;
        }
        let len = (size as usize / 2).saturating_sub(1);
        let path_str = String::from_utf16_lossy(&buf[..len]);
        if path_str.is_empty() {
            None
        } else {
            Some(PathBuf::from(path_str.replace('/', "\\")))
        }
    }
}

#[cfg(target_os = "windows")]
fn read_windows_running_appid() -> Option<u32> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_DWORD, RegCloseKey, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows::core::w;

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Valve\\Steam"),
            Some(0),
            KEY_READ,
            &mut hkey,
        )
        .is_err()
        {
            return None;
        }

        let mut value: u32 = 0;
        let mut size = std::mem::size_of::<u32>() as u32;
        let res = RegGetValueW(
            hkey,
            None,
            w!("RunningAppID"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut _ as *mut _),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res.is_ok() && value > 0 {
            Some(value)
        } else {
            None
        }
    }
}
