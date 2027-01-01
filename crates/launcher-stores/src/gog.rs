use crate::cli_tools::{CliToolKind, detect_tool};
use crate::provider::{PreparedLaunch, StorefrontProvider};
use anyhow::{Context, Result, bail};
use async_trait::async_trait;
use launcher_core::{
    AccountInfo, AuthState, GameId, GameLaunchConfig, GameRecord, InstallState, LibraryStore,
    PlatformSupport, Storefront,
};
use regex::Regex;
use reqwest::Client;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::OnceLock;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tracing::{debug, info, warn};

pub const GOG_OAUTH_URL: &str = "https://auth.gog.com/auth?client_id=46899977096215655&redirect_uri=https%3A%2F%2Fembed.gog.com%2Fon_login_success%3Forigin%3Dclient&response_type=code&layout=client2";

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadProgressUpdate {
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub percent: Option<f32>,
}

pub struct GogAdapter {
    store: LibraryStore,
    client: Client,
}

impl GogAdapter {
    pub fn new(store: LibraryStore) -> Self {
        let client = Client::builder()
            .user_agent("deck-launcher/0.1")
            .timeout(std::time::Duration::from_secs(25))
            .build()
            .expect("failed to build reqwest client");
        Self { store, client }
    }

    pub fn gogdl_path(&self) -> Result<PathBuf> {
        let cfg = self.store.config();
        detect_tool(CliToolKind::Gogdl, self.store.paths(), &cfg)
            .path
            .context("gogdl binary not found; install it from Settings -> Storage & CLI Tools")
    }

    pub fn auth_config_path(&self) -> PathBuf {
        self.store.paths().gog_auth_config_path()
    }

    pub async fn authenticate_with_code(&self, raw_input: &str) -> Result<AccountInfo> {
        let code = extract_gog_code(raw_input)
            .context("unable to extract GOG authorization code from input")?;
        let gogdl = self.gogdl_path()?;
        let auth_path = self.auth_config_path();

        let mut cmd = Command::new(&gogdl);
        cmd.arg("--auth-config-path")
            .arg(&auth_path)
            .args(["auth", "--code", &code]);
        launcher_core::process::hide_console_tokio(&mut cmd);
        let output = cmd
            .output()
            .await
            .context("failed to spawn gogdl auth")?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let stdout = String::from_utf8_lossy(&output.stdout);
            let info = AccountInfo {
                storefront: Storefront::Gog,
                username: None,
                account_id: None,
                auth_state: AuthState::Error(format!("{stderr} {stdout}").trim().to_string()),
                last_sync_at: None,
            };
            let _ = self.store.set_account(info);
            bail!("gogdl auth failed: {stderr} {stdout}");
        }

        let token = read_gog_access_token(&auth_path);
        let username = if let Some(tok) = token.as_deref() {
            self.fetch_user_data(tok).await.ok().flatten()
        } else {
            None
        };

        let info = AccountInfo {
            storefront: Storefront::Gog,
            username,
            account_id: None,
            auth_state: AuthState::Authenticated,
            last_sync_at: Some(launcher_core::playtime::now_unix_seconds()),
        };
        self.store.set_account(info.clone())?;
        Ok(info)
    }

    pub fn sign_out(&self) -> Result<()> {
        let auth_path = self.auth_config_path();
        if auth_path.exists() {
            std::fs::remove_file(&auth_path)?;
        }
        self.store
            .set_account(AccountInfo::signed_out(Storefront::Gog))
    }

    async fn fetch_user_data(&self, access_token: &str) -> Result<Option<String>> {
        let resp: serde_json::Value = self
            .client
            .get("https://embed.gog.com/userData.json")
            .bearer_auth(access_token)
            .send()
            .await?
            .error_for_status()?
            .json()
            .await?;
        Ok(resp
            .get("username")
            .and_then(|v| v.as_str())
            .map(|s| s.to_string()))
    }

    async fn fetch_owned_products_api(
        &self,
        access_token: &str,
        user_id: Option<&str>,
    ) -> Result<Vec<GameRecord>> {
        let mut games = Vec::new();
        let mut page = 1usize;
        loop {
            let url = format!(
                "https://embed.gog.com/account/getFilteredProducts?mediaType=1&page={page}"
            );
            let resp: GogFilteredProductsResponse = self
                .client
                .get(&url)
                .bearer_auth(access_token)
                .send()
                .await?
                .error_for_status()?
                .json()
                .await
                .context("failed to parse GOG getFilteredProducts")?;

            let mut artwork_tasks = tokio::task::JoinSet::new();
            for prod in &resp.products {
                let client = self.client.clone();
                let id = prod.id;
                artwork_tasks.spawn(async move { (id, fetch_gamesdb_artwork(&client, id).await) });
            }
            let mut artwork_by_id = HashMap::new();
            while let Some(joined) = artwork_tasks.join_next().await {
                if let Ok((id, artwork)) = joined
                    && let Some(artwork) = artwork
                {
                    artwork_by_id.insert(id, artwork);
                }
            }

            let mut playtime_by_id = HashMap::new();
            if let Some(uid) = user_id {
                let mut playtime_tasks = tokio::task::JoinSet::new();
                for prod in &resp.products {
                    let client = self.client.clone();
                    let token = access_token.to_string();
                    let uid = uid.to_string();
                    let id = prod.id;
                    playtime_tasks.spawn(async move {
                        (id, fetch_gog_playtime_minutes(&client, &token, &uid, id).await)
                    });
                }
                while let Some(joined) = playtime_tasks.join_next().await {
                    if let Ok((id, Some(minutes))) = joined {
                        playtime_by_id.insert(id, minutes);
                    }
                }
            }

            for prod in resp.products {
                let id_str = prod.id.to_string();
                let mut rec = GameRecord::new(Storefront::Gog, &id_str, &prod.title);
                if let Some(minutes) = playtime_by_id.get(&prod.id) {
                    rec.playtime_seconds = minutes.saturating_mul(60);
                }
                let fallback_cover = prod
                    .image
                    .as_deref()
                    .map(normalize_gog_cover_url);
                let fallback_hero = prod
                    .image
                    .as_deref()
                    .map(normalize_gog_hero_url);
                let gamesdb = artwork_by_id.remove(&prod.id);
                rec.cover_url = gamesdb
                    .as_ref()
                    .and_then(|a| a.vertical_cover.clone())
                    .or(fallback_cover);
                rec.hero_url = gamesdb
                    .as_ref()
                    .and_then(|a| a.background.clone())
                    .or(fallback_hero);
                rec.description = gamesdb.as_ref().and_then(|a| a.description.clone());
                rec.platform_support = match (prod.works_on.windows, prod.works_on.linux) {
                    (true, true) => PlatformSupport::Both,
                    (false, true) => PlatformSupport::Linux,
                    _ => PlatformSupport::Windows,
                };
                games.push(rec);
            }

            if page >= resp.total_pages.max(1) {
                break;
            }
            page += 1;
        }
        Ok(games)
    }

    pub fn scan_installed_games(&self) -> Vec<GameRecord> {
        let cfg = self.store.config();
        let root = &cfg.gog.default_install_dir;
        let Ok(entries) = std::fs::read_dir(root) else {
            return Vec::new();
        };

        let mut installed = Vec::new();
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            if let Some(rec) = resolve_installed_gog_game(&dir) {
                installed.push(rec);
            }
        }
        installed
    }

    pub fn build_download_command(&self, game: &GameRecord, install_dir: &Path) -> Result<Command> {
        let gogdl = self.gogdl_path()?;
        let auth_path = self.auth_config_path();
        let platform = if cfg!(target_os = "linux")
            && matches!(game.platform_support, PlatformSupport::Linux)
        {
            "linux"
        } else {
            "windows"
        };

        let mut cmd = Command::new(gogdl);
        cmd.arg("--auth-config-path")
            .arg(&auth_path)
            .arg("download")
            .arg(&game.store_app_id)
            .arg("--path")
            .arg(install_dir)
            .arg("--platform")
            .arg(platform);
        launcher_core::process::hide_console_tokio(&mut cmd);
        Ok(cmd)
    }

    pub async fn sync_cloud_saves(&self, game: &GameRecord, install_path: &Path) -> Result<()> {
        let cfg = self.store.config();
        if !cfg.gog.enable_cloud_saves {
            return Ok(());
        }
        let Ok(gogdl) = self.gogdl_path() else {
            return Ok(());
        };
        let auth_path = self.auth_config_path();
        if !auth_path.exists() {
            return Ok(());
        }

        let mut cmd = Command::new(gogdl);
        cmd.arg("--auth-config-path")
            .arg(&auth_path)
            .args([
                "save-sync",
                "--dirname",
                &game.store_app_id,
                "--path",
                &install_path.to_string_lossy(),
            ]);
        launcher_core::process::hide_console_tokio(&mut cmd);
        let status = cmd.status().await;

        if let Err(err) = status {
            debug!("gogdl save-sync failed for {}: {err}", game.title);
        }
        Ok(())
    }
}

#[async_trait]
impl StorefrontProvider for GogAdapter {
    fn storefront(&self) -> Storefront {
        Storefront::Gog
    }

    async fn sync_library(&self) -> Result<Vec<GameRecord>> {
        let mut by_id: HashMap<String, GameRecord> = HashMap::new();

        for installed in self.scan_installed_games() {
            by_id.insert(installed.store_app_id.clone(), installed);
        }

        let auth_path = self.auth_config_path();
        if let Some((token, user_id)) = read_gog_credentials(&auth_path) {
            match self.fetch_owned_products_api(&token, Some(&user_id)).await {
                Ok(api_games) => {
                    info!("Fetched {} GOG owned games", api_games.len());
                    for mut g in api_games {
                        if let Some(existing) = by_id.get(&g.store_app_id) {
                            g.install_state = existing.install_state.clone();
                        }
                        by_id.insert(g.store_app_id.clone(), g);
                    }
                    let username = self.fetch_user_data(&token).await.ok().flatten();
                    let _ = self.store.set_account(AccountInfo {
                        storefront: Storefront::Gog,
                        username,
                        account_id: None,
                        auth_state: AuthState::Authenticated,
                        last_sync_at: Some(launcher_core::playtime::now_unix_seconds()),
                    });
                }
                Err(err) => {
                    warn!("GOG API library sync failed: {err}");
                }
            }
        }

        let games: Vec<GameRecord> = by_id.into_values().collect();
        self.store
            .merge_synced_games(Storefront::Gog, games.clone(), false)?;
        Ok(games)
    }

    async fn install(&self, _game: &GameRecord, _install_dir: PathBuf) -> Result<()> {
        // Coordinated by DownloadManager for progress streaming & queue limits
        Ok(())
    }

    async fn pause_download(&self, _game_id: &GameId) -> Result<()> {
        Ok(())
    }

    async fn cancel_download(&self, _game_id: &GameId) -> Result<()> {
        Ok(())
    }

    async fn uninstall(&self, game: &GameRecord) -> Result<()> {
        if let Some(path) = game.install_state.install_path()
            && path.exists()
        {
            tokio::fs::remove_dir_all(path)
                .await
                .with_context(|| format!("failed to remove GOG game dir {}", path.display()))?;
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
        let InstallState::Installed {
            install_path,
            executable,
            ..
        } = &game.install_state
        else {
            bail!("GOG game '{}' is not installed", game.title);
        };

        let exe = executable
            .clone()
            .or_else(|| find_gog_primary_executable(install_path))
            .context("could not locate executable for GOG game")?;
        let exe_path = if exe.is_absolute() {
            exe
        } else {
            install_path.join(exe)
        };
        let is_windows_binary = exe_path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("exe"))
            .unwrap_or(false);

        Ok(PreparedLaunch {
            game_id: game.id.clone(),
            storefront: Storefront::Gog,
            title: game.title.clone(),
            executable: exe_path,
            args: Vec::new(),
            working_dir: Some(install_path.clone()),
            env_vars: BTreeMap::new(),
            is_uri_launch: false,
            uri: None,
            is_windows_binary,
        })
    }
}

pub fn embedded_login_available() -> bool {
    embedded_login_helper_path().is_some()
}

#[cfg(target_os = "windows")]
fn webview2_runtime_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| {
        const KEYS: [&str; 3] = [
            r"HKCU\Software\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
            r"HKLM\SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
        ];
        for key in KEYS {
            let mut cmd = std::process::Command::new("reg");
            cmd.args(["query", key, "/v", "pv"]);
            launcher_core::process::hide_console_std(&mut cmd);
            let Ok(out) = cmd.output() else {
                continue;
            };
            if !out.status.success() {
                continue;
            }
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if let Some(idx) = line.find("REG_SZ") {
                    let version = line[idx + "REG_SZ".len()..].trim();
                    if !version.is_empty() && version != "0.0.0.0" {
                        return true;
                    }
                }
            }
        }
        false
    })
}

#[cfg(not(target_os = "windows"))]
fn webview2_runtime_available() -> bool {
    false
}

#[cfg(any(target_os = "linux", target_os = "windows"))]
fn embedded_login_helper_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    if cfg!(target_os = "windows") {
        return webview2_runtime_available().then_some(exe);
    }
    let dir = exe.parent()?;
    for relative in ["gog-login-helper", "../lib/kova-launcher/gog-login-helper"] {
        let helper = dir.join(relative);
        if helper.is_file() {
            return Some(helper);
        }
    }
    None
}

#[cfg(not(any(target_os = "linux", target_os = "windows")))]
fn embedded_login_helper_path() -> Option<PathBuf> {
    None
}

pub async fn run_embedded_login_window(start_url: &str, title: &str) -> Result<String> {
    let helper = embedded_login_helper_path().context("embedded login helper is not available")?;
    let mut command = Command::new(&helper);
    #[cfg(target_os = "windows")]
    command.arg("--kova-login-helper");
    command.arg(start_url).arg(title);
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| format!("failed to launch {}", helper.display()))?;

    let stdout = child.stdout.take().context("missing login helper stdout")?;
    let mut lines = BufReader::new(stdout).lines();
    while let Some(line) = lines.next_line().await? {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let _ = child.kill().await;
        return Ok(trimmed.to_string());
    }

    let status = child.wait().await?;
    bail!("Login window closed before completing sign-in ({status})");
}

pub async fn login_via_embedded_window() -> Result<String> {
    let payload = run_embedded_login_window(GOG_OAUTH_URL, "Sign in to GOG").await?;
    extract_gog_code(&payload).context("GOG login window did not return an authorization code")
}

pub fn extract_gog_code(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let parsed = url::Url::parse(trimmed).ok()?;
        return parsed
            .query_pairs()
            .find(|(k, _)| k == "code")
            .map(|(_, v)| v.to_string());
    }
    Some(trimmed.to_string())
}

fn read_gog_access_token(auth_path: &Path) -> Option<String> {
    read_gog_credentials(auth_path).map(|(token, _)| token)
}

fn read_gog_credentials(auth_path: &Path) -> Option<(String, String)> {
    let text = std::fs::read_to_string(auth_path).ok()?;
    let val: serde_json::Value = serde_json::from_str(&text).ok()?;
    let entry = val.get("46899977096215655").unwrap_or(&val);
    let token = entry.get("access_token")?.as_str()?.to_string();
    let user_id = entry.get("user_id")?.as_str()?.to_string();
    Some((token, user_id))
}

#[derive(Debug, Deserialize, Default)]
struct GogPlaytimeResponse {
    #[serde(default)]
    time_sum: u64,
}

async fn fetch_gog_playtime_minutes(
    client: &Client,
    access_token: &str,
    user_id: &str,
    game_id: u64,
) -> Option<u64> {
    let url = format!("https://gameplay.gog.com/games/{game_id}/users/{user_id}/sessions");
    let resp: GogPlaytimeResponse = client
        .get(&url)
        .bearer_auth(access_token)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    Some(resp.time_sum)
}

fn normalize_gog_base_url(raw: &str) -> String {
    if raw.starts_with("//") {
        format!("https:{raw}")
    } else {
        raw.to_string()
    }
}

fn has_image_extension(url: &str) -> bool {
    url.ends_with(".jpg") || url.ends_with(".png") || url.ends_with(".webp")
}

fn normalize_gog_cover_url(raw: &str) -> String {
    let url = normalize_gog_base_url(raw);
    if has_image_extension(&url) {
        url
    } else {
        format!("{url}_glx_vertical_cover.jpg")
    }
}

fn normalize_gog_hero_url(raw: &str) -> String {
    let url = normalize_gog_base_url(raw);
    if has_image_extension(&url) {
        url
    } else {
        format!("{url}.jpg")
    }
}

#[derive(Debug, Default)]
struct GamesDbArtwork {
    vertical_cover: Option<String>,
    background: Option<String>,
    description: Option<String>,
}

#[derive(Debug, Deserialize, Default)]
struct GamesDbRelease {
    #[serde(default)]
    game: GamesDbGame,
    #[serde(default)]
    summary: HashMap<String, String>,
}

#[derive(Debug, Deserialize, Default)]
struct GamesDbGame {
    #[serde(default)]
    vertical_cover: Option<GamesDbImage>,
    #[serde(default)]
    background: Option<GamesDbImage>,
    #[serde(default)]
    summary: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct GamesDbImage {
    url_format: String,
}

impl GamesDbImage {
    fn resolve(&self) -> String {
        self.url_format
            .replace("{formatter}", "")
            .replace("{ext}", "jpg")
    }
}

async fn fetch_gamesdb_artwork(client: &reqwest::Client, id: u64) -> Option<GamesDbArtwork> {
    let url = format!("https://gamesdb.gog.com/platforms/gog/external_releases/{id}");
    let release: GamesDbRelease = client
        .get(&url)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .await
        .ok()?;
    let description = release
        .summary
        .get("*")
        .or_else(|| release.summary.values().next())
        .or_else(|| release.game.summary.get("*"))
        .or_else(|| release.game.summary.values().next())
        .cloned()
        .filter(|text| !text.trim().is_empty());
    Some(GamesDbArtwork {
        vertical_cover: release.game.vertical_cover.as_ref().map(GamesDbImage::resolve),
        background: release.game.background.as_ref().map(GamesDbImage::resolve),
        description,
    })
}

#[derive(Debug, Deserialize)]
struct GogFilteredProductsResponse {
    #[serde(default)]
    products: Vec<GogProductEntry>,
    #[serde(default, rename = "totalPages")]
    total_pages: usize,
}

#[derive(Debug, Deserialize)]
struct GogProductEntry {
    id: u64,
    title: String,
    #[serde(default)]
    image: Option<String>,
    #[serde(default, rename = "worksOn")]
    works_on: GogWorksOn,
}

#[derive(Debug, Deserialize, Default)]
struct GogWorksOn {
    #[serde(default)]
    #[serde(rename = "Windows")]
    windows: bool,
    #[serde(default)]
    #[serde(rename = "Linux")]
    linux: bool,
}

#[derive(Debug, Deserialize)]
struct GogGameInfo {
    #[serde(rename = "gameId")]
    game_id: String,
    name: String,
    #[serde(default, rename = "playTasks")]
    play_tasks: Vec<GogPlayTask>,
}

#[derive(Debug, Deserialize)]
struct GogPlayTask {
    #[serde(default, rename = "isPrimary")]
    is_primary: bool,
    #[serde(default)]
    path: String,
}

fn find_gog_info_dir(root: &Path, depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(root).ok()?;
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            subdirs.push(p);
            continue;
        }
        if let Some(name) = p.file_name().and_then(|n| n.to_str())
            && name.starts_with("goggame-")
            && name.ends_with(".info")
        {
            return Some(root.to_path_buf());
        }
    }
    if depth == 0 {
        return None;
    }
    for subdir in subdirs {
        if let Some(found) = find_gog_info_dir(&subdir, depth - 1) {
            return Some(found);
        }
    }
    None
}

pub fn resolve_installed_gog_game(root: &Path) -> Option<GameRecord> {
    let dir = find_gog_info_dir(root, 3)?;
    parse_installed_gog_dir(&dir)
}

fn parse_installed_gog_dir(dir: &Path) -> Option<GameRecord> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        let name = p.file_name()?.to_str()?;
        if name.starts_with("goggame-") && name.ends_with(".info") {
            let text = std::fs::read_to_string(&p).ok()?;
            let info: GogGameInfo = serde_json::from_str(&text).ok()?;
            let exe = info
                .play_tasks
                .iter()
                .find(|t| t.is_primary)
                .or_else(|| info.play_tasks.first())
                .map(|t| dir.join(&t.path));

            let mut rec = GameRecord::new(Storefront::Gog, info.game_id, info.name);
            rec.install_state = InstallState::Installed {
                install_path: dir.to_path_buf(),
                executable: exe,
                size_bytes: dir_size_bytes(dir),
            };
            return Some(rec);
        }
    }
    None
}

fn find_gog_primary_executable(dir: &Path) -> Option<PathBuf> {
    if let Some(rec) = resolve_installed_gog_game(dir)
        && let InstallState::Installed { executable, .. } = rec.install_state
        && executable.is_some()
    {
        return executable;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file()
            && p.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("exe"))
                .unwrap_or(false)
        {
            return Some(p);
        }
    }
    None
}

fn dir_size_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = std::fs::read_dir(dir) {
        for entry in entries.flatten() {
            if let Ok(meta) = entry.metadata()
                && meta.is_file()
            {
                total = total.saturating_add(meta.len());
            }
        }
    }
    total
}

/// Parses structured JSON or text progress lines from `gogdl` stdout/stderr.
pub fn parse_gogdl_progress_line(line: &str) -> Option<DownloadProgressUpdate> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed.starts_with('{')
        && let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed)
    {
        let downloaded = val
            .get("downloaded")
            .or_else(|| val.get("downloaded_bytes"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let total = val
            .get("total")
            .or_else(|| val.get("total_bytes"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let speed = val
            .get("speed")
            .or_else(|| val.get("speed_bps"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let percent = val
            .get("progress")
            .or_else(|| val.get("percent"))
            .and_then(|v| v.as_f64())
            .map(|p| p as f32);

        if total > 0 || downloaded > 0 || percent.is_some() {
            return Some(DownloadProgressUpdate {
                downloaded_bytes: downloaded,
                total_bytes: total,
                speed_bps: speed,
                eta_seconds: val.get("eta").and_then(|v| v.as_u64()),
                percent,
            });
        }
    }

    static RE_PROGRESS: OnceLock<Regex> = OnceLock::new();
    static RE_BYTES: OnceLock<Regex> = OnceLock::new();
    static RE_SPEED: OnceLock<Regex> = OnceLock::new();
    static RE_ETA: OnceLock<Regex> = OnceLock::new();

    let re_progress = RE_PROGRESS.get_or_init(|| {
        Regex::new(
            r"(?i)progress:\s*([0-9]+(?:\.[0-9]+)?)(?:\s*%?\s+([0-9]+)\s*/\s*([0-9]+))?",
        )
        .unwrap()
    });
    let re_bytes = RE_BYTES.get_or_init(|| {
        Regex::new(r"(?i)(?:downloaded:|\()\s*([0-9]+(?:\.[0-9]+)?)\s*(KiB|MiB|GiB|KB|MB|GB)?\s*/\s*([0-9]+(?:\.[0-9]+)?)\s*(KiB|MiB|GiB|KB|MB|GB)").unwrap()
    });
    let re_speed = RE_SPEED.get_or_init(|| {
        Regex::new(r"(?i)(?:\+?\s*Download\s*[-:]\s*|(?:download\s+speed|speed)\s*:\s*)([0-9]+(?:\.[0-9]+)?)\s*(B|KiB|MiB|GiB|KB|MB|GB)/s").unwrap()
    });
    let re_eta = RE_ETA.get_or_init(|| {
        Regex::new(r"(?i)ETA:\s*([0-9]{1,3}):([0-9]{2}):([0-9]{2})").unwrap()
    });

    let progress_caps = re_progress.captures(trimmed);
    let percent = progress_caps
        .as_ref()
        .and_then(|c| c.get(1))
        .and_then(|m| m.as_str().parse::<f32>().ok());

    let (downloaded_bytes, total_bytes) = if let Some(caps) = progress_caps.as_ref()
        && let (Some(dl), Some(tot)) = (caps.get(2), caps.get(3))
    {
        (
            dl.as_str().parse::<u64>().unwrap_or(0),
            tot.as_str().parse::<u64>().unwrap_or(0),
        )
    } else if let Some(c) = re_bytes.captures(trimmed) {
        let dl_num = c[1].parse::<f64>().unwrap_or(0.0);
        let dl_unit = c.get(2).map(|m| m.as_str()).unwrap_or(&c[4]);
        let tot_num = c[3].parse::<f64>().unwrap_or(0.0);
        let tot_unit = &c[4];
        (scale_unit(dl_num, dl_unit), scale_unit(tot_num, tot_unit))
    } else {
        (0, 0)
    };

    let speed_bps = re_speed
        .captures(trimmed)
        .map(|c| {
            let num = c[1].parse::<f64>().unwrap_or(0.0);
            scale_unit(num, &c[2])
        })
        .unwrap_or(0);

    let eta_seconds = re_eta.captures(trimmed).map(|c| {
        let h = c[1].parse::<u64>().unwrap_or(0);
        let m = c[2].parse::<u64>().unwrap_or(0);
        let s = c[3].parse::<u64>().unwrap_or(0);
        h * 3600 + m * 60 + s
    }).or_else(|| {
        if speed_bps > 0 && total_bytes > downloaded_bytes {
            Some((total_bytes - downloaded_bytes) / speed_bps)
        } else {
            None
        }
    });

    if percent.is_some() || total_bytes > 0 || speed_bps > 0 {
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

pub(crate) fn scale_unit(value: f64, unit: &str) -> u64 {
    let mult = match unit.to_ascii_lowercase().as_str() {
        "kib" => 1024.0,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        "kb" => 1000.0,
        "mb" => 1_000_000.0,
        "gb" => 1_000_000_000.0,
        _ => 1.0,
    };
    (value * mult) as u64
}
