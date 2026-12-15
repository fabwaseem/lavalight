//! Basalt's signed releases: `release.json` is signed with minisign; each archive's SHA-256 is in it.
//! Format: https://github.com/jesdga95/basalt/blob/main/docs/release-manifest.md

use crate::http;
use crate::paths::Paths;
use crate::progress::Reporter;
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::fs::{self, File};
use std::path::{Component, Path, PathBuf};

/// Basalt's release signing key, as pinned in docs/release-manifest.md.
pub const PUBLIC_KEY: &str = "RWRhA2IaIZdjqpYwsI09d0kn79OedZqql6BE0BIpxuM49IRvLdET+a65";
const REPO: &str = "https://github.com/jesdga95/basalt";

#[derive(Debug, Deserialize)]
pub struct Manifest {
    pub schema: u32,
    pub version: String,
    pub tag: String,
    pub commit: String,
    pub min_driver: u32,
    pub assets: Vec<Asset>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Asset {
    pub name: String,
    pub platform: String,
    pub size: u64,
    pub sha256: String,
    pub cuda_version: Option<String>,
}

/// `windows-x64`, `linux-arm64`, ... as the manifest names platforms.
pub fn platform() -> Result<&'static str> {
    Ok(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        (os, arch) => bail!("Basalt has no release for {os}/{arch}"),
    })
}

fn base_url(version: Option<&str>) -> String {
    match version {
        None | Some("latest") => format!("{REPO}/releases/latest/download"),
        Some(v) => format!("{REPO}/releases/download/v{}", v.trim_start_matches('v')),
    }
}

/// Fetch `release.json` and its signature, verify the signature against the pinned key, and parse it.
pub fn fetch_manifest(version: Option<&str>) -> Result<(Manifest, String)> {
    let base = base_url(version);
    let json = http::get_string(&format!("{base}/release.json")).context("fetching the release manifest")?;
    let sig = http::get_string(&format!("{base}/release.json.minisig")).context("fetching the manifest signature")?;
    verify(json.as_bytes(), &sig)?;
    let m: Manifest = serde_json::from_str(&json).context("parsing release.json")?;
    if m.schema != 1 {
        bail!("release.json schema {} is newer than this lavalight understands; update lavalight", m.schema);
    }
    if let Some(v) = version.filter(|v| *v != "latest") {
        if m.version != v.trim_start_matches('v') {
            bail!("asked for {v} but the signed manifest says {}", m.version);
        }
    }
    Ok((m, base))
}

pub fn verify(data: &[u8], sig_text: &str) -> Result<()> {
    let pk = minisign_verify::PublicKey::from_base64(PUBLIC_KEY).expect("pinned key is valid");
    let sig = minisign_verify::Signature::decode(sig_text).context("the manifest signature is malformed")?;
    pk.verify(data, &sig, false)
        .context("release.json does NOT match Basalt's signing key: refusing to install")?;
    Ok(())
}

impl Manifest {
    pub fn asset_for(&self, platform: &str) -> Result<&Asset> {
        self.assets
            .iter()
            .find(|a| a.platform == platform)
            .with_context(|| format!("release {} has no {platform} archive", self.version))
    }
}

/// Download, verify and unpack the engine for this platform into `engines/v<version>`. Returns its folder.
pub fn install_engine(paths: &Paths, m: &Manifest, base: &str, rep: &Reporter) -> Result<PathBuf> {
    let asset = m.asset_for(platform()?)?;
    let dest = paths.engine(&m.version);
    if dest.join(crate::paths::exe("bin/basalt")).exists() {
        rep.info(format!("Basalt {} is already installed", m.version));
        return Ok(dest);
    }
    let archive = paths.downloads().join(&asset.name);
    http::download(
        &format!("{base}/{}", asset.name),
        &archive,
        Some(&asset.sha256),
        &format!("Basalt {}", m.version),
        rep,
    )?;
    rep.info(format!("verified {} (signed manifest + SHA-256)", asset.name));
    rep.step("Unpacking");

    let tmp = paths.engines().join(format!("v{}.unpacking", m.version));
    if tmp.exists() {
        fs::remove_dir_all(&tmp)?;
    }
    fs::create_dir_all(&tmp)?;
    if asset.name.ends_with(".zip") {
        unzip_strip_top(&archive, &tmp)?;
    } else {
        untar_gz_strip_top(&archive, &tmp)?;
    }
    if dest.exists() {
        fs::remove_dir_all(&dest)?;
    }
    fs::rename(&tmp, &dest).context("moving the unpacked engine into place")?;
    fs::remove_file(&archive).ok();
    rep.info(format!("unpacked to {}", dest.display()));
    Ok(dest)
}

/// Archives hold one top folder (`basalt-vX.Y.Z-platform/`); drop it. Refuses paths that escape `dest`.
fn strip_top(p: &Path) -> Option<PathBuf> {
    let mut comps = p.components();
    comps.next()?;
    let rest: PathBuf = comps.collect();
    let safe = rest.components().all(|c| matches!(c, Component::Normal(_)));
    (safe && !rest.as_os_str().is_empty()).then_some(rest)
}

fn unzip_strip_top(archive: &Path, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(name) = entry.enclosed_name() else { continue };
        let Some(rel) = strip_top(&name) else { continue };
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
        } else {
            if let Some(p) = out.parent() {
                fs::create_dir_all(p)?;
            }
            let mut f = File::create(&out)?;
            std::io::copy(&mut entry, &mut f)?;
        }
    }
    Ok(())
}

fn untar_gz_strip_top(archive: &Path, dest: &Path) -> Result<()> {
    let gz = flate2::read::GzDecoder::new(File::open(archive)?);
    let mut tar = tar::Archive::new(gz);
    tar.set_preserve_permissions(true);
    for entry in tar.entries()? {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        let Some(rel) = strip_top(&path) else { continue };
        let out = dest.join(rel);
        if let Some(p) = out.parent() {
            fs::create_dir_all(p)?;
        }
        entry.unpack(&out)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = include_str!("../tests/fixtures/release.json");
    const SIG: &str = include_str!("../tests/fixtures/release.json.minisig");

    #[test]
    fn real_v0_8_0_manifest_verifies() {
        verify(JSON.as_bytes(), SIG).expect("the published v0.8.0 manifest must verify");
        let m: Manifest = serde_json::from_str(JSON).unwrap();
        assert_eq!(m.version, "0.8.0");
        assert!(m.asset_for("windows-x64").is_ok());
        assert!(m.asset_for("linux-x64").is_ok());
    }

    #[test]
    fn tampered_manifest_is_refused() {
        let evil = JSON.replace("2fdcc6b2a0644152", "0000000000000000");
        assert_ne!(evil, JSON);
        assert!(verify(evil.as_bytes(), SIG).is_err());
    }

    #[test]
    fn strip_top_refuses_escapes() {
        assert_eq!(strip_top(Path::new("basalt-v0.8.0/bin/basalt.exe")), Some(PathBuf::from("bin/basalt.exe")));
        assert_eq!(strip_top(Path::new("basalt-v0.8.0/../evil")), None);
        assert_eq!(strip_top(Path::new("basalt-v0.8.0")), None);
    }
}
