use crate::models::{AccountInfo, DownloadTask, GameId, GameLaunchConfig, GameRecord, Storefront};
use std::cmp::Ordering;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibraryFilter {
    #[default]
    All,
    Installed,
    Steam,
    Gog,
    Epic,
    Favorites,
    Hidden,
}

impl LibraryFilter {
    pub const PRIMARY_TABS: [LibraryFilter; 7] = [
        LibraryFilter::All,
        LibraryFilter::Installed,
        LibraryFilter::Steam,
        LibraryFilter::Gog,
        LibraryFilter::Epic,
        LibraryFilter::Favorites,
        LibraryFilter::Hidden,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LibraryFilter::All => "All",
            LibraryFilter::Installed => "Installed",
            LibraryFilter::Steam => "Steam",
            LibraryFilter::Gog => "GOG",
            LibraryFilter::Epic => "Epic",
            LibraryFilter::Favorites => "Favorites",
            LibraryFilter::Hidden => "Hidden",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LibrarySort {
    #[default]
    LastPlayed,
    TitleAsc,
    PlaytimeDesc,
}

impl LibrarySort {
    pub const ALL: [LibrarySort; 3] = [
        LibrarySort::LastPlayed,
        LibrarySort::TitleAsc,
        LibrarySort::PlaytimeDesc,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            LibrarySort::LastPlayed => "Last Played",
            LibrarySort::TitleAsc => "A-Z",
            LibrarySort::PlaytimeDesc => "Playtime",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            LibrarySort::LastPlayed => LibrarySort::TitleAsc,
            LibrarySort::TitleAsc => LibrarySort::PlaytimeDesc,
            LibrarySort::PlaytimeDesc => LibrarySort::LastPlayed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LibraryQuery {
    pub filter: LibraryFilter,
    pub sort: LibrarySort,
    pub search: String,
    pub include_hidden: bool,
}

#[derive(Debug, Default)]
pub struct LibraryIndex {
    games: HashMap<GameId, GameRecord>,
    configs: HashMap<GameId, GameLaunchConfig>,
    downloads: HashMap<String, DownloadTask>,
    accounts: HashMap<Storefront, AccountInfo>,
}

impl LibraryIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(
        games: Vec<GameRecord>,
        configs: Vec<(GameId, GameLaunchConfig)>,
        downloads: Vec<DownloadTask>,
        accounts: Vec<AccountInfo>,
    ) -> Self {
        let mut index = Self::new();
        for mut g in games {
            g.ensure_sort_title();
            index.games.insert(g.id.clone(), g);
        }
        for (id, cfg) in configs {
            index.configs.insert(id, cfg);
        }
        for d in downloads {
            index.downloads.insert(d.task_id.clone(), d);
        }
        for a in accounts {
            index.accounts.insert(a.storefront, a);
        }
        index
    }

    pub fn upsert_game(&mut self, mut game: GameRecord) {
        game.ensure_sort_title();
        self.games.insert(game.id.clone(), game);
    }

    pub fn remove_game(&mut self, id: &GameId) -> Option<GameRecord> {
        self.games.remove(id)
    }

    pub fn get_game(&self, id: &GameId) -> Option<&GameRecord> {
        self.games.get(id)
    }

    pub fn get_game_mut(&mut self, id: &GameId) -> Option<&mut GameRecord> {
        self.games.get_mut(id)
    }

    pub fn all_games(&self) -> impl Iterator<Item = &GameRecord> {
        self.games.values()
    }

    pub fn game_count(&self) -> usize {
        self.games.len()
    }

    pub fn installed_count(&self) -> usize {
        self.games
            .values()
            .filter(|g| !g.is_hidden && g.install_state.is_installed())
            .count()
    }

    pub fn set_config(&mut self, id: GameId, cfg: GameLaunchConfig) {
        self.configs.insert(id, cfg);
    }

    pub fn get_config(&self, id: &GameId) -> GameLaunchConfig {
        self.configs.get(id).cloned().unwrap_or_default()
    }

    pub fn upsert_download(&mut self, task: DownloadTask) {
        self.downloads.insert(task.task_id.clone(), task);
    }

    pub fn remove_download(&mut self, task_id: &str) -> Option<DownloadTask> {
        self.downloads.remove(task_id)
    }

    pub fn get_download(&self, task_id: &str) -> Option<&DownloadTask> {
        self.downloads.get(task_id)
    }

    pub fn downloads(&self) -> Vec<DownloadTask> {
        let mut list: Vec<_> = self.downloads.values().cloned().collect();
        list.sort_by(|a, b| {
            let rank = |s: &crate::models::DownloadStatus| match s {
                crate::models::DownloadStatus::Active => 0,
                crate::models::DownloadStatus::Queued => 1,
                crate::models::DownloadStatus::Paused => 2,
                crate::models::DownloadStatus::Failed(_) => 3,
                crate::models::DownloadStatus::Completed => 4,
            };
            rank(&a.status)
                .cmp(&rank(&b.status))
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| a.title.cmp(&b.title))
        });
        list
    }

    pub fn active_download_count(&self) -> usize {
        self.downloads
            .values()
            .filter(|t| t.status.is_active_or_queued())
            .count()
    }

    pub fn set_account(&mut self, info: AccountInfo) {
        self.accounts.insert(info.storefront, info);
    }

    pub fn get_account(&self, storefront: Storefront) -> AccountInfo {
        self.accounts
            .get(&storefront)
            .cloned()
            .unwrap_or_else(|| AccountInfo::signed_out(storefront))
    }

    pub fn query(&self, query: &LibraryQuery) -> Vec<GameRecord> {
        let needle = query.search.trim().to_ascii_lowercase();
        let mut results: Vec<GameRecord> = self
            .games
            .values()
            .filter(|game| {
                match query.filter {
                    LibraryFilter::Hidden => {
                        if !game.is_hidden {
                            return false;
                        }
                    }
                    _ => {
                        if game.is_hidden && !query.include_hidden {
                            return false;
                        }
                    }
                }

                let matches_filter = match query.filter {
                    LibraryFilter::All => true,
                    LibraryFilter::Installed => game.install_state.is_installed(),
                    LibraryFilter::Steam => game.storefront == Storefront::Steam,
                    LibraryFilter::Gog => game.storefront == Storefront::Gog,
                    LibraryFilter::Epic => game.storefront == Storefront::Epic,
                    LibraryFilter::Favorites => game.is_favorite,
                    LibraryFilter::Hidden => game.is_hidden,
                };
                if !matches_filter {
                    return false;
                }

                if !needle.is_empty() && !game.title.to_ascii_lowercase().contains(&needle) {
                    return false;
                }

                true
            })
            .cloned()
            .collect();

        results.sort_by(|a, b| compare_games(a, b, query.sort));
        results
    }
}

fn compare_games(a: &GameRecord, b: &GameRecord, sort: LibrarySort) -> Ordering {
    match sort {
        LibrarySort::LastPlayed => {
            b.last_played_at
                .cmp(&a.last_played_at)
                .then_with(|| {
                    b.install_state
                        .is_installed()
                        .cmp(&a.install_state.is_installed())
                })
                .then_with(|| a.sort_title.cmp(&b.sort_title))
                .then_with(|| a.title.cmp(&b.title))
        }
        LibrarySort::TitleAsc => a
            .sort_title
            .cmp(&b.sort_title)
            .then_with(|| a.title.cmp(&b.title))
            .then_with(|| a.id.cmp(&b.id)),
        LibrarySort::PlaytimeDesc => b
            .playtime_seconds
            .cmp(&a.playtime_seconds)
            .then_with(|| a.sort_title.cmp(&b.sort_title))
            .then_with(|| a.title.cmp(&b.title)),
    }
}
