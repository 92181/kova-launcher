use anyhow::{Context, Result, bail};
use flate2::read::GzDecoder;
use reqwest::Client;
use serde::Deserialize;
use sha2::{Digest, Sha512};
use std::io::BufReader;
use std::path::{Path, PathBuf};
use tar::Archive;
use tokio::io::AsyncWriteExt;
use tracing::info;

#[derive(Debug, Clone)]
pub struct ProtonGeRelease {
    pub tag_name: String,
    pub tarball_name: String,
    pub tarball_url: String,
    pub sha512_url: Option<String>,
    pub size_bytes: u64,
}

#[derive(Debug, Deserialize)]
struct GithubReleaseJson {
    tag_name: String,
    assets: Vec<GithubAssetJson>,
}

#[derive(Debug, Deserialize)]
struct GithubAssetJson {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub async fn fetch_proton_ge_releases() -> Result<Vec<ProtonGeRelease>> {
    let client = Client::builder()
        .user_agent("deck-launcher/0.1")
        .timeout(std::time::Duration::from_secs(20))
        .build()?;

    let releases: Vec<GithubReleaseJson> = client
        .get("https://api.github.com/repos/GloriousEggroll/proton-ge-custom/releases?per_page=15")
        .send()
        .await?
        .error_for_status()?
        .json()
        .await
        .context("failed to query Proton-GE releases from GitHub")?;

    let arch_tokens: &[&str] = match std::env::consts::ARCH {
        "x86_64" => &["x86_64", "amd64"],
        "aarch64" => &["aarch64", "arm64"],
        _ => &[std::env::consts::ARCH],
    };
    let mut out = Vec::new();
    for rel in releases {
        let Some(tarball) = rel
            .assets
            .iter()
            .find(|a| {
                let n = a.name.to_ascii_lowercase();
                n.ends_with(".tar.gz") && arch_tokens.iter().any(|tok| n.contains(tok))
            })
            .or_else(|| {
                rel.assets
                    .iter()
                    .find(|a| a.name.ends_with(".tar.gz"))
            })
        else {
            continue;
        };
        let sha_name = tarball
            .name
            .strip_suffix(".tar.gz")
            .map(|base| format!("{base}.sha512sum"));
        let sha512_url = sha_name
            .as_deref()
            .and_then(|expected| {
                rel.assets
                    .iter()
                    .find(|a| a.name.eq_ignore_ascii_case(expected))
            })
            .or_else(|| {
                rel.assets.iter().find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".sha512sum")
                        && arch_tokens.iter().any(|tok| n.contains(tok))
                })
            })
            .map(|a| a.browser_download_url.clone());

        out.push(ProtonGeRelease {
            tag_name: rel.tag_name,
            tarball_name: tarball.name.clone(),
            tarball_url: tarball.browser_download_url.clone(),
            sha512_url,
            size_bytes: tarball.size,
        });
    }
    Ok(out)
}

pub async fn install_proton_ge_release(
    release: &ProtonGeRelease,
    dest_dir: &Path,
) -> Result<PathBuf> {
    install_proton_ge_release_with_progress(release, dest_dir, |_, _, _| {}).await
}

pub async fn install_proton_ge_release_with_progress<F>(
    release: &ProtonGeRelease,
    dest_dir: &Path,
    mut on_progress: F,
) -> Result<PathBuf>
where
    F: FnMut(u64, u64, bool) + Send,
{
    std::fs::create_dir_all(dest_dir)?;
    let client = Client::builder()
        .user_agent("deck-launcher/0.1")
        .build()?;

    let expected_hash = if let Some(sha_url) = &release.sha512_url {
        let text = client
            .get(sha_url)
            .send()
            .await?
            .error_for_status()?
            .text()
            .await?;
        text.split_whitespace().next().map(|s| s.to_ascii_lowercase())
    } else {
        None
    };

    info!(
        "Downloading Proton-GE {} from {}",
        release.tag_name, release.tarball_url
    );
    let mut response = client
        .get(&release.tarball_url)
        .send()
        .await?
        .error_for_status()?;
    let total = if release.size_bytes > 0 {
        release.size_bytes
    } else {
        response.content_length().unwrap_or(0)
    };
    let tmp_path = dest_dir.join(format!(".{}.part", release.tag_name));
    let mut file = tokio::fs::File::create(&tmp_path).await?;
    let mut hasher = Sha512::new();
    let mut downloaded = 0u64;
    on_progress(0, total, false);

    while let Some(chunk) = response.chunk().await? {
        file.write_all(&chunk).await?;
        hasher.update(&chunk);
        downloaded += chunk.len() as u64;
        on_progress(downloaded, total, false);
    }
    file.flush().await?;
    drop(file);

    if let Some(expected) = expected_hash {
        let actual = format!("{:x}", hasher.finalize());
        if actual != expected {
            let _ = tokio::fs::remove_file(&tmp_path).await;
            bail!(
                "Proton-GE SHA512 mismatch for {}: expected {}, got {}",
                release.tag_name,
                expected,
                actual
            );
        }
    }

    on_progress(downloaded, total.max(downloaded), true);
    let dest = dest_dir.to_path_buf();
    let archive_path = tmp_path.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        let file = std::fs::File::open(&archive_path)?;
        let gz = GzDecoder::new(BufReader::new(file));
        let mut archive = Archive::new(gz);
        archive.unpack(&dest)?;
        std::fs::remove_file(&archive_path)?;
        Ok(())
    })
    .await??;

    Ok(dest_dir.join(&release.tag_name))
}
