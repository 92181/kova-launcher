use anyhow::{Context, Result};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiScale {
    #[default]
    Scale100,
    Scale125,
    Scale150,
    Scale200,
}

impl UiScale {
    pub const ALL: [UiScale; 4] = [
        UiScale::Scale100,
        UiScale::Scale125,
        UiScale::Scale150,
        UiScale::Scale200,
    ];

    pub fn factor(&self) -> f32 {
        match self {
            UiScale::Scale100 => 1.0,
            UiScale::Scale125 => 1.25,
            UiScale::Scale150 => 1.5,
            UiScale::Scale200 => 2.0,
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            UiScale::Scale100 => "100%",
            UiScale::Scale125 => "125%",
            UiScale::Scale150 => "150%",
            UiScale::Scale200 => "200%",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            UiScale::Scale100 => UiScale::Scale125,
            UiScale::Scale125 => UiScale::Scale150,
            UiScale::Scale150 => UiScale::Scale200,
            UiScale::Scale200 => UiScale::Scale100,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum GlyphStyle {
    #[default]
    Auto,
    Xbox,
    PlayStation,
    SteamDeck,
}

impl GlyphStyle {
    pub fn label(&self) -> &'static str {
        match self {
            GlyphStyle::Auto => "Auto",
            GlyphStyle::Xbox => "Xbox",
            GlyphStyle::PlayStation => "PlayStation",
            GlyphStyle::SteamDeck => "Steam Deck",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            GlyphStyle::Auto => GlyphStyle::Xbox,
            GlyphStyle::Xbox => GlyphStyle::PlayStation,
            GlyphStyle::PlayStation => GlyphStyle::SteamDeck,
            GlyphStyle::SteamDeck => GlyphStyle::Auto,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AccentColor {
    #[default]
    Blue,
    Purple,
    Green,
    #[serde(alias = "orange")]
    Gold,
    Rose,
    Cyan,
}

impl AccentColor {
    pub const ALL: [AccentColor; 6] = [
        AccentColor::Blue,
        AccentColor::Purple,
        AccentColor::Green,
        AccentColor::Gold,
        AccentColor::Rose,
        AccentColor::Cyan,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            AccentColor::Blue => "Blue",
            AccentColor::Purple => "Purple",
            AccentColor::Green => "Green",
            AccentColor::Gold => "Gold",
            AccentColor::Rose => "Rose",
            AccentColor::Cyan => "Cyan",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    Light,
    #[default]
    Charcoal,
    Black,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::Light, ThemeMode::Charcoal, ThemeMode::Black];

    pub fn label(&self) -> &'static str {
        match self {
            ThemeMode::Light => "Light",
            ThemeMode::Charcoal => "Charcoal",
            ThemeMode::Black => "Black",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SteamConfig {
    #[serde(default)]
    pub custom_steam_path: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GogConfig {
    #[serde(default = "default_gog_install_dir")]
    pub default_install_dir: PathBuf,
    #[serde(default = "default_true")]
    pub enable_cloud_saves: bool,
    #[serde(default)]
    pub gogdl_path: Option<PathBuf>,
}

impl Default for GogConfig {
    fn default() -> Self {
        Self {
            default_install_dir: default_gog_install_dir(),
            enable_cloud_saves: true,
            gogdl_path: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EpicConfig {
    #[serde(default = "default_epic_install_dir")]
    pub default_install_dir: PathBuf,
    #[serde(default)]
    pub legendary_path: Option<PathBuf>,
    #[serde(default)]
    pub offline_mode: bool,
}

impl Default for EpicConfig {
    fn default() -> Self {
        Self {
            default_install_dir: default_epic_install_dir(),
            legendary_path: None,
            offline_mode: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompatibilityConfig {
    #[serde(default)]
    pub default_runner_id: Option<String>,
    #[serde(default)]
    pub umu_path: Option<PathBuf>,
    #[serde(default)]
    pub default_gamemode: bool,
    #[serde(default)]
    pub default_mangohud: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadConfig {
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent_downloads: usize,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            max_concurrent_downloads: default_max_concurrent(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    #[serde(default = "default_true")]
    pub fullscreen: bool,
    #[serde(default)]
    pub ui_scale: UiScale,
    #[serde(default)]
    pub glyph_style: GlyphStyle,
    #[serde(default)]
    pub accent_color: AccentColor,
    #[serde(default)]
    pub theme: ThemeMode,
    #[serde(default = "default_true", alias = "gamecard_overlays")]
    pub gamecard_badges: bool,
    #[serde(default = "default_true")]
    pub gamecard_title: bool,
    #[serde(default = "default_true")]
    pub auto_sync_on_startup: bool,
}

impl Default for DisplayConfig {
    fn default() -> Self {
        Self {
            fullscreen: true,
            ui_scale: UiScale::Scale100,
            glyph_style: GlyphStyle::Auto,
            accent_color: AccentColor::Blue,
            theme: ThemeMode::Charcoal,
            gamecard_badges: true,
            gamecard_title: true,
            auto_sync_on_startup: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AppConfig {
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub steam: SteamConfig,
    #[serde(default)]
    pub gog: GogConfig,
    #[serde(default)]
    pub epic: EpicConfig,
    #[serde(default)]
    pub compatibility: CompatibilityConfig,
    #[serde(default)]
    pub downloads: DownloadConfig,
    #[serde(default)]
    pub display: DisplayConfig,
}

impl AppConfig {
    pub fn load_or_default(path: &Path) -> Result<Self> {
        if !path.exists() {
            let cfg = Self::default();
            cfg.save(path)?;
            return Ok(cfg);
        }
        let text = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read config at {}", path.display()))?;
        let cfg: AppConfig = toml::from_str(&text)
            .with_context(|| format!("failed to parse config TOML at {}", path.display()))?;
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let text = toml::to_string_pretty(self)?;
        std::fs::write(path, text)?;
        Ok(())
    }
}

#[derive(Debug, Clone)]
pub struct LauncherPaths {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub config_file: PathBuf,
    pub db_file: PathBuf,
    pub artwork_dir: PathBuf,
    pub bin_dir: PathBuf,
    pub runners_dir: PathBuf,
    pub prefixes_dir: PathBuf,
    pub auth_dir: PathBuf,
}

impl LauncherPaths {
    pub fn discover() -> Result<Self> {
        let proj = ProjectDirs::from("", "", "deck-launcher")
            .context("unable to resolve platform config/data directories")?;
        Self::from_roots(proj.config_dir().to_path_buf(), proj.data_local_dir().to_path_buf())
    }

    pub fn from_roots(config_dir: PathBuf, data_dir: PathBuf) -> Result<Self> {
        let artwork_dir = data_dir.join("artwork");
        let bin_dir = data_dir.join("bin");
        let runners_dir = data_dir.join("runners");
        let prefixes_dir = data_dir.join("prefixes");
        let auth_dir = config_dir.join("auth");
        let paths = Self {
            config_file: config_dir.join("config.toml"),
            db_file: data_dir.join("library.redb"),
            config_dir,
            data_dir,
            artwork_dir,
            bin_dir,
            runners_dir,
            prefixes_dir,
            auth_dir,
        };
        paths.ensure_dirs()?;
        Ok(paths)
    }

    pub fn ensure_dirs(&self) -> Result<()> {
        for dir in [
            &self.config_dir,
            &self.data_dir,
            &self.artwork_dir,
            &self.bin_dir,
            &self.runners_dir,
            &self.prefixes_dir,
            &self.auth_dir,
        ] {
            std::fs::create_dir_all(dir)?;
        }
        Ok(())
    }

    pub fn gog_auth_config_path(&self) -> PathBuf {
        self.auth_dir.join("gogdl-auth.json")
    }

    pub fn default_wine_prefix_for(&self, game_id: &crate::models::GameId) -> PathBuf {
        let safe_id: String = game_id
            .app_id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.prefixes_dir
            .join(format!("{}_{}", game_id.storefront.as_str(), safe_id))
    }
}

fn default_true() -> bool {
    true
}

fn default_max_concurrent() -> usize {
    2
}

fn default_base_games_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.home_dir().to_path_buf().into())
        .unwrap_or_else(|| PathBuf::from("."))
        .join("Games")
}

fn default_gog_install_dir() -> PathBuf {
    default_base_games_dir().join("GOG")
}

fn default_epic_install_dir() -> PathBuf {
    default_base_games_dir().join("Epic")
}
