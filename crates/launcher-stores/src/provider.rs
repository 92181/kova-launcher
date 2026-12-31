use anyhow::Result;
use async_trait::async_trait;
use launcher_core::{GameId, GameLaunchConfig, GameRecord, Storefront};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct PreparedLaunch {
    pub game_id: GameId,
    pub storefront: Storefront,
    pub title: String,
    pub executable: PathBuf,
    pub args: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub env_vars: BTreeMap<String, String>,
    pub is_uri_launch: bool,
    pub uri: Option<String>,
    pub is_windows_binary: bool,
}

#[async_trait]
pub trait StorefrontProvider: Send + Sync {
    fn storefront(&self) -> Storefront;

    async fn sync_library(&self) -> Result<Vec<GameRecord>>;

    async fn install(&self, game: &GameRecord, install_dir: PathBuf) -> Result<()>;

    async fn pause_download(&self, game_id: &GameId) -> Result<()>;

    async fn cancel_download(&self, game_id: &GameId) -> Result<()>;

    async fn uninstall(&self, game: &GameRecord) -> Result<()>;

    async fn prepare_launch(
        &self,
        game: &GameRecord,
        launch_config: &GameLaunchConfig,
    ) -> Result<PreparedLaunch>;
}
