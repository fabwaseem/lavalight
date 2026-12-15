//! Updates that never leave a broken install: the new release goes into its own folder, is checked with its own
//! `basalt doctor`, and only then becomes current. The previous version stays for `rollback`.

use crate::paths::{exe, Paths};
use crate::progress::Reporter;
use crate::{release, runtime, server};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    pub current: Option<String>,
    pub previous: Option<String>,
    pub latest: String,
    pub available: bool,
    pub notes_url: String,
}

fn newer(a: &str, b: &str) -> bool {
    let p = |s: &str| s.split('.').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    p(a) > p(b)
}

pub fn check(paths: &Paths) -> Result<Info> {
    let (m, _) = release::fetch_manifest(None)?;
    let current = paths.current_version();
    Ok(Info {
        available: current.as_deref().is_none_or(|c| newer(&m.version, c)),
        notes_url: format!("https://github.com/jesdga95/basalt/releases/tag/{}", m.tag),
        previous: paths.previous_version(),
        current,
        latest: m.version,
    })
}

/// Run an engine's own `basalt doctor`. Returns (ok, output).
pub fn engine_doctor(paths: &Paths, version: &str) -> Result<(bool, String)> {
    let dir = paths.engine(version);
    let mut cmd = Command::new(dir.join(exe("bin/basalt")));
    cmd.arg("doctor").current_dir(&dir).env("NO_COLOR", "1");
    if let Some(d) = crate::doctor::find_cublas(paths).filter(|d| d.exists()) {
        let var = if cfg!(windows) { "PATH" } else { "LD_LIBRARY_PATH" };
        let mut dirs = vec![d];
        if let Some(old) = std::env::var_os(var) {
            dirs.extend(std::env::split_paths(&old));
        }
        cmd.env(var, std::env::join_paths(dirs)?);
    }
    crate::proc::output(cmd)
}

/// Install the latest release beside the current one, check it, switch to it, restart the server if it was running.
/// Any failure leaves the current version in place.
pub fn update(paths: &Paths, rep: &Reporter) -> Result<String> {
    rep.step("Checking for updates");
    let (m, base) = release::fetch_manifest(None)?;
    let old = paths.current_version();
    if old.as_deref() == Some(m.version.as_str()) {
        rep.info(format!("Basalt {} is the latest", m.version));
        return Ok(m.version);
    }
    rep.step(format!("Downloading Basalt {}", m.version));
    let engine = release::install_engine(paths, &m, &base, rep)?;
    rep.step("Setting up the Python server");
    runtime::ensure_venv(paths, &engine, rep)?;
    rep.step("Checking the new version");
    let (ok, out) = engine_doctor(paths, &m.version)?;
    if !ok {
        bail!("the new version's doctor found problems; staying on {}:\n{}", old.unwrap_or_default(), out.trim());
    }

    let was_running = !server::our_pids(paths).is_empty();
    if was_running {
        rep.step("Restarting the server");
        server::stop(paths)?;
    }
    switch_to(paths, &m.version)?;
    if was_running {
        if let Err(e) = server::start(paths).and_then(|_| server::wait_ready(paths, Duration::from_secs(300))) {
            rep.warn(format!("the new version did not start ({e:#}); rolling back"));
            server::stop(paths).ok();
            if let Some(o) = &old {
                switch_to(paths, o)?;
                server::start(paths)?;
            }
            bail!("update failed; back on the previous version");
        }
    }
    prune(paths);
    rep.step("Done");
    rep.info(format!("Basalt {} is installed", m.version));
    Ok(m.version)
}

/// Make `version` current; the old current becomes previous.
fn switch_to(paths: &Paths, version: &str) -> Result<()> {
    if let Some(cur) = paths.current_version().filter(|c| c != version) {
        std::fs::write(paths.previous_file(), cur)?;
    }
    std::fs::write(paths.current_file(), version)?;
    Ok(())
}

pub fn rollback(paths: &Paths, rep: &Reporter) -> Result<String> {
    let prev = paths.previous_version().context("there is no previous version")?;
    if !paths.engine(&prev).exists() {
        bail!("version {prev} is no longer on disk");
    }
    let was_running = !server::our_pids(paths).is_empty();
    if was_running {
        server::stop(paths)?;
    }
    switch_to(paths, &prev)?;
    if was_running {
        server::start(paths)?;
    }
    rep.info(format!("back on Basalt {prev}"));
    Ok(prev)
}

/// Delete engine folders other than current and previous, and leftovers of interrupted unpacks.
fn prune(paths: &Paths) {
    let keep: Vec<String> =
        [paths.current_version(), paths.previous_version()].into_iter().flatten().map(|v| format!("v{v}")).collect();
    let Ok(rd) = std::fs::read_dir(paths.engines()) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if e.path().is_dir() && name.starts_with('v') && !keep.contains(&name) {
            std::fs::remove_dir_all(e.path()).ok();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn version_order() {
        assert!(super::newer("0.10.0", "0.9.3"));
        assert!(!super::newer("0.8.0", "0.8.0"));
    }
}
