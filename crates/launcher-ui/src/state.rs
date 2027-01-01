use launcher_core::{GameId, LibraryFilter, Storefront};
use launcher_runner::{PowerAction, ProtonGeRelease, RunnerInfo};
use launcher_stores::CliToolStatus;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AppTab {
    #[default]
    Library,
    Downloads,
    Settings,
}

impl AppTab {
    pub const ALL: [AppTab; 3] = [AppTab::Library, AppTab::Downloads, AppTab::Settings];

    pub fn label(&self) -> &'static str {
        match self {
            AppTab::Library => "Library",
            AppTab::Downloads => "Downloads",
            AppTab::Settings => "Settings",
        }
    }

    pub fn icon_path(&self) -> &'static str {
        match self {
            AppTab::Library => "icon-library.svg",
            AppTab::Downloads => "icon-downloads.svg",
            AppTab::Settings => "icon-settings.svg",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            AppTab::Library => AppTab::Downloads,
            AppTab::Downloads => AppTab::Settings,
            AppTab::Settings => AppTab::Library,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            AppTab::Library => AppTab::Settings,
            AppTab::Downloads => AppTab::Library,
            AppTab::Settings => AppTab::Downloads,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsCategory {
    #[default]
    AccountsSync,
    Appearance,
    StorageCli,
    Compatibility,
    DisplayInput,
}

impl SettingsCategory {
    pub const ALL: [SettingsCategory; 5] = [
        SettingsCategory::AccountsSync,
        SettingsCategory::Appearance,
        SettingsCategory::StorageCli,
        SettingsCategory::Compatibility,
        SettingsCategory::DisplayInput,
    ];

    pub fn available() -> Vec<SettingsCategory> {
        Self::ALL
            .into_iter()
            .filter(|category| category.is_available())
            .collect()
    }

    pub fn is_available(self) -> bool {
        self != SettingsCategory::Compatibility || launcher_runner::linux_compatibility_supported()
    }

    pub fn label(&self) -> &'static str {
        match self {
            SettingsCategory::AccountsSync => "Accounts & Sync",
            SettingsCategory::Appearance => "Appearance",
            SettingsCategory::StorageCli => "Storage & CLI Tools",
            SettingsCategory::Compatibility => "Compatibility",
            SettingsCategory::DisplayInput => "Display & Input",
        }
    }

    pub fn icon_path(&self) -> &'static str {
        match self {
            SettingsCategory::AccountsSync => "icon-cloud.svg",
            SettingsCategory::Appearance => "icon-palette.svg",
            SettingsCategory::StorageCli => "icon-drive.svg",
            SettingsCategory::Compatibility => "icon-compatibility.svg",
            SettingsCategory::DisplayInput => "icon-display.svg",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownOption {
    ExitToDesktop,
    Sleep,
    Restart,
    Shutdown,
    Cancel,
}

impl ShutdownOption {
    pub const ALL: [ShutdownOption; 5] = [
        ShutdownOption::ExitToDesktop,
        ShutdownOption::Sleep,
        ShutdownOption::Restart,
        ShutdownOption::Shutdown,
        ShutdownOption::Cancel,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            ShutdownOption::ExitToDesktop => "Exit to Desktop",
            ShutdownOption::Sleep => "Sleep",
            ShutdownOption::Restart => "Restart System",
            ShutdownOption::Shutdown => "Shut Down System",
            ShutdownOption::Cancel => "Cancel",
        }
    }

    pub fn to_power_action(&self) -> Option<PowerAction> {
        match self {
            ShutdownOption::ExitToDesktop => Some(PowerAction::ExitToDesktop),
            ShutdownOption::Sleep => Some(PowerAction::Sleep),
            ShutdownOption::Restart => Some(PowerAction::Restart),
            ShutdownOption::Shutdown => Some(PowerAction::Shutdown),
            ShutdownOption::Cancel => None,
        }
    }
}

pub const LIBRARY_DROPDOWN_FILTERS: [LibraryFilter; 4] = [
    LibraryFilter::Hidden,
    LibraryFilter::Steam,
    LibraryFilter::Gog,
    LibraryFilter::Epic,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryToolbarItem {
    FilterAll,
    FilterInstalled,
    FilterFavorites,
    Dropdown,
    Search,
    Sort,
    Sync,
}

impl LibraryToolbarItem {
    pub const ALL: [LibraryToolbarItem; 7] = [
        LibraryToolbarItem::FilterAll,
        LibraryToolbarItem::FilterInstalled,
        LibraryToolbarItem::FilterFavorites,
        LibraryToolbarItem::Dropdown,
        LibraryToolbarItem::Search,
        LibraryToolbarItem::Sort,
        LibraryToolbarItem::Sync,
    ];

    pub fn from_filter(filter: LibraryFilter) -> Self {
        match filter {
            LibraryFilter::All => LibraryToolbarItem::FilterAll,
            LibraryFilter::Installed => LibraryToolbarItem::FilterInstalled,
            LibraryFilter::Favorites => LibraryToolbarItem::FilterFavorites,
            LibraryFilter::Steam
            | LibraryFilter::Gog
            | LibraryFilter::Epic
            | LibraryFilter::Hidden => LibraryToolbarItem::Dropdown,
        }
    }

    pub fn from_column(col: usize, columns: usize) -> Self {
        let slots = columns.max(1);
        let col = col.min(slots - 1);
        if col < (slots + 1) / 2 {
            LibraryToolbarItem::FilterAll
        } else {
            LibraryToolbarItem::Search
        }
    }

    pub fn filter(self) -> Option<LibraryFilter> {
        match self {
            LibraryToolbarItem::FilterAll => Some(LibraryFilter::All),
            LibraryToolbarItem::FilterInstalled => Some(LibraryFilter::Installed),
            LibraryToolbarItem::FilterFavorites => Some(LibraryFilter::Favorites),
            _ => None,
        }
    }

    fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|item| *item == self)
            .unwrap_or(0)
    }

    pub fn prev(self) -> Self {
        Self::ALL[self.index().saturating_sub(1)]
    }

    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1).min(Self::ALL.len() - 1)]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ActiveModal {
    #[default]
    None,
    Onboarding,
    GameDetail(GameId),
    PerGameSettings(GameId),
    ShutdownMenu,
    ShutdownConfirm(PowerAction),
    AuthPrompt(Storefront),
}

#[derive(Debug, Clone)]
pub struct ToastMessage {
    pub text: String,
    pub is_error: bool,
    pub expires_at: Instant,
}

#[derive(Debug, Clone, Default)]
pub struct PerGameDraft {
    pub runner_id: Option<String>,
    pub wine_prefix_path: String,
    pub launch_args: String,
    pub gamemode_enabled: bool,
    pub mangohud_enabled: bool,
    pub cloud_save_sync: bool,
}

#[derive(Debug, Clone, Default)]
pub struct ProtonInstallProgress {
    pub tag_name: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub extracting: bool,
}

#[derive(Debug, Clone, Default)]
pub struct SettingsDraft {
    pub panel_focus: Option<usize>,
    pub steam_path: String,
    pub gog_install_dir: String,
    pub epic_install_dir: String,
    pub auth_code_input: String,
    pub discovered_runners: Vec<RunnerInfo>,
    pub proton_releases: Vec<ProtonGeRelease>,
    pub proton_loading: bool,
    pub proton_install: Option<ProtonInstallProgress>,
    pub installing_tool: Option<String>,
    pub cli_tool_statuses: Option<Vec<CliToolStatus>>,
    pub cli_tools_loading: bool,
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = 1024.0 * 1024.0;
    const GIB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.1} GB", b / GIB)
    } else if b >= MIB {
        format!("{:.1} MB", b / MIB)
    } else if b >= KIB {
        format!("{:.0} KB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_speed(bps: u64) -> String {
    if bps == 0 {
        return "--".to_string();
    }
    format!("{}/s", format_bytes(bps))
}

pub fn format_eta(seconds: Option<u64>) -> String {
    let Some(s) = seconds else {
        return "--".to_string();
    };
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}h {m:02}m")
    } else if m > 0 {
        format!("{m}m {sec:02}s")
    } else {
        format!("{sec}s")
    }
}
