use crate::models::GameId;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone)]
pub struct ActiveGameSession {
    pub game_id: GameId,
    pub title: String,
    pub pid: Option<u32>,
    pub started_at: Instant,
    pub started_unix: i64,
}

#[derive(Clone, Default)]
pub struct PlaytimeTracker {
    active: Arc<RwLock<HashMap<GameId, ActiveGameSession>>>,
}

impl PlaytimeTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn start_session(&self, game_id: GameId, title: impl Into<String>, pid: Option<u32>) {
        let session = ActiveGameSession {
            game_id: game_id.clone(),
            title: title.into(),
            pid,
            started_at: Instant::now(),
            started_unix: now_unix_seconds(),
        };
        if let Ok(mut guard) = self.active.write() {
            guard.insert(game_id, session);
        }
    }

    pub fn finish_session(&self, game_id: &GameId) -> Option<(u64, i64)> {
        let session = self.active.write().ok()?.remove(game_id)?;
        let elapsed = session.started_at.elapsed().as_secs();
        Some((elapsed, now_unix_seconds()))
    }

    pub fn is_any_running(&self) -> bool {
        self.active
            .read()
            .map(|g| !g.is_empty())
            .unwrap_or(false)
    }

    pub fn is_game_running(&self, game_id: &GameId) -> bool {
        self.active
            .read()
            .map(|g| g.contains_key(game_id))
            .unwrap_or(false)
    }

    pub fn active_sessions(&self) -> Vec<ActiveGameSession> {
        self.active
            .read()
            .map(|g| g.values().cloned().collect())
            .unwrap_or_default()
    }
}

pub fn now_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}
