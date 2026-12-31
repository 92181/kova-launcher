use crate::epic::{EpicAdapter, parse_legendary_progress_line};
use crate::gog::{GogAdapter, parse_gogdl_progress_line};
use crate::steam::SteamAdapter;
use anyhow::{Result, bail};
use launcher_core::{
    DownloadStatus, DownloadTask, GameId, GameRecord, InstallState, LibraryStore, Storefront,
    playtime::now_unix_seconds,
};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::sync::Mutex;
use tracing::{info, warn};

#[derive(Debug, Clone)]
pub struct DiskSpaceInfo {
    pub path: PathBuf,
    pub available_bytes: u64,
    pub total_bytes: u64,
}

#[derive(Clone)]
pub struct DownloadManager {
    store: LibraryStore,
    active_pids: Arc<Mutex<HashMap<String, u32>>>,
}

impl DownloadManager {
    pub fn new(store: LibraryStore) -> Self {
        Self {
            store,
            active_pids: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn enqueue(&self, game: &GameRecord, install_dir: Option<PathBuf>) -> Result<DownloadTask> {
        let cfg = self.store.config();
        let target_dir = install_dir.unwrap_or_else(|| match game.storefront {
            Storefront::Gog => cfg.gog.default_install_dir.join(sanitize_dir(&game.title)),
            Storefront::Epic => cfg.epic.default_install_dir.clone(),
            Storefront::Steam => PathBuf::new(),
        });

        let task = DownloadTask {
            task_id: game.id.to_string(),
            game_id: game.id.clone(),
            title: game.title.clone(),
            storefront: game.storefront,
            status: DownloadStatus::Queued,
            downloaded_bytes: 0,
            total_bytes: 0,
            speed_bps: 0,
            eta_seconds: None,
            is_read_only: game.storefront == Storefront::Steam,
            install_dir: Some(target_dir),
            updated_at: now_unix_seconds(),
        };
        self.store.upsert_download_task(task.clone())?;

        if game.storefront != Storefront::Steam {
            let mut updated_game = game.clone();
            updated_game.install_state = InstallState::Queued;
            self.store.upsert_game(updated_game)?;
        }

        self.schedule_next();
        Ok(task)
    }

    pub fn schedule_next(&self) {
        let manager = self.clone();
        tokio::spawn(async move {
            manager.dispatch_queued_tasks().await;
        });
    }

    async fn dispatch_queued_tasks(&self) {
        let cfg = self.store.config();
        let max_concurrent = cfg.downloads.max_concurrent_downloads.max(1);
        let tasks = self.store.list_download_tasks();

        let active_count = tasks
            .iter()
            .filter(|t| !t.is_read_only && t.status == DownloadStatus::Active)
            .count();

        if active_count >= max_concurrent {
            return;
        }

        let slots = max_concurrent - active_count;
        for task in tasks
            .into_iter()
            .filter(|t| !t.is_read_only && t.status == DownloadStatus::Queued)
            .take(slots)
        {
            self.spawn_task_worker(task).await;
        }
    }

    async fn spawn_task_worker(&self, mut task: DownloadTask) {
        let Some(game) = self.store.get_game(&task.game_id) else {
            return;
        };

        task.status = DownloadStatus::Active;
        task.updated_at = now_unix_seconds();
        let _ = self.store.upsert_download_task(task.clone());

        let manager = self.clone();
        tokio::spawn(async move {
            let res = manager.run_download(&game, &mut task).await;
            manager.active_pids.lock().await.remove(&task.task_id);

            match res {
                Ok(final_status) => {
                    task.status = final_status.clone();
                    task.speed_bps = 0;
                    task.eta_seconds = None;
                    task.updated_at = now_unix_seconds();
                    let _ = manager.store.upsert_download_task(task.clone());

                    if final_status == DownloadStatus::Completed
                        && let Some(mut g) = manager.store.get_game(&task.game_id)
                    {
                        let install_root = task.install_dir.clone().unwrap_or_default();
                        let located = if task.storefront == Storefront::Gog {
                            crate::gog::resolve_installed_gog_game(&install_root).and_then(|rec| {
                                match rec.install_state {
                                    InstallState::Installed {
                                        install_path,
                                        executable,
                                        size_bytes,
                                    } => Some((install_path, executable, size_bytes)),
                                    _ => None,
                                }
                            })
                        } else {
                            None
                        };
                        if let Some((install_path, executable, size_bytes)) = located {
                            g.install_state = InstallState::Installed {
                                install_path,
                                executable,
                                size_bytes,
                            };
                        } else {
                            g.install_state = InstallState::Installed {
                                install_path: install_root,
                                executable: None,
                                size_bytes: task.total_bytes.max(task.downloaded_bytes),
                            };
                        }
                        let _ = manager.store.upsert_game(g);
                    }
                }
                Err(err) => {
                    warn!("Download task {} failed: {err}", task.task_id);
                    task.status = DownloadStatus::Failed(err.to_string());
                    task.speed_bps = 0;
                    task.updated_at = now_unix_seconds();
                    let _ = manager.store.upsert_download_task(task.clone());
                }
            }

            manager.schedule_next();
        });
    }

    async fn run_download(
        &self,
        game: &GameRecord,
        task: &mut DownloadTask,
    ) -> Result<DownloadStatus> {
        let install_dir = task
            .install_dir
            .clone()
            .unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&install_dir)?;

        let mut cmd = match game.storefront {
            Storefront::Gog => {
                let adapter = GogAdapter::new(self.store.clone());
                adapter.build_download_command(game, &install_dir)?
            }
            Storefront::Epic => {
                let adapter = EpicAdapter::new(self.store.clone());
                adapter.build_install_command(game, &install_dir)?
            }
            Storefront::Steam => bail!("Steam downloads are managed by the Steam client"),
        };

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        launcher_core::process::hide_console_tokio(&mut cmd);
        let mut child = cmd.spawn()?;
        if let Some(pid) = child.id() {
            self.active_pids
                .lock()
                .await
                .insert(task.task_id.clone(), pid);
        }

        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let (line_tx, mut line_rx) = tokio::sync::mpsc::unbounded_channel::<String>();

        if let Some(out) = stdout {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(out).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let _ = tx.send(line);
                }
            });
        }
        if let Some(err) = stderr {
            let tx = line_tx.clone();
            tokio::spawn(async move {
                let mut reader = BufReader::new(err).lines();
                while let Ok(Some(line)) = reader.next_line().await {
                    let _ = tx.send(line);
                }
            });
        }
        drop(line_tx);

        while let Some(line) = line_rx.recv().await {
            let update = match game.storefront {
                Storefront::Gog => parse_gogdl_progress_line(&line),
                Storefront::Epic => parse_legendary_progress_line(&line),
                Storefront::Steam => None,
            };
            if let Some(upd) = update {
                if upd.total_bytes > 0 {
                    task.total_bytes = upd.total_bytes;
                }
                if upd.downloaded_bytes > 0 {
                    task.downloaded_bytes = upd.downloaded_bytes;
                } else if let Some(pct) = upd.percent
                    && task.total_bytes > 0
                {
                    task.downloaded_bytes = ((pct as f64 / 100.0) * task.total_bytes as f64) as u64;
                }
                task.speed_bps = upd.speed_bps;
                task.eta_seconds = upd.eta_seconds;
                task.updated_at = now_unix_seconds();

                let _ = self.store.upsert_download_task(task.clone());
                if let Some(mut g) = self.store.get_game(&game.id) {
                    g.install_state = InstallState::Downloading {
                        downloaded_bytes: task.downloaded_bytes,
                        total_bytes: task.total_bytes,
                        speed_bps: task.speed_bps,
                    };
                    let _ = self.store.upsert_game(g);
                }
            }
        }

        let status = child.wait().await?;

        // Check whether task was externally paused or cancelled
        if let Some(latest) = self
            .store
            .list_download_tasks()
            .into_iter()
            .find(|t| t.task_id == task.task_id)
            && latest.status == DownloadStatus::Paused
        {
            return Ok(DownloadStatus::Paused);
        }

        if status.success() {
            info!("Download completed: {}", task.title);
            Ok(DownloadStatus::Completed)
        } else {
            bail!("downloader exited with status {status}")
        }
    }

    pub async fn pause(&self, task_id: &str) -> Result<()> {
        if let Some(mut task) = self
            .store
            .list_download_tasks()
            .into_iter()
            .find(|t| t.task_id == task_id)
        {
            if task.is_read_only {
                bail!("Steam downloads must be paused in Steam");
            }
            task.status = DownloadStatus::Paused;
            task.speed_bps = 0;
            task.updated_at = now_unix_seconds();
            self.store.upsert_download_task(task)?;
        }

        if let Some(pid) = self.active_pids.lock().await.remove(task_id) {
            terminate_pid(pid);
        }
        self.dispatch_queued_tasks().await;
        Ok(())
    }

    pub async fn resume(&self, task_id: &str) -> Result<()> {
        if let Some(mut task) = self
            .store
            .list_download_tasks()
            .into_iter()
            .find(|t| t.task_id == task_id)
        {
            if task.is_read_only {
                bail!("Steam downloads must be resumed in Steam");
            }
            task.status = DownloadStatus::Queued;
            task.updated_at = now_unix_seconds();
            self.store.upsert_download_task(task)?;
        }
        self.dispatch_queued_tasks().await;
        Ok(())
    }

    pub async fn cancel(&self, task_id: &str) -> Result<()> {
        if let Some(pid) = self.active_pids.lock().await.remove(task_id) {
            terminate_pid(pid);
        }
        if let Some(task) = self
            .store
            .list_download_tasks()
            .into_iter()
            .find(|t| t.task_id == task_id)
            && let Some(mut g) = self.store.get_game(&task.game_id)
            && !g.install_state.is_installed()
        {
            g.install_state = InstallState::NotInstalled;
            let _ = self.store.upsert_game(g);
        }
        self.store.remove_download_task(task_id)?;
        self.dispatch_queued_tasks().await;
        Ok(())
    }

    pub fn sync_steam_downloads(&self) {
        let steam = SteamAdapter::new(self.store.clone());
        let active_steam = steam.poll_active_downloads();
        let active_ids: std::collections::HashSet<String> =
            active_steam.iter().map(|t| t.task_id.clone()).collect();

        for existing in self.store.list_download_tasks() {
            if existing.storefront == Storefront::Steam
                && existing.is_read_only
                && existing.status.is_active_or_queued()
                && !active_ids.contains(&existing.task_id)
            {
                let mut done = existing;
                done.status = DownloadStatus::Completed;
                done.downloaded_bytes = done.total_bytes;
                done.updated_at = now_unix_seconds();
                let _ = self.store.upsert_download_task(done);
            }
        }

        for task in active_steam {
            let _ = self.store.upsert_download_task(task);
        }
    }

    pub fn game_id_from_task(task_id: &str) -> Option<GameId> {
        let (store, app) = task_id.split_once(':')?;
        let storefront = store.parse().ok()?;
        Some(GameId::new(storefront, app))
    }
}

fn sanitize_dir(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == ' ' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim()
        .to_string()
}

fn terminate_pid(pid: u32) {
    #[cfg(target_os = "windows")]
    {
        let mut cmd = std::process::Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string(), "/T", "/F"]);
        launcher_core::process::hide_console_std(&mut cmd);
        let _ = cmd.output();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .output();
    }
}

pub fn query_disk_space(paths: &[PathBuf]) -> Vec<DiskSpaceInfo> {
    let mut seen_roots = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in paths {
        let probe = existing_ancestor(p);
        let key = probe.to_string_lossy().to_string();
        if !seen_roots.insert(key) {
            continue;
        }
        if let Some((avail, total)) = disk_space_for_path(&probe) {
            out.push(DiskSpaceInfo {
                path: p.clone(),
                available_bytes: avail,
                total_bytes: total,
            });
        }
    }
    out
}

fn existing_ancestor(path: &Path) -> PathBuf {
    let mut cur = path.to_path_buf();
    while !cur.exists() {
        if !cur.pop() {
            return PathBuf::from(".");
        }
    }
    cur
}

#[cfg(target_os = "windows")]
fn disk_space_for_path(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::PCWSTR;

    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0);

    let mut free_avail = 0u64;
    let mut total_bytes = 0u64;
    let mut total_free = 0u64;
    unsafe {
        GetDiskFreeSpaceExW(
            PCWSTR(wide.as_ptr()),
            Some(&mut free_avail),
            Some(&mut total_bytes),
            Some(&mut total_free),
        )
        .ok()?;
    }
    Some((free_avail, total_bytes))
}

#[cfg(not(target_os = "windows"))]
fn disk_space_for_path(path: &Path) -> Option<(u64, u64)> {
    let out = std::process::Command::new("df")
        .arg("-kP")
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let data_line = text.lines().nth(1)?;
    let cols: Vec<&str> = data_line.split_whitespace().collect();
    if cols.len() < 4 {
        return None;
    }
    let total_kb = cols[1].parse::<u64>().ok()?;
    let avail_kb = cols[3].parse::<u64>().ok()?;
    Some((avail_kb * 1024, total_kb * 1024))
}
