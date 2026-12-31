pub mod power;
pub mod proton_ge;
pub mod runner;

pub fn linux_compatibility_supported() -> bool {
    cfg!(target_os = "linux")
}

pub use power::{PlatformPowerProvider, PowerAction, PowerCapabilities, SystemPowerProvider};
pub use proton_ge::{
    ProtonGeRelease, fetch_proton_ge_releases, install_proton_ge_release,
    install_proton_ge_release_with_progress,
};
pub use runner::{
    RunnerInfo, RunnerKind, discover_runners, launch_prepared_game, split_launch_args,
};
