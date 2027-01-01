use crate::artwork::{ArtworkCache, ArtworkKind};
use crate::config::{AppConfig, LauncherPaths};
use crate::library_index::{LibraryIndex, LibraryQuery};
use crate::models::{
    AccountInfo, DownloadTask, GameId, GameLaunchConfig, GameRecord, InstallState, Storefront,
};
use crate::playtime::{PlaytimeTracker, now_unix_seconds};
use crate::storage::DatabaseStore;
use anyhow::Result;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};

#[derive(Clone)]
pub struct LibraryStore {
    paths: LauncherPaths,
    db: Arc<DatabaseStore>,
    index: Arc<RwLock<LibraryIndex>>,
    config: Arc<RwLock<AppConfig>>,
    artwork: ArtworkCache,
    playtime: PlaytimeTracker,
}

impl LibraryStore {
    pub fn open_default() -> Result<Self> {
        let paths = LauncherPaths::discover()?;
        Self::open_with_paths(paths)
    }

    pub fn open_with_paths(paths: LauncherPaths) -> Result<Self> {
        let db = Arc::new(DatabaseStore::open(&paths.db_file)?);
        let config = AppConfig::load_or_default(&paths.config_file)?;
        let games = db.list_games()?;
        let configs = db.list_game_configs()?;
        let downloads = db.list_download_tasks()?;
        let accounts = db.list_accounts()?;

        let index = LibraryIndex::load(games, configs, downloads, accounts);
        let artwork = ArtworkCache::new(paths.artwork_dir.clone())?;

        Ok(Self {
            paths,
            db,
            index: Arc::new(RwLock::new(index)),
            config: Arc::new(RwLock::new(config)),
            artwork,
            playtime: PlaytimeTracker::new(),
        })
    }

    pub fn paths(&self) -> &LauncherPaths {
        &self.paths
    }

    pub fn artwork(&self) -> &ArtworkCache {
        &self.artwork
    }

    pub fn playtime(&self) -> &PlaytimeTracker {
        &self.playtime
    }

    pub fn config(&self) -> AppConfig {
        self.config
            .read()
            .map(|c| c.clone())
            .unwrap_or_default()
    }

    pub fn update_config(&self, f: impl FnOnce(&mut AppConfig)) -> Result<AppConfig> {
        let updated = {
            let mut guard = self.config.write().expect("config lock poisoned");
            f(&mut guard);
            guard.clone()
        };
        updated.save(&self.paths.config_file)?;
        Ok(updated)
    }

    pub fn query_games(&self, query: &LibraryQuery) -> Vec<GameRecord> {
        self.index
            .read()
            .map(|idx| idx.query(query))
            .unwrap_or_default()
    }

    pub fn get_game(&self, id: &GameId) -> Option<GameRecord> {
        self.index
            .read()
            .ok()
            .and_then(|idx| idx.get_game(id).cloned())
    }

    pub fn remove_game(&self, id: &GameId) -> Result<bool> {
        let removed = self.db.remove_game(id)?;
        if removed {
            let mut idx = self.index.write().expect("index lock poisoned");
            idx.remove_game(id);
        }
        Ok(removed)
    }

    pub fn game_count(&self) -> usize {
        self.index
            .read()
            .map(|idx| idx.game_count())
            .unwrap_or(0)
    }

    pub fn installed_count(&self) -> usize {
        self.index
            .read()
            .map(|idx| idx.installed_count())
            .unwrap_or(0)
    }

    pub fn upsert_game(&self, game: GameRecord) -> Result<()> {
        self.db.upsert_game(&game)?;
        let mut idx = self.index.write().expect("index lock poisoned");
        idx.upsert_game(game);
        Ok(())
    }

    /// Merges synced storefront games with existing records (preserving user playtime, favorites, hidden, and local artwork).
    pub fn merge_synced_games(
        &self,
        storefront: Storefront,
        incoming: Vec<GameRecord>,
        remove_missing_not_installed: bool,
    ) -> Result<()> {
        let mut merged_batch = Vec::with_capacity(incoming.len());
        let mut incoming_ids = std::collections::HashSet::with_capacity(incoming.len());

        {
            let idx = self.index.read().expect("index lock poisoned");
            for mut item in incoming {
                incoming_ids.insert(item.id.clone());
                if let Some(existing) = idx.get_game(&item.id) {
                    item.playtime_seconds = item.playtime_seconds.max(existing.playtime_seconds);
                    item.last_played_at = match (item.last_played_at, existing.last_played_at) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a, b) => a.or(b),
                    };
                    item.is_favorite = existing.is_favorite;
                    item.is_hidden = existing.is_hidden;
                    item.auto_hide_checked = existing.auto_hide_checked;
                    let cover_url_changed = matches!(
                        (&existing.cover_url, &item.cover_url),
                        (Some(old), Some(new)) if old != new
                    );
                    let hero_url_changed = matches!(
                        (&existing.hero_url, &item.hero_url),
                        (Some(old), Some(new)) if old != new
                    );
                    if cover_url_changed {
                        if let Some(path) = &existing.cover_local_path {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    if hero_url_changed {
                        if let Some(path) = &existing.hero_local_path {
                            let _ = std::fs::remove_file(path);
                        }
                    }
                    if item.cover_local_path.is_none() && !cover_url_changed {
                        item.cover_local_path = existing
                            .cover_local_path
                            .clone()
                            .filter(|path| path.exists());
                    }
                    if item.hero_local_path.is_none() && !hero_url_changed {
                        item.hero_local_path = existing
                            .hero_local_path
                            .clone()
                            .filter(|path| path.exists());
                    }
                    if item.cover_url.is_none() {
                        item.cover_url = existing.cover_url.clone();
                    }
                    if item.hero_url.is_none() {
                        item.hero_url = existing.hero_url.clone();
                    }
                    if item.wine_game_id.is_none() {
                        item.wine_game_id = existing.wine_game_id.clone();
                    }
                }
                if item.cover_local_path.is_none() {
                    item.cover_local_path = self.artwork.existing_path(&item.id, ArtworkKind::Cover);
                }
                if item.hero_local_path.is_none() {
                    item.hero_local_path = self.artwork.existing_path(&item.id, ArtworkKind::Hero);
                }
                item.ensure_sort_title();
                merged_batch.push(item);
            }
        }

        self.db.upsert_games_batch(&merged_batch)?;

        let mut to_mark_uninstalled = Vec::new();
        {
            let mut idx = self.index.write().expect("index lock poisoned");
            if remove_missing_not_installed {
                let missing_ids: Vec<GameId> = idx
                    .all_games()
                    .filter(|g| g.storefront == storefront && !incoming_ids.contains(&g.id))
                    .map(|g| g.id.clone())
                    .collect();
                for id in missing_ids {
                    if let Some(mut g) = idx.get_game(&id).cloned()
                        && g.install_state.is_installed()
                    {
                        g.install_state = InstallState::NotInstalled;
                        to_mark_uninstalled.push(g);
                    }
                }
            }
            for g in merged_batch {
                idx.upsert_game(g);
            }
            for g in &to_mark_uninstalled {
                idx.upsert_game(g.clone());
            }
        }

        if !to_mark_uninstalled.is_empty() {
            self.db.upsert_games_batch(&to_mark_uninstalled)?;
        }

        Ok(())
    }

    pub fn toggle_favorite(&self, id: &GameId) -> Result<Option<bool>> {
        let updated = {
            let idx = self.index.read().expect("index lock poisoned");
            let Some(mut g) = idx.get_game(id).cloned() else {
                return Ok(None);
            };
            g.is_favorite = !g.is_favorite;
            g
        };
        let state = updated.is_favorite;
        self.upsert_game(updated)?;
        Ok(Some(state))
    }

    pub fn apply_missing_artwork_autohide(&self) -> Result<usize> {
        let mut updated = Vec::new();
        let mut hidden_count = 0usize;
        {
            let idx = self.index.read().expect("index lock poisoned");
            for game in idx.all_games() {
                if game.auto_hide_checked {
                    continue;
                }
                let mut game = game.clone();
                game.auto_hide_checked = true;
                let has_cover = game
                    .cover_local_path
                    .as_ref()
                    .is_some_and(|path| path.exists());
                if !game.is_hidden && !has_cover {
                    game.is_hidden = true;
                    hidden_count += 1;
                }
                updated.push(game);
            }
        }
        if !updated.is_empty() {
            self.db.upsert_games_batch(&updated)?;
            let mut idx = self.index.write().expect("index lock poisoned");
            for game in updated {
                idx.upsert_game(game);
            }
        }
        Ok(hidden_count)
    }

    pub fn toggle_hidden(&self, id: &GameId) -> Result<Option<bool>> {
        let updated = {
            let idx = self.index.read().expect("index lock poisoned");
            let Some(mut g) = idx.get_game(id).cloned() else {
                return Ok(None);
            };
            g.is_hidden = !g.is_hidden;
            g
        };
        let state = updated.is_hidden;
        self.upsert_game(updated)?;
        Ok(Some(state))
    }

    pub fn clear_artwork_cache(&self) -> Result<usize> {
        let removed = self.artwork.clear()?;
        let mut updated = Vec::new();
        {
            let mut idx = self.index.write().expect("index lock poisoned");
            let ids: Vec<GameId> = idx.all_games().map(|g| g.id.clone()).collect();
            for id in ids {
                if let Some(mut game) = idx.get_game(&id).cloned() {
                    game.cover_local_path = None;
                    game.hero_local_path = None;
                    idx.upsert_game(game.clone());
                    updated.push(game);
                }
            }
        }
        if !updated.is_empty() {
            self.db.upsert_games_batch(&updated)?;
        }
        Ok(removed)
    }

    pub fn set_artwork_path(
        &self,
        id: &GameId,
        kind: ArtworkKind,
        path: PathBuf,
    ) -> Result<()> {
        let updated = {
            let idx = self.index.read().expect("index lock poisoned");
            let Some(mut g) = idx.get_game(id).cloned() else {
                return Ok(());
            };
            match kind {
                ArtworkKind::Cover => g.cover_local_path = Some(path),
                ArtworkKind::Hero => g.hero_local_path = Some(path),
            }
            g
        };
        self.upsert_game(updated)
    }

    pub fn record_play_session(&self, id: &GameId, added_seconds: u64, played_at: Option<i64>) -> Result<()> {
        let updated = {
            let idx = self.index.read().expect("index lock poisoned");
            let Some(mut g) = idx.get_game(id).cloned() else {
                return Ok(());
            };
            g.playtime_seconds = g.playtime_seconds.saturating_add(added_seconds);
            g.last_played_at = Some(played_at.unwrap_or_else(now_unix_seconds));
            g
        };
        self.upsert_game(updated)
    }

    pub fn get_game_config(&self, id: &GameId) -> GameLaunchConfig {
        self.index
            .read()
            .map(|idx| idx.get_config(id))
            .unwrap_or_default()
    }

    pub fn set_game_config(&self, id: GameId, cfg: GameLaunchConfig) -> Result<()> {
        self.db.upsert_game_config(&id, &cfg)?;
        let mut idx = self.index.write().expect("index lock poisoned");
        idx.set_config(id, cfg);
        Ok(())
    }

    pub fn upsert_download_task(&self, task: DownloadTask) -> Result<()> {
        self.db.upsert_download_task(&task)?;
        let mut idx = self.index.write().expect("index lock poisoned");
        idx.upsert_download(task);
        Ok(())
    }

    pub fn remove_download_task(&self, task_id: &str) -> Result<bool> {
        let removed = self.db.remove_download_task(task_id)?;
        let mut idx = self.index.write().expect("index lock poisoned");
        idx.remove_download(task_id);
        Ok(removed)
    }

    pub fn list_download_tasks(&self) -> Vec<DownloadTask> {
        self.index
            .read()
            .map(|idx| idx.downloads())
            .unwrap_or_default()
    }

    pub fn active_download_count(&self) -> usize {
        self.index
            .read()
            .map(|idx| idx.active_download_count())
            .unwrap_or(0)
    }

    pub fn has_active_non_steam_download(&self) -> bool {
        self.list_download_tasks()
            .into_iter()
            .any(|t| t.status.is_active_or_queued() && !t.is_read_only)
    }

    pub fn get_account(&self, storefront: Storefront) -> AccountInfo {
        self.index
            .read()
            .map(|idx| idx.get_account(storefront))
            .unwrap_or_else(|_| AccountInfo::signed_out(storefront))
    }

    pub fn set_account(&self, info: AccountInfo) -> Result<()> {
        self.db.upsert_account(&info)?;
        let mut idx = self.index.write().expect("index lock poisoned");
        idx.set_account(info);
        Ok(())
    }
}
