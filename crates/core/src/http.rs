//! Downloads that survive bad connections: resume with HTTP Range, retry with backoff, check SHA-256.

use crate::progress::{Event, Reporter};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const USER_AGENT: &str = concat!("lavalight/", env!("CARGO_PKG_VERSION"));
/// Tries that moved no bytes before giving up.
const ATTEMPTS: u32 = 10;
/// Hard cap on tries, progress or not.
const MAX_TRIES: u32 = 400;
/// Size of one ranged request.
const CHUNK: u64 = 8 << 20;

pub fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// An agent for one ranged chunk: it gets a generous but finite time (8 MB in 90 s is about 90 KB/s).
fn chunk_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(90)))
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
///
/// The body is fetched in ranged chunks, each with its own time limit, so a slow or shared connection keeps making
/// progress instead of tripping one limit for the whole file. A try that added bytes never counts against the
/// retry budget; only tries that moved nothing do, and each of those halves the chunk size.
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

    let size = |p: &Path| fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let mut last_err = None;
    let (mut stalls, mut tries) = (0u32, 0u32);
    while stalls < ATTEMPTS && tries < MAX_TRIES {
        tries += 1;
        let before = size(&part);
        let chunk = (CHUNK >> stalls.min(3)).max(1 << 20);
        match fetch_into(url, &part, label, rep, chunk) {
            Ok(()) => {
                last_err = None;
                break;
            }
            Err(e) => {
                let progressed = size(&part) > before;
                if !progressed {
                    stalls += 1;
                }
                rep.warn(format!(
                    "{label}: {} ({})",
                    friendly(&e),
                    if progressed { "kept going from where it stopped".to_string() } else { format!("retrying, attempt {stalls}/{ATTEMPTS}") }
                ));
                last_err = Some(e);
                backoff(stalls);
            }
        }
    }
    rep.emit(Event::DownloadDone { label: label.to_string() });
    if let Some(e) = last_err {
        let why = friendly(&e);
        return Err(e.context(format!(
            "downloading {label} didn't finish ({why}). Nothing is lost: run it again and it continues where it stopped"
        )));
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

/// A short, human reason for a failed try.
fn friendly(e: &anyhow::Error) -> String {
    let t = format!("{e:#}");
    let l = t.to_lowercase();
    if l.contains("timeout") || l.contains("timed out") {
        "the connection was too slow or stalled".into()
    } else if l.contains("closed early") || l.contains("reset") || l.contains("aborted") || l.contains("broken pipe") || l.contains("eof") {
        "the connection dropped".into()
    } else if l.contains("dns") || l.contains("resolve") || l.contains("connect") || l.contains("unreachable") {
        "couldn't reach the server; check the internet connection".into()
    } else {
        t
    }
}

/// `<dest>.part`, where an unfinished download lives.
pub fn part_path(dest: &Path) -> Result<std::path::PathBuf> {
    let mut name = dest.file_name().context("download target has no file name")?.to_os_string();
    name.push(".part");
    Ok(dest.with_file_name(name))
}

/// Fetch the rest of the file into `part`, one ranged chunk at a time. Falls back to a single streamed request when
/// the server ignores Range.
fn fetch_into(url: &str, part: &Path, label: &str, rep: &Reporter, chunk: u64) -> Result<()> {
    let mut have = fs::metadata(part).map(|m| m.len()).unwrap_or(0);
    if have > 0 {
        rep.info(format!("{label}: resuming at {:.1} MB", have as f64 / 1e6));
    }
    let mut file = OpenOptions::new().create(true).append(true).open(part)?;
    let mut total: u64 = 0;
    let mut last_report = Instant::now() - Duration::from_secs(1);
    let mut buf = vec![0u8; 256 << 10];

    loop {
        if total > 0 && have >= total {
            break;
        }
        let end = have + chunk - 1;
        let mut resp = chunk_agent().get(url).header("Range", &format!("bytes={have}-{end}")).call()?;
        let status = resp.status().as_u16();
        match status {
            416 => break, // already complete
            206 => {
                if let Some(t) = resp
                    .headers()
                    .get("content-range")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|v| v.rsplit('/').next())
                    .and_then(|v| v.parse::<u64>().ok())
                {
                    total = t;
                }
            }
            200 => {
                // No range support: start over and stream the whole body.
                drop(resp);
                file.set_len(0)?;
                drop(file);
                return stream_whole(url, part, label, rep);
            }
            s => bail!("HTTP {s}"),
        }
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        let mut got = 0u64;
        loop {
            let n = reader.read(&mut buf)?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            have += n as u64;
            got += n as u64;
            if last_report.elapsed() >= Duration::from_millis(200) {
                rep.emit(Event::Download { label: label.to_string(), done: have, total });
                last_report = Instant::now();
            }
        }
        file.flush()?;
        if got == 0 {
            bail!("connection closed early");
        }
        if total == 0 {
            break; // size unknown and the server stopped: treat as complete
        }
    }
    rep.emit(Event::Download { label: label.to_string(), done: have, total });
    Ok(())
}

fn stream_whole(url: &str, part: &Path, label: &str, rep: &Reporter) -> Result<()> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .user_agent(USER_AGENT)
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_body(Some(Duration::from_secs(6 * 3600)))
        .http_status_as_error(false)
        .build()
        .into();
    let mut resp = agent.get(url).call()?;
    if !resp.status().is_success() {
        bail!("HTTP {}", resp.status());
    }
    let total: u64 = resp.headers().get("content-length").and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut file = File::create(part)?;
    let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
    let mut buf = vec![0u8; 256 << 10];
    let (mut done, mut last_report) = (0u64, Instant::now() - Duration::from_secs(1));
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::net::TcpListener;

    /// A tiny Range-aware server that cuts the connection mid-body on its first two answers.
    fn serve(body: Vec<u8>) -> String {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = l.local_addr().unwrap();
        std::thread::spawn(move || {
            let mut n = 0;
            for mut s in l.incoming().flatten() {
                n += 1;
                let mut r = BufReader::new(s.try_clone().unwrap());
                let mut from = 0usize;
                let mut line = String::new();
                while r.read_line(&mut line).unwrap_or(0) > 2 {
                    if let Some(v) = line.to_lowercase().strip_prefix("range: bytes=") {
                        from = v.split('-').next().unwrap().trim().parse().unwrap();
                    }
                    line.clear();
                }
                let total = body.len();
                let to = (from + (1 << 20)).min(total); // 1 MB per answer, whatever was asked
                let part = &body[from..to];
                let head = format!("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{total}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", to - 1, part.len());
                let _ = s.write_all(head.as_bytes());
                let cut = if n <= 2 { part.len() / 2 } else { part.len() };
                let _ = s.write_all(&part[..cut]);
            }
        });
        format!("http://{addr}/f.bin")
    }

    #[test]
    fn download_survives_cut_connections_and_small_ranges() {
        let body: Vec<u8> = (0..3_500_000u32).map(|i| (i % 251) as u8).collect();
        let url = serve(body.clone());
        let dir = std::env::temp_dir().join(format!("lavalight-dl-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let dest = dir.join("f.bin");
        let want = hex::encode(Sha256::digest(&body));
        download(&url, &dest, Some(&want), "test", &Reporter::silent()).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), body);
        fs::remove_dir_all(&dir).ok();
    }
}
