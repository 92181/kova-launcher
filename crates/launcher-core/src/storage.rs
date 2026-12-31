use crate::models::{AccountInfo, DownloadTask, GameId, GameLaunchConfig, GameRecord, Storefront};
use anyhow::{Context, Result};
use redb::{Database, ReadableTable, TableDefinition};
use std::path::Path;
use tracing::{debug, info, warn};

pub const CURRENT_SCHEMA_VERSION: u32 = 1;

const GAMES_TABLE: TableDefinition<(&str, &str), &str> = TableDefinition::new("games");
const GAME_CONFIGS_TABLE: TableDefinition<(&str, &str), &str> =
    TableDefinition::new("game_configs");
const DOWNLOAD_QUEUE_TABLE: TableDefinition<&str, &str> = TableDefinition::new("download_queue");
const ACCOUNTS_TABLE: TableDefinition<&str, &str> = TableDefinition::new("accounts");
const META_TABLE: TableDefinition<&str, u32> = TableDefinition::new("meta");

const SCHEMA_VERSION_KEY: &str = "schema_version";

pub struct DatabaseStore {
    db: Database,
}

impl DatabaseStore {
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("failed to create database dir {}", parent.display()))?;
        }
        let db = Database::create(path)
            .with_context(|| format!("failed to open redb database at {}", path.display()))?;
        let store = Self { db };
        store.init_and_migrate()?;
        Ok(store)
    }

    fn init_and_migrate(&self) -> Result<()> {
        let write_txn = self.db.begin_write()?;
        {
            let _ = write_txn.open_table(GAMES_TABLE)?;
            let _ = write_txn.open_table(GAME_CONFIGS_TABLE)?;
            let _ = write_txn.open_table(DOWNLOAD_QUEUE_TABLE)?;
            let _ = write_txn.open_table(ACCOUNTS_TABLE)?;
            let mut meta = write_txn.open_table(META_TABLE)?;

            let current = meta.get(SCHEMA_VERSION_KEY)?.map(|g| g.value());
            match current {
                None => {
                    meta.insert(SCHEMA_VERSION_KEY, CURRENT_SCHEMA_VERSION)?;
                    info!("Initialized redb schema version {}", CURRENT_SCHEMA_VERSION);
                }
                Some(v) if v < CURRENT_SCHEMA_VERSION => {
                    info!(
                        "Migrating redb schema from version {} to {}",
                        v, CURRENT_SCHEMA_VERSION
                    );
                    meta.insert(SCHEMA_VERSION_KEY, CURRENT_SCHEMA_VERSION)?;
                }
                Some(v) if v > CURRENT_SCHEMA_VERSION => {
                    warn!(
                        "Database schema version {} is newer than supported version {}",
                        v, CURRENT_SCHEMA_VERSION
                    );
                }
                Some(v) => {
                    debug!("Verified redb schema version {}", v);
                }
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn schema_version(&self) -> Result<Option<u32>> {
        let read_txn = self.db.begin_read()?;
        let meta = read_txn.open_table(META_TABLE)?;
        Ok(meta.get(SCHEMA_VERSION_KEY)?.map(|g| g.value()))
    }

    pub fn upsert_game(&self, game: &GameRecord) -> Result<()> {
        let payload = serde_json::to_string(game)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(GAMES_TABLE)?;
            table.insert(game.id.as_db_key(), payload.as_str())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn upsert_games_batch(&self, games: &[GameRecord]) -> Result<()> {
        if games.is_empty() {
            return Ok(());
        }
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(GAMES_TABLE)?;
            for game in games {
                let payload = serde_json::to_string(game)?;
                table.insert(game.id.as_db_key(), payload.as_str())?;
            }
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn get_game(&self, id: &GameId) -> Result<Option<GameRecord>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(GAMES_TABLE)?;
        let Some(guard) = table.get(id.as_db_key())? else {
            return Ok(None);
        };
        let mut record: GameRecord = serde_json::from_str(guard.value())?;
        record.ensure_sort_title();
        Ok(Some(record))
    }

    pub fn remove_game(&self, id: &GameId) -> Result<bool> {
        let write_txn = self.db.begin_write()?;
        let removed = {
            let mut table = write_txn.open_table(GAMES_TABLE)?;
            table.remove(id.as_db_key())?.is_some()
        };
        write_txn.commit()?;
        Ok(removed)
    }

    pub fn list_games(&self) -> Result<Vec<GameRecord>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(GAMES_TABLE)?;
        let mut games = Vec::new();
        for entry in table.iter()? {
            let (_key, val) = entry?;
            match serde_json::from_str::<GameRecord>(val.value()) {
                Ok(mut record) => {
                    record.ensure_sort_title();
                    games.push(record);
                }
                Err(err) => {
                    warn!("Skipping corrupt GameRecord in redb: {err}");
                }
            }
        }
        Ok(games)
    }

    pub fn upsert_game_config(&self, id: &GameId, cfg: &GameLaunchConfig) -> Result<()> {
        let payload = serde_json::to_string(cfg)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(GAME_CONFIGS_TABLE)?;
            table.insert(id.as_db_key(), payload.as_str())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn get_game_config(&self, id: &GameId) -> Result<Option<GameLaunchConfig>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(GAME_CONFIGS_TABLE)?;
        let Some(guard) = table.get(id.as_db_key())? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_str(guard.value())?))
    }

    pub fn list_game_configs(&self) -> Result<Vec<(GameId, GameLaunchConfig)>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(GAME_CONFIGS_TABLE)?;
        let mut configs = Vec::new();
        for entry in table.iter()? {
            let (key, val) = entry?;
            let (store_str, app_id) = key.value();
            let Ok(storefront) = store_str.parse::<Storefront>() else {
                continue;
            };
            if let Ok(cfg) = serde_json::from_str::<GameLaunchConfig>(val.value()) {
                configs.push((GameId::new(storefront, app_id), cfg));
            }
        }
        Ok(configs)
    }

    pub fn upsert_download_task(&self, task: &DownloadTask) -> Result<()> {
        let payload = serde_json::to_string(task)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(DOWNLOAD_QUEUE_TABLE)?;
            table.insert(task.task_id.as_str(), payload.as_str())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn remove_download_task(&self, task_id: &str) -> Result<bool> {
        let write_txn = self.db.begin_write()?;
        let removed = {
            let mut table = write_txn.open_table(DOWNLOAD_QUEUE_TABLE)?;
            table.remove(task_id)?.is_some()
        };
        write_txn.commit()?;
        Ok(removed)
    }

    pub fn list_download_tasks(&self) -> Result<Vec<DownloadTask>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(DOWNLOAD_QUEUE_TABLE)?;
        let mut tasks = Vec::new();
        for entry in table.iter()? {
            let (_k, v) = entry?;
            if let Ok(task) = serde_json::from_str::<DownloadTask>(v.value()) {
                tasks.push(task);
            }
        }
        Ok(tasks)
    }

    pub fn upsert_account(&self, info: &AccountInfo) -> Result<()> {
        let payload = serde_json::to_string(info)?;
        let write_txn = self.db.begin_write()?;
        {
            let mut table = write_txn.open_table(ACCOUNTS_TABLE)?;
            table.insert(info.storefront.as_str(), payload.as_str())?;
        }
        write_txn.commit()?;
        Ok(())
    }

    pub fn get_account(&self, storefront: Storefront) -> Result<Option<AccountInfo>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(ACCOUNTS_TABLE)?;
        let Some(guard) = table.get(storefront.as_str())? else {
            return Ok(None);
        };
        Ok(Some(serde_json::from_str(guard.value())?))
    }

    pub fn list_accounts(&self) -> Result<Vec<AccountInfo>> {
        let read_txn = self.db.begin_read()?;
        let table = read_txn.open_table(ACCOUNTS_TABLE)?;
        let mut accounts = Vec::new();
        for entry in table.iter()? {
            let (_k, v) = entry?;
            if let Ok(info) = serde_json::from_str::<AccountInfo>(v.value()) {
                accounts.push(info);
            }
        }
        Ok(accounts)
    }
}
