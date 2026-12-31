use crate::models::GameId;
use anyhow::Result;
use reqwest::Client;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::{debug, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArtworkKind {
    Cover,
    Hero,
}

impl ArtworkKind {
    fn suffix(&self) -> &'static str {
        match self {
            ArtworkKind::Cover => "cover",
            ArtworkKind::Hero => "hero",
        }
    }
}

#[derive(Clone)]
pub struct ArtworkCache {
    root: PathBuf,
    client: Client,
    in_flight: Arc<Mutex<HashSet<(GameId, ArtworkKind)>>>,
}

impl ArtworkCache {
    pub fn new(root: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&root)?;
        let client = Client::builder()
            .user_agent("deck-launcher/0.1")
            .timeout(std::time::Duration::from_secs(20))
            .build()?;
        Ok(Self {
            root,
            client,
            in_flight: Arc::new(Mutex::new(HashSet::new())),
        })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn clear(&self) -> Result<usize> {
        let mut removed = 0usize;
        if !self.root.exists() {
            return Ok(0);
        }
        for entry in std::fs::read_dir(&self.root)? {
            let entry = entry?;
            if entry.file_type()?.is_file() {
                std::fs::remove_file(entry.path())?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    pub fn existing_path(&self, game_id: &GameId, kind: ArtworkKind) -> Option<PathBuf> {
        for ext in ["jpg", "jpeg", "png", "webp"] {
            let p = self.cache_path(game_id, kind, ext);
            if p.exists() {
                return Some(p);
            }
        }
        None
    }

    pub fn cache_path(&self, game_id: &GameId, kind: ArtworkKind, ext: &str) -> PathBuf {
        let safe_id: String = game_id
            .app_id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        self.root.join(format!(
            "{}_{}_{}.{}",
            game_id.storefront.as_str(),
            safe_id,
            kind.suffix(),
            ext
        ))
    }

    /// Fetches artwork from `url` (or `fallback_urls` in order) if not already cached.
    pub async fn fetch_or_get(
        &self,
        game_id: &GameId,
        kind: ArtworkKind,
        urls: &[&str],
    ) -> Option<PathBuf> {
        if let Some(existing) = self.existing_path(game_id, kind) {
            return Some(existing);
        }

        let key = (game_id.clone(), kind);
        {
            let mut guard = self.in_flight.lock().await;
            if !guard.insert(key.clone()) {
                return None;
            }
        }

        let result = self.download_first_valid(game_id, kind, urls).await;

        {
            let mut guard = self.in_flight.lock().await;
            guard.remove(&key);
        }

        result
    }

    async fn download_first_valid(
        &self,
        game_id: &GameId,
        kind: ArtworkKind,
        urls: &[&str],
    ) -> Option<PathBuf> {
        for &raw_url in urls {
            if raw_url.trim().is_empty() {
                continue;
            }
            match self.client.get(raw_url).send().await {
                Ok(resp) if resp.status().is_success() => {
                    let content_type = resp
                        .headers()
                        .get(reqwest::header::CONTENT_TYPE)
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_ascii_lowercase();

                    let bytes = match resp.bytes().await {
                        Ok(b) if !b.is_empty() => b,
                        _ => continue,
                    };

                    let ext = infer_extension(&content_type, raw_url, &bytes);
                    if image::load_from_memory(&bytes).is_err() {
                        debug!("Rejected invalid image bytes from {}", raw_url);
                        continue;
                    }

                    let target = self.cache_path(game_id, kind, ext);
                    let tmp = target.with_extension(format!("{ext}.tmp"));
                    if let Err(err) = tokio::fs::write(&tmp, &bytes).await {
                        warn!("Failed writing artwork temp file {}: {err}", tmp.display());
                        continue;
                    }
                    if let Err(err) = tokio::fs::rename(&tmp, &target).await {
                        let _ = tokio::fs::remove_file(&tmp).await;
                        warn!("Failed renaming artwork file {}: {err}", target.display());
                        continue;
                    }
                    return Some(target);
                }
                Ok(resp) => {
                    debug!("Artwork fetch {} returned status {}", raw_url, resp.status());
                }
                Err(err) => {
                    debug!("Artwork fetch {} failed: {err}", raw_url);
                }
            }
        }
        None
    }
}

fn infer_extension(content_type: &str, url: &str, bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") || content_type.contains("png") {
        "png"
    } else if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP")
        || content_type.contains("webp")
    {
        "webp"
    } else if url.to_ascii_lowercase().ends_with(".png") {
        "png"
    } else if url.to_ascii_lowercase().ends_with(".webp") {
        "webp"
    } else {
        "jpg"
    }
}
