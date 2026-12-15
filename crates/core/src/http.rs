//! Downloads that survive bad connections: resume with HTTP Range, retry with backoff, check SHA-256.

use crate::progress::{Event, Reporter};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!("lavalight/", env!("CARGO_PKG_VERSION"));
const ATTEMPTS: u32 = 8;

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(30)))
        // a stalled read should fail and be retried, not hang forever
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// An agent for the local server: no proxy, a timeout per request.
pub fn local_agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .proxy(None)
        .build()
        .into()
}

/// GET a small text/JSON body, retrying a few times.
pub fn get_string(url: &str) -> Result<String> {
    let mut last = None;
    for attempt in 0..4 {
        match agent().get(url).call() {
            Ok(mut resp) if resp.status().is_success() => {
                return resp.body_mut().read_to_string().with_context(|| format!("reading {url}"));
            }
            Ok(resp) if resp.status().as_u16() == 404 => bail!("{url}: not found (404)"),
            Ok(resp) => last = Some(anyhow::anyhow!("{url}: HTTP {}", resp.status())),
            Err(e) => last = Some(anyhow::anyhow!("{url}: {e}")),
        }
        backoff(attempt);
    }
    Err(last.unwrap())
}

pub fn get_json(url: &str) -> Result<serde_json::Value> {
    let text = get_string(url)?;
    serde_json::from_str(&text).with_context(|| format!("{url}: not JSON"))
}

/// Download `url` to `dest`, resuming a `<dest>.part` left by an earlier try. When `sha256` is given the finished
/// file must match it, else it is deleted and the call fails. Returns at once when `dest` already matches.
pub fn download(url: &str, dest: &Path, sha256: Option<&str>, label: &str, rep: &Reporter) -> Result<()> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        match sha256 {
            Some(want) if file_sha256(dest)? == want.to_lowercase() => return Ok(()),
            Some(_) => fs::remove_file(dest)?,
            None => return Ok(()),
        }
    }
    let part = part_path(dest)?;

    let mut last_err = None;
    for attempt in 0..ATTEMPTS {
        match fetch_into(url, &part, label, rep) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                rep.warn(format!("{label}: {e:#} (retrying, attempt {}/{ATTEMPTS})", attempt + 1));
                last_err = Some(e);
                backoff(attempt);
            }
        }
    }
    rep.emit(Event::DownloadDone { label: label.to_string() });
    if let Some(e) = last_err {
        return Err(e.context(format!("downloading {label} failed after {ATTEMPTS} attempts; try again to resume")));
    }

    if let Some(want) = sha256 {
        rep.info(format!("{label}: checking SHA-256"));
        let got = file_sha256(&part)?;
        if got != want.to_lowercase() {
            fs::remove_file(&part).ok();
            bail!("{label}: SHA-256 mismatch (expected {want}, got {got}); the file was deleted");
        }
    }
    fs::rename(&part, dest).with_context(|| format!("moving {} into place", dest.display()))?;
    Ok(())
}

/// `<dest>.part`, where an unfinished download lives.
pub fn part_path(dest: &Path) -> Result<std::path::PathBuf> {
    let mut name = dest.file_name().context("download target has no file name")?.to_os_string();
    name.push(".part");
    Ok(dest.with_file_name(name))
}

fn fetch_into(url: &str, part: &Path, label: &str, rep: &Reporter) -> Result<()> {
    let have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    let mut req = agent().get(url);
    if have > 0 {
        req = req.header("Range", &format!("bytes={have}-"));
    }
    let mut resp = req.call()?;
    let resumed = match resp.status().as_u16() {
        206 => true,
        200 => false,
        416 => return Ok(()), // the part file is already complete
        s => bail!("HTTP {s}"),
    };
    let remaining: u64 = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let start = if resumed { have } else { 0 };
    let total = if remaining > 0 { start + remaining } else { 0 };
    if resumed && have > 0 {
        rep.info(format!("{label}: resuming at {:.1} MB", have as f64 / 1e6));
    }

    let mut file = if resumed { OpenOptions::new().append(true).open(part)? } else { File::create(part)? };
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut buf = vec![0u8; 1 << 20];
    let mut done = start;
    let mut last_report = Instant::now() - Duration::from_secs(1);
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        file.write_all(&buf[..n])?;
        done += n as u64;
        if last_report.elapsed() >= Duration::from_millis(200) {
            rep.emit(Event::Download { label: label.to_string(), done, total });
            last_report = Instant::now();
        }
    }
    file.flush()?;
    rep.emit(Event::Download { label: label.to_string(), done, total });
    if total > 0 && done < total {
        bail!("connection closed early");
    }
    Ok(())
}

pub fn file_sha256(path: &Path) -> Result<String> {
    let mut f = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(hex::encode(h.finalize()))
}

fn backoff(attempt: u32) {
    std::thread::sleep(Duration::from_secs(u64::from((attempt + 1).min(6)) * 2));
}
