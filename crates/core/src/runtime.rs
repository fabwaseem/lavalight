//! What a release archive lacks: cuBLAS 13, uv and the server's Python environment, and (opt-in) FFmpeg for video.
//! Everything comes from its upstream at install time, checked against the checksum that upstream publishes.

use crate::doctor;
use crate::http;
use crate::paths::{exe, Paths};
use crate::progress::Reporter;
use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;

// ---------------------------------------------------------------- cuBLAS

/// The library files Basalt loads, by platform.
fn cublas_files() -> &'static [&'static str] {
    if cfg!(windows) {
        &["cublas64_13.dll", "cublasLt64_13.dll"]
    } else {
        &["libcublas.so.13", "libcublasLt.so.13"]
    }
}

/// Make sure cuBLAS 13 is available. Uses the system's when present; else extracts the two libraries from NVIDIA's
/// `nvidia-cublas` wheel on PyPI (checked against the SHA-256 PyPI publishes) into `runtime/cublas`.
pub fn ensure_cublas(paths: &Paths, rep: &Reporter) -> Result<()> {
    if let Some(dir) = doctor::find_cublas(paths) {
        rep.info(format!("cuBLAS 13: found ({})", dir.display()));
        return Ok(());
    }
    let tag = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "win_amd64",
        ("windows", "aarch64") => "win_arm64",
        ("linux", "x86_64") => "manylinux",
        ("linux", "aarch64") => "aarch64",
        _ => bail!("no cuBLAS wheel for this platform"),
    };
    let meta = http::get_json("https://pypi.org/pypi/nvidia-cublas/json").context("asking PyPI for nvidia-cublas")?;
    let version = meta["info"]["version"].as_str().unwrap_or("?").to_string();
    if !version.starts_with("13.") {
        bail!("PyPI's nvidia-cublas is {version}, not 13.x; install the CUDA 13 toolkit instead");
    }
    let file = meta["urls"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|f| {
            let name = f["filename"].as_str().unwrap_or("");
            name.ends_with(".whl") && name.contains(tag) && (tag != "manylinux" || name.contains("x86_64"))
        })
        .context("PyPI has no nvidia-cublas wheel for this platform")?;
    let url = file["url"].as_str().context("wheel without url")?;
    let sha = file["digests"]["sha256"].as_str().context("wheel without sha256")?;
    let name = file["filename"].as_str().unwrap();
    rep.info(format!("cuBLAS 13: fetching NVIDIA's nvidia-cublas {version} (only two libraries are kept)"));
    let wheel = paths.downloads().join(name);
    http::download(url, &wheel, Some(sha), "cuBLAS", rep)?;

    let out = paths.cublas();
    fs::create_dir_all(&out)?;
    let mut zip = zip::ZipArchive::new(File::open(&wheel)?)?;
    let mut found = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let Some(fname) = entry.enclosed_name().and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned())) else {
            continue;
        };
        if cublas_files().contains(&fname.as_str()) {
            let mut f = File::create(out.join(&fname))?;
            std::io::copy(&mut entry, &mut f)?;
            found += 1;
        }
    }
    fs::remove_file(&wheel).ok();
    if found < cublas_files().len() {
        bail!("the nvidia-cublas wheel did not contain {:?}", cublas_files());
    }
    rep.info(format!("cuBLAS 13: installed to {}", out.display()));
    Ok(())
}

// ---------------------------------------------------------------- uv and the Python environment

/// Path to a usable `uv`: on PATH, else lavalight's own copy, downloaded from astral-sh/uv when missing.
pub fn ensure_uv(paths: &Paths, rep: &Reporter) -> Result<PathBuf> {
    if let Some(p) = doctor::find_on_path("uv") {
        return Ok(p);
    }
    let own = paths.uv_dir().join(exe("uv"));
    if own.exists() {
        return Ok(own);
    }
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "x86_64-pc-windows-msvc.zip",
        ("windows", "aarch64") => "aarch64-pc-windows-msvc.zip",
        ("linux", "x86_64") => "x86_64-unknown-linux-gnu.tar.gz",
        ("linux", "aarch64") => "aarch64-unknown-linux-gnu.tar.gz",
        _ => bail!("no uv build for this platform"),
    };
    let name = format!("uv-{target}");
    let base = "https://github.com/astral-sh/uv/releases/latest/download";
    let sha_line = http::get_string(&format!("{base}/{name}.sha256"))?;
    let sha = sha_line.split_whitespace().next().context("empty uv checksum")?;
    let archive = paths.downloads().join(&name);
    http::download(&format!("{base}/{name}"), &archive, Some(sha), "uv", rep)?;
    fs::create_dir_all(paths.uv_dir())?;
    extract_named(&archive, &paths.uv_dir(), |f| f == exe("uv") || f == exe("uvx"))?;
    fs::remove_file(&archive).ok();
    if !own.exists() {
        bail!("the uv archive had no {}", exe("uv"));
    }
    rep.info(format!("uv: installed to {}", paths.uv_dir().display()));
    Ok(own)
}

/// `uv sync` in the engine folder: the `.venv` that `basalt serve` uses, with the packages its `uv.lock` pins.
pub fn ensure_venv(paths: &Paths, engine: &Path, rep: &Reporter) -> Result<()> {
    if engine.join(".venv").join(if cfg!(windows) { "Scripts/python.exe" } else { "bin/python" }).exists() {
        rep.info(format!("Python environment: present"));
        return Ok(());
    }
    if !engine.join("pyproject.toml").exists() {
        bail!("{} has no pyproject.toml; the release layout changed, update lavalight", engine.display());
    }
    let uv = ensure_uv(paths, rep)?;
    rep.info(format!("Python environment: uv sync (downloads Python 3.12 and the server's packages once)"));
    let mut cmd = Command::new(&uv);
    cmd.args(["sync", "--frozen", "--no-dev"]).current_dir(engine).env("NO_COLOR", "1");
    let status = crate::proc::run_logged(cmd, rep).with_context(|| format!("running {}", uv.display()))?;
    if !status.success() {
        bail!("uv sync failed ({status})");
    }
    Ok(())
}

// ---------------------------------------------------------------- FFmpeg (video input, opt-in)

/// Shared FFmpeg libraries for video input. Windows: BtbN's LGPL shared build (FFmpeg 9 or the newest Basalt takes).
/// Linux: the distribution's packages, which lavalight only names.
pub fn ensure_ffmpeg(paths: &Paths, rep: &Reporter) -> Result<()> {
    if !cfg!(windows) {
        rep.info(format!("FFmpeg: install your distribution's libavformat (e.g. `sudo apt install libavformat62`); Basalt finds it"));
        return Ok(());
    }
    if let Some(d) = ffmpeg_dir(paths) {
        rep.info(format!("FFmpeg: found ({})", d.display()));
        return Ok(());
    }
    let rel = http::get_json("https://api.github.com/repos/BtbN/FFmpeg-Builds/releases/latest")?;
    let arch = if cfg!(target_arch = "aarch64") { "winarm64" } else { "win64" };
    let assets = rel["assets"].as_array().context("no assets in the FFmpeg release")?;
    // Prefer the newest numbered release Basalt supports (6 to 9) over `master`.
    let mut pick = None;
    for major in (6..=9).rev() {
        let want = format!("ffmpeg-n{major}.");
        if let Some(a) = assets.iter().find(|a| {
            let n = a["name"].as_str().unwrap_or("");
            n.starts_with(&want) && n.contains(&format!("{arch}-lgpl-shared")) && n.ends_with(".zip")
        }) {
            pick = Some(a);
            break;
        }
    }
    let asset = pick.context("no FFmpeg 6-9 LGPL shared build in BtbN's latest release")?;
    let name = asset["name"].as_str().unwrap();
    let url = asset["browser_download_url"].as_str().context("asset without url")?;
    let sums = assets
        .iter()
        .find(|a| a["name"] == "checksums.sha256")
        .and_then(|a| a["browser_download_url"].as_str())
        .map(http::get_string)
        .transpose()?
        .unwrap_or_default();
    let sha = sums
        .lines()
        .find(|l| l.ends_with(name))
        .and_then(|l| l.split_whitespace().next())
        .context("BtbN's checksums.sha256 does not list the archive")?
        .to_string();
    let archive = paths.downloads().join(name);
    http::download(url, &archive, Some(&sha), "FFmpeg", rep)?;
    fs::create_dir_all(paths.ffmpeg())?;
    extract_named(&archive, &paths.ffmpeg(), |f| f.ends_with(".dll"))?;
    fs::remove_file(&archive).ok();
    if !has_avformat(&paths.ffmpeg()) {
        bail!("the FFmpeg archive had no avformat DLL");
    }
    rep.info(format!("FFmpeg: installed to {}", paths.ffmpeg().display()));
    Ok(())
}

/// A folder with FFmpeg's shared libraries for Basalt to put on PATH: lavalight's own, a PATH directory, or a
/// WinGet `Gyan.FFmpeg.Shared` install. On Linux the system loader finds them; this returns lavalight's folder or
/// `(system)`.
pub fn ffmpeg_dir(paths: &Paths) -> Option<PathBuf> {
    if has_avformat(&paths.ffmpeg()) {
        return Some(paths.ffmpeg());
    }
    if !cfg!(windows) {
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "ldconfig -p | grep -q 'libavformat.so.6[0-3]'"]);
        return matches!(crate::proc::output(cmd), Ok((true, _))).then(|| PathBuf::from("(system)"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        if let Some(d) = std::env::split_paths(&path).find(|d| has_avformat(d)) {
            return Some(d);
        }
    }
    let winget = dirs::data_local_dir()?.join("Microsoft/WinGet/Packages");
    for pkg in fs::read_dir(winget).ok()?.flatten() {
        if !pkg.file_name().to_string_lossy().starts_with("Gyan.FFmpeg.Shared") {
            continue;
        }
        for sub in fs::read_dir(pkg.path()).ok()?.flatten() {
            let bin = sub.path().join("bin");
            if has_avformat(&bin) {
                return Some(bin);
            }
        }
    }
    None
}

pub fn has_ffmpeg(paths: &Paths) -> bool {
    ffmpeg_dir(paths).is_some()
}

fn has_avformat(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().starts_with("avformat-")))
        .unwrap_or(false)
}

// ---------------------------------------------------------------- helpers

/// Extract the files whose file name passes `keep`, flattened into `dest`.
fn extract_named(archive: &Path, dest: &Path, keep: impl Fn(&str) -> bool) -> Result<()> {
    let name = archive.to_string_lossy();
    if name.ends_with(".zip") {
        let mut zip = zip::ZipArchive::new(File::open(archive)?)?;
        for i in 0..zip.len() {
            let mut e = zip.by_index(i)?;
            if e.is_dir() {
                continue;
            }
            let Some(f) = e.enclosed_name().and_then(|p| p.file_name().map(|s| s.to_string_lossy().into_owned())) else {
                continue;
            };
            if keep(&f) {
                let mut out = File::create(dest.join(&f))?;
                std::io::copy(&mut e, &mut out)?;
            }
        }
    } else {
        let mut buf = Vec::new();
        flate2::read::GzDecoder::new(File::open(archive)?).read_to_end(&mut buf)?;
        let mut tar = tar::Archive::new(&buf[..]);
        for e in tar.entries()? {
            let mut e = e?;
            let p = e.path()?.into_owned();
            let Some(f) = p.file_name().map(|s| s.to_string_lossy().into_owned()) else { continue };
            if keep(&f) {
                e.unpack(dest.join(&f))?;
            }
        }
    }
    Ok(())
}
