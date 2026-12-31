use anyhow::{Context, Result};
use launcher_core::{GameLaunchConfig, GameRecord, LibraryStore, Storefront};
use launcher_stores::{GogAdapter, PreparedLaunch, SteamAdapter};
#[cfg(target_os = "linux")]
use {anyhow::bail, launcher_stores::{CliToolKind, detect_tool}};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use tokio::process::Command;
use tracing::{info, warn};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunnerKind {
    Native,
    Proton,
    Wine,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerInfo {
    pub id: String,
    pub name: String,
    pub kind: RunnerKind,
    pub path: PathBuf,
    pub source: String,
}

pub fn discover_runners(
    paths: &launcher_core::LauncherPaths,
    steam_root: Option<&Path>,
) -> Vec<RunnerInfo> {
    #[allow(unused_mut)]
    let mut runners = vec![RunnerInfo {
        id: "native".to_string(),
        name: "System Native".to_string(),
        kind: RunnerKind::Native,
        path: PathBuf::new(),
        source: "Built-in".to_string(),
    }];

    #[cfg(target_os = "linux")]
    {
        // 1. Launcher's own runners/ directory
        scan_proton_dir(&paths.runners_dir, "Kova Launcher", &mut runners);

        // 2. Steam compatibilitytools.d & Steam common Proton*
        if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
            scan_proton_dir(
                &home.join(".local/share/Steam/compatibilitytools.d"),
                "Steam compatibilitytools.d",
                &mut runners,
            );
            scan_proton_dir(
                &home.join(".steam/root/compatibilitytools.d"),
                "Steam compatibilitytools.d",
                &mut runners,
            );
        }

        if let Some(root) = steam_root {
            let common = root.join("steamapps/common");
            if let Ok(entries) = std::fs::read_dir(&common) {
                for entry in entries.flatten() {
                    let dir = entry.path();
                    if dir.is_dir()
                        && let Some(name) = dir.file_name().and_then(|n| n.to_str())
                        && name.starts_with("Proton")
                        && dir.join("proton").exists()
                    {
                        let id = slugify(name);
                        if !runners.iter().any(|r| r.id == id) {
                            runners.push(RunnerInfo {
                                id,
                                name: name.to_string(),
                                kind: RunnerKind::Proton,
                                path: dir,
                                source: "Steam".to_string(),
                            });
                        }
                    }
                }
            }
        }

        // 3. System Wine
        if let Some(wine_path) = launcher_stores::cli_tools::find_in_path("wine") {
            runners.push(RunnerInfo {
                id: "system-wine".to_string(),
                name: "System Wine".to_string(),
                kind: RunnerKind::Wine,
                path: wine_path,
                source: "System".to_string(),
            });
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (paths, steam_root);
    }

    runners
}

#[cfg(target_os = "linux")]
fn runner_arch_matches(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    match std::env::consts::ARCH {
        "x86_64" => !lower.contains("aarch64")
            && !lower.contains("arm64")
            && !lower.contains("armhf")
            && !lower.contains("i386"),
        "aarch64" => {
            !lower.contains("x86_64") && !lower.contains("amd64") && !lower.contains("x86")
        }
        _ => true,
    }
}

#[cfg(target_os = "linux")]
fn scan_proton_dir(dir: &Path, source: &str, out: &mut Vec<RunnerInfo>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() && p.join("proton").exists() {
            let name = p
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Proton")
                .to_string();
            if !runner_arch_matches(&name) {
                continue;
            }
            let id = slugify(&name);
            if !out.iter().any(|r| r.id == id) {
                out.push(RunnerInfo {
                    id,
                    name,
                    kind: RunnerKind::Proton,
                    path: p,
                    source: source.to_string(),
                });
            }
        }
    }
}

#[allow(dead_code)]
fn slugify(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>()
        .trim_matches('-')
        .to_string()
}

pub fn split_launch_args(raw: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quotes: Option<char> = None;
    let mut chars = raw.chars().peekable();

    while let Some(c) = chars.next() {
        match in_quotes {
            Some(q) if c == q => {
                in_quotes = None;
            }
            Some(_) => cur.push(c),
            None => match c {
                '"' | '\'' => in_quotes = Some(c),
                c if c.is_whitespace() => {
                    if !cur.is_empty() {
                        args.push(std::mem::take(&mut cur));
                    }
                }
                '\\' => {
                    if let Some(next) = chars.next() {
                        cur.push(next);
                    }
                }
                _ => cur.push(c),
            },
        }
    }
    if !cur.is_empty() {
        args.push(cur);
    }
    args
}

pub async fn launch_prepared_game(
    store: LibraryStore,
    game: GameRecord,
    prepared: PreparedLaunch,
    launch_cfg: GameLaunchConfig,
) -> Result<()> {
    if prepared.is_uri_launch {
        let uri = prepared
            .uri
            .as_deref()
            .context("URI launch missing URI string")?;
        SteamAdapter::open_steam_uri(uri)?;
        store.playtime().start_session(game.id.clone(), &game.title, None);

        // Background tracker for Steam RunningAppID / ACF state
        let bg_store = store.clone();
        let game_id = game.id.clone();
        let app_id = game.store_app_id.clone();
        tokio::spawn(async move {
            let steam = SteamAdapter::new(bg_store.clone());
            // Give Steam up to 25s to start the app
            let mut saw_running = false;
            for _ in 0..25 {
                tokio::time::sleep(std::time::Duration::from_secs(1)).await;
                if steam.is_app_running_via_steam(&app_id) {
                    saw_running = true;
                    break;
                }
            }
            if saw_running {
                while steam.is_app_running_via_steam(&app_id) {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            }
            if let Some((secs, ended_at)) = bg_store.playtime().finish_session(&game_id) {
                let _ = bg_store.record_play_session(&game_id, secs, Some(ended_at));
            }
        });
        return Ok(());
    }

    // Optional pre-launch GOG cloud save sync
    if game.storefront == Storefront::Gog
        && launch_cfg.cloud_save_sync
        && let Some(install_path) = game.install_state.install_path()
    {
        let gog = GogAdapter::new(store.clone());
        let _ = gog.sync_cloud_saves(&game, install_path).await;
    }

    let mut cmd = build_os_launch_command(&store, &game, &prepared, &launch_cfg)?;
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    launcher_core::process::hide_console_tokio(&mut cmd);

    let mut child = cmd
        .spawn()
        .with_context(|| format!("failed to launch {}", prepared.executable.display()))?;
    let pid = child.id();
    info!("Launched '{}' (pid={:?})", game.title, pid);
    store
        .playtime()
        .start_session(game.id.clone(), &game.title, pid);

    let bg_store = store.clone();
    let game_clone = game.clone();
    tokio::spawn(async move {
        match child.wait().await {
            Ok(status) => {
                info!("Game '{}' exited with status {}", game_clone.title, status);
            }
            Err(err) => {
                warn!("Error waiting on game '{}': {err}", game_clone.title);
            }
        }
        if let Some((secs, ended_at)) = bg_store.playtime().finish_session(&game_clone.id) {
            let _ = bg_store.record_play_session(&game_clone.id, secs, Some(ended_at));
        }
        if game_clone.storefront == Storefront::Gog
            && launch_cfg.cloud_save_sync
            && let Some(install_path) = game_clone.install_state.install_path()
        {
            let gog = GogAdapter::new(bg_store);
            let _ = gog.sync_cloud_saves(&game_clone, install_path).await;
        }
    });

    Ok(())
}

fn build_os_launch_command(
    store: &LibraryStore,
    game: &GameRecord,
    prepared: &PreparedLaunch,
    launch_cfg: &GameLaunchConfig,
) -> Result<Command> {
    let extra_args = split_launch_args(&launch_cfg.launch_args);

    #[cfg(target_os = "windows")]
    {
        let _ = store;
        let _ = game;
        let mut cmd = Command::new(&prepared.executable);
        if let Some(dir) = &prepared.working_dir {
            cmd.current_dir(dir);
        }
        cmd.args(&prepared.args);
        cmd.args(&extra_args);
        for (k, v) in &prepared.env_vars {
            cmd.env(k, v);
        }
        for (k, v) in &launch_cfg.env_vars {
            cmd.env(k, v);
        }
        Ok(cmd)
    }

    #[cfg(target_os = "linux")]
    {
        let app_cfg = store.config();
        let use_gamemode = launch_cfg.gamemode_enabled || app_cfg.compatibility.default_gamemode;
        let use_mangohud = launch_cfg.mangohud_enabled || app_cfg.compatibility.default_mangohud;

        let mut wrapper_chain: Vec<String> = Vec::new();
        if use_gamemode && launcher_stores::cli_tools::find_in_path("gamemoderun").is_some() {
            wrapper_chain.push("gamemoderun".into());
        }
        if use_mangohud && launcher_stores::cli_tools::find_in_path("mangohud").is_some() {
            wrapper_chain.push("mangohud".into());
        }

        let mut inner_program: PathBuf = prepared.executable.clone();
        let mut inner_args: Vec<String> = Vec::new();
        let mut env_map = prepared.env_vars.clone();
        for (k, v) in &launch_cfg.env_vars {
            env_map.insert(k.clone(), v.clone());
        }

        if prepared.is_windows_binary {
            let steam = SteamAdapter::new(store.clone());
            let runners = discover_runners(store.paths(), steam.locate_steam_root().as_deref());
            let target_runner_id = launch_cfg
                .runner_id
                .as_deref()
                .or(app_cfg.compatibility.default_runner_id.as_deref())
                .unwrap_or("native");
            let selected = runners
                .iter()
                .find(|r| r.id == target_runner_id)
                .or_else(|| runners.iter().find(|r| r.kind == RunnerKind::Proton))
                .or_else(|| runners.iter().find(|r| r.kind == RunnerKind::Wine));

            let prefix = launch_cfg
                .wine_prefix_path
                .clone()
                .unwrap_or_else(|| store.paths().default_wine_prefix_for(&game.id));
            std::fs::create_dir_all(&prefix)?;

            if let Some(runner) = selected {
                match runner.kind {
                    RunnerKind::Proton => {
                        let umu = detect_tool(CliToolKind::UmuRun, store.paths(), &app_cfg)
                            .path
                            .context("umu-run is required to launch Windows games with Proton on Linux")?;
                        env_map.insert(
                            "PROTONPATH".into(),
                            runner.path.to_string_lossy().to_string(),
                        );
                        env_map.insert("WINEPREFIX".into(), prefix.to_string_lossy().to_string());
                        env_map.insert(
                            "GAMEID".into(),
                            game.wine_game_id
                                .clone()
                                .unwrap_or_else(|| "umu-default".to_string()),
                        );
                        env_map.insert(
                            "STORE".into(),
                            match game.storefront {
                                Storefront::Gog => "gog".into(),
                                Storefront::Epic => "egs".into(),
                                Storefront::Steam => "steam".into(),
                            },
                        );
                        inner_program = umu;
                        inner_args.push(prepared.executable.to_string_lossy().to_string());
                    }
                    RunnerKind::Wine => {
                        env_map.insert("WINEPREFIX".into(), prefix.to_string_lossy().to_string());
                        inner_program = runner.path.clone();
                        inner_args.push(prepared.executable.to_string_lossy().to_string());
                    }
                    RunnerKind::Native => {
                        bail!("A Proton or Wine runner is required to launch Windows builds on Linux");
                    }
                }
            } else {
                bail!("No Proton or Wine runner found on Linux");
            }
        }

        inner_args.extend(prepared.args.clone());
        inner_args.extend(extra_args);

        let mut cmd = if let Some(first_wrapper) = wrapper_chain.first() {
            let mut c = Command::new(first_wrapper);
            for w in wrapper_chain.iter().skip(1) {
                c.arg(w);
            }
            c.arg(&inner_program);
            c.args(&inner_args);
            c
        } else {
            let mut c = Command::new(&inner_program);
            c.args(&inner_args);
            c
        };

        if let Some(dir) = &prepared.working_dir {
            cmd.current_dir(dir);
        }
        for (k, v) in env_map {
            cmd.env(k, v);
        }
        Ok(cmd)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_launch_args_with_quotes_and_escapes() {
        let args = split_launch_args(r#"-fullscreen --title "My Game" -flag='hello world'"#);
        assert_eq!(
            args,
            vec!["-fullscreen", "--title", "My Game", "-flag=hello world"]
        );
    }
}
