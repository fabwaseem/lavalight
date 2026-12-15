//! Where lavalight keeps everything. One root, so `uninstall` can remove it all.

use anyhow::{Context, Result};
use std::path::PathBuf;

pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new() -> Result<Self> {
        let root = match std::env::var_os("LAVALIGHT_HOME") {
            Some(p) => PathBuf::from(p),
            None => dirs::data_local_dir()
                .context("cannot find the local data folder")?
                .join("lavalight"),
        };
        Ok(Self { root })
    }

    pub fn engines(&self) -> PathBuf { self.root.join("engines") }
    pub fn engine(&self, version: &str) -> PathBuf { self.engines().join(format!("v{version}")) }
    pub fn current_file(&self) -> PathBuf { self.engines().join("current") }
    pub fn previous_file(&self) -> PathBuf { self.engines().join("previous") }
    pub fn runtime(&self) -> PathBuf { self.root.join("runtime") }
    pub fn cublas(&self) -> PathBuf { self.runtime().join("cublas") }
    pub fn ffmpeg(&self) -> PathBuf { self.runtime().join("ffmpeg") }
    pub fn uv_dir(&self) -> PathBuf { self.runtime().join("uv") }
    pub fn models(&self) -> PathBuf { self.root.join("models") }
    pub fn downloads(&self) -> PathBuf { self.root.join("downloads") }
    pub fn config(&self) -> PathBuf { self.root.join("config.json") }
    pub fn state(&self) -> PathBuf { self.root.join("state.json") }
    pub fn logs(&self) -> PathBuf { self.root.join("logs") }

    /// The active engine version, from `engines/current`.
    pub fn current_version(&self) -> Option<String> {
        read_trimmed(&self.current_file())
    }

    pub fn previous_version(&self) -> Option<String> {
        read_trimmed(&self.previous_file())
    }

    /// The active engine's folder, when one is installed and present.
    pub fn current_engine(&self) -> Option<PathBuf> {
        let dir = self.engine(&self.current_version()?);
        dir.join(exe("bin/basalt")).exists().then_some(dir)
    }
}

fn read_trimmed(p: &std::path::Path) -> Option<String> {
    let s = std::fs::read_to_string(p).ok()?;
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// `name` with `.exe` on Windows.
pub fn exe(name: &str) -> String {
    if cfg!(windows) { format!("{name}.exe") } else { name.to_string() }
}
