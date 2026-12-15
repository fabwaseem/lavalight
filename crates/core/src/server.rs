//! Run the Basalt server in the background, stop it, and ask how it is.

use crate::config;
use crate::paths::{exe, Paths};
use anyhow::{bail, Context, Result};
use serde::Serialize;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// A basalt process from lavalight's engines is alive.
    pub running: bool,
    /// The server answers /health and the model is loaded.
    pub ready: bool,
    /// The server answers but is still loading the model.
    pub loading: bool,
    /// Load progress 0-100, while loading.
    pub load_percent: Option<f64>,
    pub load_message: Option<String>,
    pub pids: Vec<u32>,
    pub url: String,
    pub port: u16,
    pub model: Option<String>,
    /// What the server is doing right now, from Basalt's /status (any client: the app, OpenCode, Claude Code...).
    pub activity: Option<Activity>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub busy: bool,
    /// e.g. "thinking", "answering"; None when idle.
    pub phase: Option<String>,
    pub generated: u64,
    pub prompt_tokens: u64,
    pub tok_per_s: Option<f64>,
}

fn activity(port: u16) -> Option<Activity> {
    let mut r = crate::http::local_agent(Duration::from_millis(1500)).get(&format!("{}/status", base_url(port))).call().ok()?;
    if !r.status().is_success() {
        return None;
    }
    let v: serde_json::Value = r.body_mut().read_json().ok()?;
    Some(Activity {
        busy: v["busy"].as_bool().unwrap_or(false),
        phase: v["phase"].as_str().map(str::to_string),
        generated: v["generated"].as_u64().unwrap_or(0),
        prompt_tokens: v["prompt_tokens"].as_u64().unwrap_or(0),
        tok_per_s: v["tokens_per_s"].as_f64(),
    })
}

pub fn log_file(paths: &Paths) -> PathBuf {
    paths.logs().join("server.log")
}

fn base_url(port: u16) -> String {
    format!("http://127.0.0.1:{port}")
}

fn port(paths: &Paths) -> u16 {
    config::read(paths).ok().flatten().map(|s| s.port).unwrap_or(8080)
}

/// Basalt processes started from lavalight's engines folder (never someone else's basalt).
pub fn our_pids(paths: &Paths) -> Vec<u32> {
    let mut sys = match sysinfo::System::new() {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let engines = dunce_canon(&paths.engines());
    sys.processes()
        .values()
        .filter(|p| p.exe().is_some_and(|e| dunce_canon(e).starts_with(&engines)))
        .map(|p| p.pid().as_u32())
        .collect()
}

fn dunce_canon(p: &std::path::Path) -> PathBuf {
    let s = p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    PathBuf::from(s.to_string_lossy().trim_start_matches(r"\\?\").to_lowercase())
}

/// What `/health` says. `up`: something answers on the port.
#[derive(Debug, Default)]
pub struct Health {
    pub up: bool,
    pub loaded: bool,
    pub percent: Option<f64>,
    pub message: Option<String>,
}

pub fn health_of(port: u16) -> Health {
    let Ok(mut r) = crate::http::local_agent(Duration::from_millis(1500)).get(&format!("{}/health", base_url(port))).call() else {
        return Health::default();
    };
    let v: serde_json::Value = r.body_mut().read_json().unwrap_or_default();
    // Basalt answers /health before the weights are in; `loaded` says when they are.
    // Phases: {"status": "starting"} (no model yet), then "loading": true with "percent", then "loaded": true.
    let loaded = r.status().is_success() && v["status"] != "starting" && v["loaded"].as_bool().unwrap_or(true);
    Health {
        up: true,
        loaded,
        percent: v["percent"].as_f64().or(v["progress"].as_f64().map(|p| if p <= 1.0 { p * 100.0 } else { p })),
        message: v["message"].as_str().map(str::to_string),
    }
}

/// The server is up and its model loaded.
pub fn health(port: u16) -> bool {
    health_of(port).loaded
}

pub fn status(paths: &Paths) -> Status {
    let port = port(paths);
    let pids = our_pids(paths);
    let h = health_of(port);
    let ready = h.loaded;
    let model = if ready {
        crate::http::local_agent(Duration::from_secs(2))
            .get(&format!("{}/v1/models", base_url(port)))
            .call()
            .ok()
            .and_then(|mut r| r.body_mut().read_json::<serde_json::Value>().ok())
            .and_then(|v| v["data"][0]["id"].as_str().map(str::to_string))
    } else {
        None
    };
    Status {
        running: !pids.is_empty() || h.up,
        ready,
        loading: h.up && !h.loaded,
        load_percent: h.percent.filter(|_| h.up && !h.loaded),
        load_message: h.message.filter(|_| h.up && !h.loaded),
        pids,
        url: base_url(port),
        port,
        activity: if ready { activity(port) } else { None },
        model,
    }
}

/// Start `basalt serve` in the background with lavalight's config. Output goes to logs/server.log.
pub fn start(paths: &Paths) -> Result<()> {
    if !our_pids(paths).is_empty() {
        return Ok(());
    }
    let engine = paths.current_engine().context("Basalt is not installed")?;
    if !paths.config().exists() {
        bail!("no config yet: pick a model first");
    }
    let port = port(paths);
    if health_of(port).up || std::net::TcpListener::bind(("127.0.0.1", port)).is_err() {
        bail!("port {port} is already in use by another program (another Basalt?); pick another port in Settings");
    }
    fs::create_dir_all(paths.logs())?;
    let log = File::create(log_file(paths))?;

    // cuBLAS and FFmpeg folders go first on PATH; Basalt finds its DLLs there.
    let mut dirs: Vec<PathBuf> = vec![];
    if let Some(d) = crate::doctor::find_cublas(paths).filter(|d| d.exists()) {
        dirs.push(d);
    }
    if let Some(d) = crate::runtime::ffmpeg_dir(paths).filter(|d| d.exists()) {
        dirs.push(d);
    }
    let var = if cfg!(windows) { "PATH" } else { "LD_LIBRARY_PATH" };
    if let Some(old) = std::env::var_os(var) {
        dirs.extend(std::env::split_paths(&old));
    }

    let mut cmd = Command::new(engine.join(exe("bin/basalt")));
    cmd.arg("serve")
        .arg("--config")
        .arg(paths.config())
        .current_dir(&engine)
        .env(var, std::env::join_paths(dirs)?)
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(log.try_clone()?)
        .stderr(log);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().context("starting basalt")?;
    Ok(())
}

/// Wait until /health answers, the process dies, or `timeout` passes.
pub fn wait_ready(paths: &Paths, timeout: Duration) -> Result<()> {
    let port = port(paths);
    let t0 = Instant::now();
    std::thread::sleep(Duration::from_millis(500));
    while t0.elapsed() < timeout {
        if health(port) {
            return Ok(());
        }
        if our_pids(paths).is_empty() {
            bail!("Basalt stopped while starting:\n{}", tail(paths, 15));
        }
        std::thread::sleep(Duration::from_millis(700));
    }
    bail!("Basalt did not become ready in {}s", timeout.as_secs())
}

/// Stop every basalt process from lavalight's engines (and its Python server child).
pub fn stop(paths: &Paths) -> Result<()> {
    let pids = our_pids(paths);
    for pid in &pids {
        #[cfg(windows)]
        {
            let mut c = Command::new("taskkill");
            c.args(["/T", "/F", "/PID", &pid.to_string()]);
            crate::proc::output(c).ok();
        }
        #[cfg(unix)]
        {
            let mut c = Command::new("kill");
            c.args(["-TERM", &format!("-{pid}")]);
            crate::proc::output(c).ok();
        }
    }
    let t0 = Instant::now();
    while !our_pids(paths).is_empty() && t0.elapsed() < Duration::from_secs(15) {
        std::thread::sleep(Duration::from_millis(300));
    }
    if !our_pids(paths).is_empty() {
        bail!("Basalt did not stop");
    }
    Ok(())
}

/// The last `lines` lines of the server log.
pub fn tail(paths: &Paths, lines: usize) -> String {
    let Ok(mut f) = File::open(log_file(paths)) else { return String::new() };
    let len = f.metadata().map(|m| m.len()).unwrap_or(0);
    let start = len.saturating_sub(256 * 1024);
    f.seek(SeekFrom::Start(start)).ok();
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok();
    let text = String::from_utf8_lossy(&buf);
    let all: Vec<&str> = text.lines().collect();
    all[all.len().saturating_sub(lines)..].join("\n")
}
