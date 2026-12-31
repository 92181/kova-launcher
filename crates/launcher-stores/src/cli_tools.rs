use anyhow::{Context, Result};
use launcher_core::{AppConfig, LauncherPaths};
use reqwest::Client;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use tracing::info;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CliToolKind {
    Gogdl,
    Legendary,
    UmuRun,
}

impl CliToolKind {
    pub fn executable_name(&self) -> &'static str {
        #[cfg(target_os = "windows")]
        {
            match self {
                CliToolKind::Gogdl => "gogdl.exe",
                CliToolKind::Legendary => "legendary.exe",
                CliToolKind::UmuRun => "umu-run",
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            match self {
                CliToolKind::Gogdl => "gogdl",
                CliToolKind::Legendary => "legendary",
                CliToolKind::UmuRun => "umu-run",
            }
        }
    }

    pub fn display_name(&self) -> &'static str {
        match self {
            CliToolKind::Gogdl => "gogdl (GOG)",
            CliToolKind::Legendary => "legendary (Epic)",
            CliToolKind::UmuRun => "umu-run (Linux Proton)",
        }
    }

    fn github_repo(&self) -> &'static str {
        match self {
            CliToolKind::Gogdl => "Heroic-Games-Launcher/heroic-gogdl",
            CliToolKind::Legendary => "derrod/legendary",
            CliToolKind::UmuRun => "Open-Wine-Components/umu-launcher",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CliToolStatus {
    pub kind: CliToolKind,
    pub path: Option<PathBuf>,
    pub version: Option<String>,
}

pub fn detect_tool(kind: CliToolKind, paths: &LauncherPaths, cfg: &AppConfig) -> CliToolStatus {
    let configured = match kind {
        CliToolKind::Gogdl => cfg.gog.gogdl_path.as_ref(),
        CliToolKind::Legendary => cfg.epic.legendary_path.as_ref(),
        CliToolKind::UmuRun => cfg.compatibility.umu_path.as_ref(),
    };

    let candidate = configured
        .filter(|p| p.exists())
        .cloned()
        .or_else(|| {
            let local = paths.bin_dir.join(kind.executable_name());
            local.exists().then_some(local)
        })
        .or_else(|| find_in_path(kind.executable_name()));

    let version = candidate.as_deref().and_then(probe_version);
    CliToolStatus {
        kind,
        path: candidate,
        version,
    }
}

pub fn find_in_path(binary: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let candidate = dir.join(binary);
        if candidate.is_file() {
            return Some(candidate);
        }
        #[cfg(target_os = "windows")]
        if !binary.ends_with(".exe") {
            let exe = dir.join(format!("{binary}.exe"));
            if exe.is_file() {
                return Some(exe);
            }
        }
    }
    None
}

fn probe_version(exe: &Path) -> Option<String> {
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--version");
    launcher_core::process::hide_console_std(&mut cmd);
    let out = cmd.output().ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    let line = stdout
        .lines()
        .chain(stderr.lines())
        .find(|l| !l.trim().is_empty())?
        .trim()
        .to_string();
    Some(line)
}

#[derive(Debug, Deserialize)]
struct GithubRelease {
    tag_name: String,
    assets: Vec<GithubAsset>,
}

#[derive(Debug, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub async fn install_tool_from_github(
    kind: CliToolKind,
    paths: &LauncherPaths,
) -> Result<PathBuf> {
    #[cfg(not(target_os = "linux"))]
    if kind == CliToolKind::UmuRun {
        anyhow::bail!("umu-run is only available on Linux");
    }

    let client = Client::builder()
        .user_agent("deck-launcher/0.1")
        .build()?;
    let url = format!(
        "https://api.github.com/repos/{}/releases/latest",
        kind.github_repo()
    );
    let release: GithubRelease = client
        .get(&url)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
        .with_context(|| format!("failed to query GitHub release for {}", kind.display_name()))?;

    let asset = select_release_asset(kind, &release.assets)
        .with_context(|| format!("no matching standalone binary asset found in release {}", release.tag_name))?;

    info!(
        "Downloading {} ({}) from {}",
        kind.display_name(),
        release.tag_name,
        asset.browser_download_url
    );
    let bytes = client
        .get(&asset.browser_download_url)
        .send()
        .await?
        .error_for_status()?
        .bytes()
        .await?;

    std::fs::create_dir_all(&paths.bin_dir)?;
    let target = paths.bin_dir.join(kind.executable_name());
    let data = if kind == CliToolKind::UmuRun
        && asset.name.to_ascii_lowercase().ends_with(".tar")
    {
        let mut archive = tar::Archive::new(std::io::Cursor::new(bytes.as_ref()));
        let mut extracted = None;
        for entry in archive.entries()? {
            let mut entry = entry?;
            let path = entry.path()?.to_string_lossy().to_string();
            if path == "umu-run" || path.ends_with("/umu-run") {
                let mut buf = Vec::new();
                std::io::Read::read_to_end(&mut entry, &mut buf)?;
                extracted = Some(buf);
                break;
            }
        }
        extracted.context("umu zipapp archive did not contain umu-run")?
    } else {
        bytes.to_vec()
    };
    let tmp = target.with_extension("download.tmp");
    tokio::fs::write(&tmp, &data).await?;
    tokio::fs::rename(&tmp, &target).await?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&target)?.permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&target, perms)?;
    }

    Ok(target)
}

fn select_release_asset(kind: CliToolKind, assets: &[GithubAsset]) -> Option<&GithubAsset> {
    if kind == CliToolKind::UmuRun {
        return assets.iter().find(|a| {
            let n = a.name.to_ascii_lowercase();
            n.contains("umu") && n.contains("zipapp") && n.ends_with(".tar")
        });
    }

    let os_token: &str = if cfg!(target_os = "windows") {
        "windows"
    } else if cfg!(target_os = "macos") {
        "macos"
    } else {
        "linux"
    };
    let arch_tokens: &[&str] = match std::env::consts::ARCH {
        "x86_64" => &["x86_64", "x64", "amd64"],
        "aarch64" => &["aarch64", "arm64"],
        _ => &[std::env::consts::ARCH],
    };

    assets
        .iter()
        .find(|a| {
            let n = a.name.to_ascii_lowercase();
            let matches_os = n.contains(os_token);
            let matches_arch = arch_tokens.iter().any(|tok| n.contains(tok));
            let not_archive = !n.ends_with(".sha256") && !n.ends_with(".sig");
            let matches_kind = match kind {
                CliToolKind::Gogdl => n.contains("gogdl"),
                CliToolKind::Legendary => n.contains("legendary"),
                CliToolKind::UmuRun => n.contains("umu"),
            };
            matches_os && matches_arch && matches_kind && not_archive
        })
        .or_else(|| {
            assets
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(kind.executable_name()))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn asset(name: &str) -> GithubAsset {
        GithubAsset {
            name: name.to_string(),
            browser_download_url: format!("https://example.invalid/{name}"),
        }
    }

    #[test]
    fn picks_asset_for_host_os_and_arch() {
        let assets = vec![
            asset("gogdl_linux_arm64"),
            asset("gogdl_linux_x86_64"),
            asset("gogdl_windows_arm64.exe"),
            asset("gogdl_windows_x86_64.exe"),
        ];
        let picked = select_release_asset(CliToolKind::Gogdl, &assets).unwrap();
        let expected = if cfg!(target_os = "windows") {
            if cfg!(target_arch = "aarch64") {
                "gogdl_windows_arm64.exe"
            } else {
                "gogdl_windows_x86_64.exe"
            }
        } else if cfg!(target_arch = "aarch64") {
            "gogdl_linux_arm64"
        } else {
            "gogdl_linux_x86_64"
        };
        assert_eq!(picked.name, expected);
    }

    #[test]
    fn picks_portable_umu_zipapp_not_package() {
        let assets = vec![
            asset("umu-launcher-1.4.4.fc43.x86_64.rpm"),
            asset("python3-umu-launcher_1.4.4-1_amd64_debian-12.deb"),
            asset("umu-launcher-1.4.4-zipapp.tar"),
        ];
        let picked = select_release_asset(CliToolKind::UmuRun, &assets).unwrap();
        assert_eq!(picked.name, "umu-launcher-1.4.4-zipapp.tar");
    }
}
