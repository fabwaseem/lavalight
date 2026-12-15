//! The full install: engine, runtime, a model and settings. Every step is skipped when already done, so running it
//! again repairs or resumes an install.

use crate::paths::Paths;
use crate::progress::Reporter;
use crate::{config, doctor, models, release, runtime};
use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Options {
    /// Release to install; None is the latest.
    pub version: Option<String>,
    /// Catalog id (or unique prefix) of the model to download; None skips the model.
    pub model: Option<String>,
    /// Also set up FFmpeg for video input.
    pub video: bool,
}

pub fn install(paths: &Paths, opts: &Options, rep: &Reporter) -> Result<()> {
    rep.step("Checking this computer");
    let report = doctor::run(paths);
    let gpu = report.gpus.first().context("no NVIDIA GPU found: install the NVIDIA driver (R580 or newer) first")?;
    if !report.gpus.iter().any(|g| g.is_blackwell()) {
        bail!("{} is not a Blackwell GPU; Basalt needs compute capability 12.0 or 12.1 (RTX 50 series, RTX PRO 6000, DGX Spark)", gpu.name);
    }
    rep.info(format!("{} · driver {} · {:.0} GiB RAM", gpu.name, gpu.driver, report.ram_total_gib));

    rep.step("Downloading Basalt");
    let (manifest, base) = release::fetch_manifest(opts.version.as_deref())?;
    rep.info(format!("Basalt {} · signature verified", manifest.version));
    if gpu.driver_major() < manifest.min_driver {
        rep.warn(format!("driver {} is older than R{} that this release needs: update it from nvidia.com", gpu.driver, manifest.min_driver));
    }
    let engine = release::install_engine(paths, &manifest, &base, rep)?;

    rep.step("Installing cuBLAS");
    runtime::ensure_cublas(paths, rep)?;

    rep.step("Setting up the Python server");
    runtime::ensure_venv(paths, &engine, rep)?;

    if opts.video {
        rep.step("Setting up video input");
        if let Err(e) = runtime::ensure_ffmpeg(paths, rep) {
            rep.warn(format!("video input stays off: {e:#}"));
        }
    }
    if paths.current_version().as_deref() != Some(manifest.version.as_str()) {
        if let Some(old) = paths.current_version() {
            std::fs::write(paths.previous_file(), old)?;
        }
        std::fs::write(paths.current_file(), &manifest.version)?;
    }

    if let Some(q) = &opts.model {
        rep.step("Downloading the model");
        let file = pull_model(paths, q, rep)?;
        rep.step("Choosing settings");
        use_model(paths, &file, rep)?;
    }
    rep.step("Done");
    Ok(())
}

/// Download a catalog model's default pack. Returns the file.
pub fn pull_model(paths: &Paths, query: &str, rep: &Reporter) -> Result<PathBuf> {
    let catalog = models::catalog(paths.current_engine().as_deref())?;
    let m = models::find(&catalog, query)?;
    let repo = models::repo(m)?;
    rep.info(format!("{}: looking up huggingface.co/{repo}", m.name));
    let files = models::pack_files(&repo)?;
    let f = models::default_file(m, &files).with_context(|| format!("huggingface.co/{repo} has no .basalt file"))?;
    models::pull(paths, f, rep)
}

/// Switch the config to `file`, with settings recommended for this machine (keeping the port).
pub fn use_model(paths: &Paths, file: &std::path::Path, rep: &Reporter) -> Result<config::Settings> {
    let report = doctor::run(paths);
    let catalog = models::catalog(paths.current_engine().as_deref()).unwrap_or_default();
    let mut s = config::recommend(file, &report, &catalog);
    if let Ok(Some(old)) = config::read(paths) {
        s.port = old.port;
        s.host = old.host;
    }
    match config::check(paths, &s) {
        Ok((true, _)) => rep.info("settings checked by Basalt"),
        Ok((false, msg)) => bail!("Basalt rejected the settings: {msg}"),
        Err(e) => rep.warn(format!("could not check the settings: {e:#}")),
    }
    config::write(paths, &s)?;
    rep.info(format!(
        "{} · KV {} · context {}K",
        s.alias,
        s.kv.as_deref().unwrap_or("default"),
        s.max_context / 1024
    ));
    Ok(s)
}
