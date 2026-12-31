pub mod artwork;
pub mod config;
pub mod library_index;
pub mod models;
pub mod playtime;
pub mod process;
pub mod storage;
pub mod store;

pub use artwork::{ArtworkCache, ArtworkKind};
pub use config::{AccentColor, AppConfig, CompatibilityConfig, DisplayConfig, DownloadConfig, EpicConfig, GogConfig, GlyphStyle, LauncherPaths, SteamConfig, ThemeMode, UiScale};
pub use library_index::{LibraryFilter, LibraryIndex, LibraryQuery, LibrarySort};
pub use models::{
    AccountInfo, AuthState, DownloadStatus, DownloadTask, GameId, GameLaunchConfig, GameRecord,
    InstallState, PlatformSupport, Storefront,
};
pub use playtime::{ActiveGameSession, PlaytimeTracker};
pub use storage::{CURRENT_SCHEMA_VERSION, DatabaseStore};
pub use store::LibraryStore;
