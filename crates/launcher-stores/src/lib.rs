pub mod cli_tools;
pub mod download_manager;
pub mod epic;
pub mod gog;
pub mod provider;
pub mod steam;

pub use cli_tools::{CliToolKind, CliToolStatus, detect_tool, install_tool_from_github};
pub use download_manager::{DiskSpaceInfo, DownloadManager, query_disk_space};
pub use epic::{EpicAdapter, parse_legendary_library_json, parse_legendary_progress_line};
pub use gog::{GogAdapter, parse_gogdl_progress_line};
pub use provider::{PreparedLaunch, StorefrontProvider};
pub use steam::{
    SteamAdapter, SteamAppManifest, SteamLoginUser, parse_app_manifest, parse_library_folders,
    parse_login_users,
};
