use crate::cli_tools::{CliToolKind, detect_tool};
use crate::gog::{DownloadProgressUpdate, scale_unit};
use crate::provider::{PreparedLaunch, StorefrontProvider};
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use launcher_core::{
    AccountInfo, AuthState, GameId, GameLaunchConfig, GameRecord, InstallState, LibraryStore,
    PlatformSupport, Storefront,
};
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use tokio::process::Command;
use tracing::{info, warn};

pub const EPIC_OAUTH_URL: &str = "https://legendary.gl/epiclogin";

pub fn embedded_login_available() -> bool {
    crate::gog::embedded_login_available()
}

pub async fn login_via_embedded_window() -> Result<String> {
    let payload = crate::gog::run_embedded_login_window(
        EPIC_OAUTH_URL,
        "Sign in to Epic Games",
    )
    .await?;
    extract_epic_code(&payload)
        .context("Epic login window did not return an authorization code")
}

fn extract_epic_code(payload: &str) -> Option<String> {
    let trimmed = payload.trim();
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
        && let Some(code) = val.get("authorizationCode").and_then(|v| v.as_str())
        && !code.is_empty()
    {
        return Some(code.to_string());
    }
    static RE: OnceLock<Regex> = OnceLock::new();
    if let Some(caps) = RE
        .get_or_init(|| Regex::new(r#""authorizationCode"\s*:\s*"([^"]+)""#).unwrap())
        .captures(trimmed)
    {
        return Some(caps[1].to_string());
    }
    if (trimmed.starts_with("http://") || trimmed.starts_with("https://"))
        && let Ok(url) = url::Url::parse(trimmed)
        && let Some((_, code)) = url.query_pairs().find(|(k, _)| k == "code")
    {
        return Some(code.to_string());
    }
    None
}

pub struct EpicAdapter {
    store: LibraryStore,
}

impl EpicAdapter {
    pub fn new(store: LibraryStore) -> Self {
        Self { store }
    }

    pub fn legendary_path(&self) -> Result<PathBuf> {
        let cfg = self.store.config();
        detect_tool(CliToolKind::Legendary, self.store.paths(), &cfg)
            .path
            .context("legendary binary not found; install it from Settings -> Storage & CLI Tools")
    }

    pub async fn authenticate_with_code(&self, raw_code: &str) -> Result<AccountInfo> {
        let code = raw_code.trim();
        if code.is_empty() {
            bail!("Epic authorization code cannot be empty");
        }
        let legendary = self.legendary_path()?;
        let mut cmd = Command::new(&legendary);
        cmd.args(["auth", "--code", code]);
        launcher_core::process::hide_console_tokio(&mut cmd);
        let out = cmd
            .output()
            .await
            .context("failed to spawn legendary auth")?;

        if !out.status.success() {
            let err = format!(
                "{} {}",
                String::from_utf8_lossy(&out.stderr),
                String::from_utf8_lossy(&out.stdout)
            );
            let info = AccountInfo {
                storefront: Storefront::Epic,
                username: None,
                account_id: None,
                auth_state: AuthState::Error(err.trim().to_string()),
                last_sync_at: None,
            };
            let _ = self.store.set_account(info);
            bail!("legendary auth failed: {err}");
        }

        let username = self.query_account_username(&legendary).await.ok().flatten();
        let info = AccountInfo {
            storefront: Storefront::Epic,
            username,
            account_id: None,
            auth_state: AuthState::Authenticated,
            last_sync_at: Some(launcher_core::playtime::now_unix_seconds()),
        };
        self.store.set_account(info.clone())?;
        Ok(info)
    }

    pub async fn sign_out(&self) -> Result<()> {
        if let Ok(legendary) = self.legendary_path() {
            let mut cmd = Command::new(legendary);
            cmd.args(["auth", "--delete"]);
            launcher_core::process::hide_console_tokio(&mut cmd);
            let _ = cmd.output().await;
        }
        self.store
            .set_account(AccountInfo::signed_out(Storefront::Epic))
    }

    async fn query_account_username(&self, legendary: &Path) -> Result<Option<String>> {
        let mut cmd = Command::new(legendary);
        cmd.args(["status", "--json"]);
        launcher_core::process::hide_console_tokio(&mut cmd);
        let out = cmd.output().await?;
        if !out.status.success() {
            return Ok(None);
        }
        let val: serde_json::Value = serde_json::from_slice(&out.stdout)?;
        Ok(val
            .get("account")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty() && *s != "<not logged in>")
            .map(|s| s.to_string()))
    }

    pub fn build_install_command(&self, game: &GameRecord, base_dir: &Path) -> Result<Command> {
        let legendary = self.legendary_path()?;
        let mut cmd = Command::new(legendary);
        cmd.arg("install")
            .arg(&game.store_app_id)
            .arg("--base-path")
            .arg(base_dir)
            .arg("-y");
        launcher_core::process::hide_console_tokio(&mut cmd);
        Ok(cmd)
    }
}

#[async_trait]
impl StorefrontProvider for EpicAdapter {
    fn storefront(&self) -> Storefront {
        Storefront::Epic
    }

    async fn sync_library(&self) -> Result<Vec<GameRecord>> {
        let legendary = self.legendary_path()?;
        let mut list_cmd = Command::new(&legendary);
        list_cmd.args(["list", "--json"]);
        launcher_core::process::hide_console_tokio(&mut list_cmd);
        let list_out = list_cmd
            .output()
            .await
            .context("failed to execute `legendary list --json`")?;

        if !list_out.status.success() {
            let err = String::from_utf8_lossy(&list_out.stderr);
            warn!("legendary list --json failed: {err}");
            bail!("legendary list failed: {err}");
        }

        let mut status_cmd = Command::new(&legendary);
        status_cmd.args(["status", "--json"]);
        launcher_core::process::hide_console_tokio(&mut status_cmd);
        let status_out = status_cmd.output().await.ok();

        let list_json = String::from_utf8_lossy(&list_out.stdout);
        let status_json = status_out
            .as_ref()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
            .unwrap_or_else(|| "{}".to_string());

        let games = parse_legendary_library_json(&list_json, &status_json)?;
        info!("Synced {} Epic Games titles via legendary", games.len());

        if let Ok(Some(username)) = self.query_account_username(&legendary).await {
            let _ = self.store.set_account(AccountInfo {
                storefront: Storefront::Epic,
                username: Some(username),
                account_id: None,
                auth_state: AuthState::Authenticated,
                last_sync_at: Some(launcher_core::playtime::now_unix_seconds()),
            });
        }

        self.store
            .merge_synced_games(Storefront::Epic, games.clone(), false)?;
        Ok(games)
    }

    async fn install(&self, _game: &GameRecord, _install_dir: PathBuf) -> Result<()> {
        Ok(())
    }

    async fn pause_download(&self, _game_id: &GameId) -> Result<()> {
        Ok(())
    }

    async fn cancel_download(&self, _game_id: &GameId) -> Result<()> {
        Ok(())
    }

    async fn uninstall(&self, game: &GameRecord) -> Result<()> {
        let legendary = self.legendary_path()?;
        let mut cmd = Command::new(legendary);
        cmd.args(["uninstall", &game.store_app_id, "-y"]);
        launcher_core::process::hide_console_tokio(&mut cmd);
        let out = cmd
            .output()
            .await
            .context("failed to run legendary uninstall")?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("legendary uninstall failed: {err}");
        }
        let mut updated = game.clone();
        updated.install_state = InstallState::NotInstalled;
        self.store.upsert_game(updated)?;
        Ok(())
    }

    async fn prepare_launch(
        &self,
        game: &GameRecord,
        _launch_config: &GameLaunchConfig,
    ) -> Result<PreparedLaunch> {
        let legendary = self.legendary_path()?;
        let cfg = self.store.config();

        let mut cmd = Command::new(&legendary);
        cmd.args(["launch", &game.store_app_id, "--dry-run", "--json"]);
        if cfg.epic.offline_mode {
            cmd.arg("--offline");
        }
        launcher_core::process::hide_console_tokio(&mut cmd);
        let out = cmd
            .output()
            .await
            .context("failed to run `legendary launch --dry-run --json`")?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            bail!("legendary launch dry-run failed: {err}");
        }

        let payload: LegendaryDryRunLaunch = serde_json::from_slice(&out.stdout)
            .context("failed to parse legendary dry-run launch JSON")?;

        let exe_dir = PathBuf::from(&payload.game_directory);
        let exe_path = {
            let p = PathBuf::from(&payload.game_executable);
            if p.is_absolute() { p } else { exe_dir.join(p) }
        };

        let mut args = payload.game_parameters;
        args.extend(payload.egl_parameters);

        let mut env_vars = BTreeMap::new();
        for (k, v) in payload.environment {
            env_vars.insert(k, v);
        }

        let is_windows_binary = exe_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(true);

        Ok(PreparedLaunch {
            game_id: game.id.clone(),
            storefront: Storefront::Epic,
            title: game.title.clone(),
            executable: exe_path,
            args,
            working_dir: Some(PathBuf::from(payload.working_directory)),
            env_vars,
            is_uri_launch: false,
            uri: None,
            is_windows_binary,
        })
    }
}

#[derive(Debug, Deserialize)]
struct LegendaryListEntry {
    app_name: String,
    app_title: String,
    #[serde(default)]
    metadata: Option<LegendaryMetadata>,
    #[serde(default)]
    installed: Option<LegendaryInstalledInfo>,
    #[serde(default)]
    is_installed: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct LegendaryMetadata {
    #[serde(default, rename = "keyImages")]
    key_images: Vec<LegendaryKeyImage>,
    #[serde(default)]
    categories: Vec<LegendaryCategory>,
    #[serde(default)]
    developer: Option<String>,
    #[serde(default)]
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct LegendaryCategory {
    path: String,
}

#[derive(Debug, Deserialize)]
struct LegendaryKeyImage {
    #[serde(rename = "type")]
    image_type: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct LegendaryInstalledInfo {
    #[serde(default)]
    install_path: String,
    #[serde(default)]
    executable: Option<String>,
    #[serde(default)]
    install_size: u64,
    #[serde(default)]
    needs_verification: bool,
}

#[derive(Debug, Deserialize, Default)]
struct LegendaryStatusJson {
    #[serde(default)]
    games_installed: Vec<LegendaryInstalledStatusEntry>,
}

#[derive(Debug, Deserialize)]
struct LegendaryInstalledStatusEntry {
    app_name: String,
    #[serde(default)]
    install_path: String,
    #[serde(default)]
    executable: Option<String>,
    #[serde(default)]
    install_size: u64,
}

#[derive(Debug, Deserialize)]
struct LegendaryDryRunLaunch {
    game_executable: String,
    #[serde(default)]
    game_directory: String,
    #[serde(default)]
    working_directory: String,
    #[serde(default)]
    game_parameters: Vec<String>,
    #[serde(default)]
    egl_parameters: Vec<String>,
    #[serde(default)]
    environment: HashMap<String, String>,
}

pub fn parse_legendary_library_json(list_json: &str, status_json: &str) -> Result<Vec<GameRecord>> {
    let entries: Vec<LegendaryListEntry> =
        serde_json::from_str(list_json).context("invalid legendary list JSON")?;
    let status: LegendaryStatusJson = serde_json::from_str(status_json).unwrap_or_default();

    let installed_map: HashMap<&str, &LegendaryInstalledStatusEntry> = status
        .games_installed
        .iter()
        .map(|g| (g.app_name.as_str(), g))
        .collect();

    let mut records = Vec::with_capacity(entries.len());
    for entry in entries {
        if entry.metadata.as_ref().is_some_and(is_unreal_engine_asset) {
            continue;
        }

        let mut rec = GameRecord::new(Storefront::Epic, &entry.app_name, &entry.app_title);
        rec.platform_support = PlatformSupport::Windows;

        if let Some(meta) = entry.metadata {
            rec.developer = meta.developer;
            rec.description = meta.description;
            rec.cover_url = meta
                .key_images
                .iter()
                .find(|k| k.image_type == "DieselGameBoxTall")
                .or_else(|| {
                    meta.key_images
                        .iter()
                        .find(|k| k.image_type == "OfferImageTall")
                })
                .map(|k| k.url.clone());
            rec.hero_url = meta
                .key_images
                .iter()
                .find(|k| k.image_type == "DieselGameBox")
                .or_else(|| {
                    meta.key_images
                        .iter()
                        .find(|k| k.image_type == "OfferImageWide")
                })
                .map(|k| k.url.clone());
        }

        if let Some(inst) = entry.installed {
            if !inst.install_path.is_empty() {
                let install_path = PathBuf::from(inst.install_path);
                let executable = inst.executable.map(|e| install_path.join(e));
                rec.install_state = if inst.needs_verification {
                    InstallState::UpdateAvailable {
                        install_path: Some(install_path),
                        executable,
                        size_bytes: inst.install_size,
                    }
                } else {
                    InstallState::Installed {
                        install_path,
                        executable,
                        size_bytes: inst.install_size,
                    }
                };
            }
        } else if entry.is_installed == Some(true)
            && let Some(st) = installed_map.get(entry.app_name.as_str())
        {
            let install_path = PathBuf::from(&st.install_path);
            let executable = st.executable.as_ref().map(|e| install_path.join(e));
            rec.install_state = InstallState::Installed {
                install_path,
                executable,
                size_bytes: st.install_size,
            };
        } else if let Some(st) = installed_map.get(entry.app_name.as_str())
            && !st.install_path.is_empty()
        {
            let install_path = PathBuf::from(&st.install_path);
            let executable = st.executable.as_ref().map(|e| install_path.join(e));
            rec.install_state = InstallState::Installed {
                install_path,
                executable,
                size_bytes: st.install_size,
            };
        }

        records.push(rec);
    }

    Ok(records)
}

fn is_unreal_engine_asset(meta: &LegendaryMetadata) -> bool {
    meta.categories
        .iter()
        .any(|category| category.path == "asset-format/game-engine/unreal-engine")
}

pub fn parse_legendary_progress_line(line: &str) -> Option<DownloadProgressUpdate> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    static RE_PROG: OnceLock<Regex> = OnceLock::new();
    static RE_SPEED: OnceLock<Regex> = OnceLock::new();

    // Example: `[DLManager] INFO: = Progress: 45.2% (1234/2730 MiB), Running for 00:01:23, ETA: 00:01:40`
    let re_prog = RE_PROG.get_or_init(|| {
        Regex::new(r"(?i)Progress:\s*([0-9]+(?:\.[0-9]+)?)%\s*\(([0-9]+(?:\.[0-9]+)?)\s*/\s*([0-9]+(?:\.[0-9]+)?)\s*(KiB|MiB|GiB|KB|MB|GB)\)").unwrap()
    });
    let re_speed = RE_SPEED.get_or_init(|| {
        Regex::new(r"(?i)Download\s*-\s*([0-9]+(?:\.[0-9]+)?)\s*(KiB|MiB|GiB|KB|MB|GB)/s|Download speed:\s*([0-9]+(?:\.[0-9]+)?)\s*(KiB|MiB|GiB|KB|MB|GB)/s").unwrap()
    });

    let mut percent = None;
    let mut downloaded_bytes = 0;
    let mut total_bytes = 0;
    let mut speed_bps = 0;

    if let Some(c) = re_prog.captures(trimmed) {
        percent = c[1].parse::<f32>().ok();
        let dl = c[2].parse::<f64>().unwrap_or(0.0);
        let tot = c[3].parse::<f64>().unwrap_or(0.0);
        let unit = &c[4];
        downloaded_bytes = scale_unit(dl, unit);
        total_bytes = scale_unit(tot, unit);
    }

    if let Some(c) = re_speed.captures(trimmed) {
        if let (Some(v), Some(u)) = (c.get(1), c.get(2)) {
            speed_bps = scale_unit(v.as_str().parse::<f64>().unwrap_or(0.0), u.as_str());
        } else if let (Some(v), Some(u)) = (c.get(3), c.get(4)) {
            speed_bps = scale_unit(v.as_str().parse::<f64>().unwrap_or(0.0), u.as_str());
        }
    }

    if percent.is_some() || total_bytes > 0 || speed_bps > 0 {
        let eta_seconds = if speed_bps > 0 && total_bytes > downloaded_bytes {
            Some((total_bytes - downloaded_bytes) / speed_bps)
        } else {
            None
        };
        Some(DownloadProgressUpdate {
            downloaded_bytes,
            total_bytes,
            speed_bps,
            eta_seconds,
            percent,
        })
    } else {
        None
    }
}
