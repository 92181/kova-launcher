use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Storefront {
    Steam,
    Gog,
    Epic,
}

impl Storefront {
    pub fn as_str(&self) -> &'static str {
        match self {
            Storefront::Steam => "steam",
            Storefront::Gog => "gog",
            Storefront::Epic => "epic",
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            Storefront::Steam => "Steam",
            Storefront::Gog => "GOG",
            Storefront::Epic => "Epic",
        }
    }
}

impl fmt::Display for Storefront {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Storefront {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "steam" => Ok(Storefront::Steam),
            "gog" => Ok(Storefront::Gog),
            "epic" | "egs" => Ok(Storefront::Epic),
            other => Err(format!("unknown storefront: {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GameId {
    pub storefront: Storefront,
    pub app_id: String,
}

impl GameId {
    pub fn new(storefront: Storefront, app_id: impl Into<String>) -> Self {
        Self {
            storefront,
            app_id: app_id.into(),
        }
    }

    pub fn as_db_key(&self) -> (&str, &str) {
        (self.storefront.as_str(), self.app_id.as_str())
    }
}

impl From<(Storefront, String)> for GameId {
    fn from((storefront, app_id): (Storefront, String)) -> Self {
        Self { storefront, app_id }
    }
}

impl fmt::Display for GameId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.storefront.as_str(), self.app_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PlatformSupport {
    #[default]
    Windows,
    Linux,
    Both,
}

impl PlatformSupport {
    pub fn supports_current_os(&self) -> bool {
        #[cfg(target_os = "windows")]
        {
            matches!(self, PlatformSupport::Windows | PlatformSupport::Both)
        }
        #[cfg(target_os = "linux")]
        {
            matches!(self, PlatformSupport::Linux | PlatformSupport::Both)
        }
        #[cfg(not(any(target_os = "windows", target_os = "linux")))]
        {
            true
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum InstallState {
    #[default]
    NotInstalled,
    Queued,
    Downloading {
        #[serde(default)]
        downloaded_bytes: u64,
        #[serde(default)]
        total_bytes: u64,
        #[serde(default)]
        speed_bps: u64,
    },
    Installed {
        install_path: PathBuf,
        #[serde(default)]
        executable: Option<PathBuf>,
        #[serde(default)]
        size_bytes: u64,
    },
    UpdateAvailable {
        #[serde(default)]
        install_path: Option<PathBuf>,
        #[serde(default)]
        executable: Option<PathBuf>,
        #[serde(default)]
        size_bytes: u64,
    },
}

impl InstallState {
    pub fn is_installed(&self) -> bool {
        matches!(
            self,
            InstallState::Installed { .. } | InstallState::UpdateAvailable { .. }
        )
    }

    pub fn is_downloading(&self) -> bool {
        matches!(self, InstallState::Downloading { .. } | InstallState::Queued)
    }

    pub fn install_path(&self) -> Option<&PathBuf> {
        match self {
            InstallState::Installed { install_path, .. } => Some(install_path),
            InstallState::UpdateAvailable { install_path, .. } => install_path.as_ref(),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameRecord {
    pub id: GameId,
    pub title: String,
    #[serde(default)]
    pub sort_title: String,
    pub storefront: Storefront,
    pub store_app_id: String,
    #[serde(default)]
    pub install_state: InstallState,
    #[serde(default)]
    pub playtime_seconds: u64,
    #[serde(default)]
    pub last_played_at: Option<i64>,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub is_hidden: bool,
    #[serde(default)]
    pub auto_hide_checked: bool,
    #[serde(default)]
    pub cover_url: Option<String>,
    #[serde(default)]
    pub hero_url: Option<String>,
    #[serde(default)]
    pub cover_local_path: Option<PathBuf>,
    #[serde(default)]
    pub hero_local_path: Option<PathBuf>,
    #[serde(default)]
    pub platform_support: PlatformSupport,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub developer: Option<String>,
    #[serde(default)]
    pub publisher: Option<String>,
    #[serde(default)]
    pub wine_game_id: Option<String>,
}

impl GameRecord {
    pub fn new(storefront: Storefront, store_app_id: impl Into<String>, title: impl Into<String>) -> Self {
        let store_app_id = store_app_id.into();
        let title = title.into();
        let sort_title = compute_sort_title(&title);
        Self {
            id: GameId::new(storefront, store_app_id.clone()),
            title,
            sort_title,
            storefront,
            store_app_id,
            install_state: InstallState::NotInstalled,
            playtime_seconds: 0,
            last_played_at: None,
            is_favorite: false,
            is_hidden: false,
            auto_hide_checked: false,
            cover_url: None,
            hero_url: None,
            cover_local_path: None,
            hero_local_path: None,
            platform_support: PlatformSupport::Windows,
            description: None,
            developer: None,
            publisher: None,
            wine_game_id: None,
        }
    }

    pub fn ensure_sort_title(&mut self) {
        if self.sort_title.is_empty() {
            self.sort_title = compute_sort_title(&self.title);
        }
    }

    pub fn formatted_playtime(&self) -> String {
        if self.playtime_seconds == 0 {
            return "Never played".to_string();
        }
        let hours = self.playtime_seconds / 3600;
        let minutes = (self.playtime_seconds % 3600) / 60;
        if hours > 0 {
            format!("{hours}h {minutes}m")
        } else if minutes > 0 {
            format!("{minutes}m")
        } else {
            "< 1m".to_string()
        }
    }
}

pub fn compute_sort_title(title: &str) -> String {
    let lower = title.trim().to_ascii_lowercase();
    let stripped = lower
        .strip_prefix("the ")
        .or_else(|| lower.strip_prefix("a "))
        .or_else(|| lower.strip_prefix("an "))
        .unwrap_or(&lower);
    stripped.trim().to_string()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct GameLaunchConfig {
    #[serde(default)]
    pub runner_id: Option<String>,
    #[serde(default)]
    pub wine_prefix_path: Option<PathBuf>,
    #[serde(default)]
    pub launch_args: String,
    #[serde(default)]
    pub env_vars: BTreeMap<String, String>,
    #[serde(default)]
    pub gamemode_enabled: bool,
    #[serde(default)]
    pub mangohud_enabled: bool,
    #[serde(default)]
    pub cloud_save_sync: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "status", content = "detail", rename_all = "snake_case")]
pub enum DownloadStatus {
    #[default]
    Queued,
    Active,
    Paused,
    Completed,
    Failed(String),
}

impl DownloadStatus {
    pub fn is_active_or_queued(&self) -> bool {
        matches!(self, DownloadStatus::Queued | DownloadStatus::Active)
    }

    pub fn is_running(&self) -> bool {
        matches!(self, DownloadStatus::Active)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadTask {
    pub task_id: String,
    pub game_id: GameId,
    pub title: String,
    pub storefront: Storefront,
    #[serde(default)]
    pub status: DownloadStatus,
    #[serde(default)]
    pub downloaded_bytes: u64,
    #[serde(default)]
    pub total_bytes: u64,
    #[serde(default)]
    pub speed_bps: u64,
    #[serde(default)]
    pub eta_seconds: Option<u64>,
    #[serde(default)]
    pub is_read_only: bool,
    #[serde(default)]
    pub install_dir: Option<PathBuf>,
    #[serde(default)]
    pub updated_at: i64,
}

impl DownloadTask {
    pub fn progress_ratio(&self) -> f32 {
        if self.total_bytes == 0 {
            0.0
        } else {
            (self.downloaded_bytes as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(tag = "state", content = "message", rename_all = "snake_case")]
pub enum AuthState {
    #[default]
    SignedOut,
    Authenticated,
    Error(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountInfo {
    pub storefront: Storefront,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub auth_state: AuthState,
    #[serde(default)]
    pub last_sync_at: Option<i64>,
}

impl AccountInfo {
    pub fn signed_out(storefront: Storefront) -> Self {
        Self {
            storefront,
            username: None,
            account_id: None,
            auth_state: AuthState::SignedOut,
            last_sync_at: None,
        }
    }
}
