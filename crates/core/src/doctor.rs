//! Machine checks. Each check has a status, a one-line result and, when it fails, the fix.

use crate::paths::{exe, Paths};
use serde::Serialize;
use std::path::PathBuf;
use std::process::Command;

pub const MIN_DRIVER: u32 = 580;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Gpu {
    pub index: u32,
    pub name: String,
    pub compute_cap: String,
    pub driver: String,
    pub vram_mib: u64,
    pub free_mib: u64,
    pub used_mib: u64,
    pub util_pct: u32,
}

impl Gpu {
    pub fn is_blackwell(&self) -> bool {
        matches!(self.compute_cap.as_str(), "12.0" | "12.1")
    }
    pub fn driver_major(&self) -> u32 {
        self.driver.split('.').next().and_then(|s| s.parse().ok()).unwrap_or(0)
    }
}

pub fn gpus() -> Vec<Gpu> {
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=index,name,compute_cap,driver_version,memory.total,memory.free,memory.used,utilization.gpu",
        "--format=csv,noheader,nounits",
    ]);
    let Ok((true, out)) = crate::proc::output(cmd) else { return vec![] };
    out.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            (f.len() == 8).then(|| Gpu {
                index: f[0].parse().unwrap_or(0),
                name: f[1].to_string(),
                compute_cap: f[2].to_string(),
                driver: f[3].to_string(),
                vram_mib: f[4].parse().unwrap_or(0),
                free_mib: f[5].parse().unwrap_or(0),
                used_mib: f[6].parse().unwrap_or(0),
                util_pct: f[7].parse().unwrap_or(0),
            })
        })
        .collect()
}

/// (total, available) system RAM in GiB.
pub fn ram_gib() -> (f64, f64) {
    let Ok(mut sys) = sysinfo::System::new() else { return (0.0, 0.0) };
    sys.refresh_memory();
    let g = |b: u64| b as f64 / (1u64 << 30) as f64;
    (g(sys.total_memory()), g(sys.available_memory()))
}

pub fn free_disk_gib(path: &std::path::Path) -> Option<f64> {
    let disks = sysinfo::Disks::new_with_refreshed_list().ok()?;
    let target = path.ancestors().find(|p| p.exists())?.to_path_buf();
    disks
        .iter()
        .filter(|d| target.starts_with(d.mount_point()))
        .max_by_key(|d| d.mount_point().as_os_str().len())
        .map(|d| d.available_space() as f64 / (1u64 << 30) as f64)
}

/// The folder holding cuBLAS 13, if any: lavalight's own copy, the CUDA toolkit, or PATH.
pub fn find_cublas(paths: &Paths) -> Option<PathBuf> {
    if !cfg!(windows) {
        if paths.cublas().join("libcublas.so.13").exists() {
            return Some(paths.cublas());
        }
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "ldconfig -p | grep -q libcublas.so.13"]);
        return matches!(crate::proc::output(cmd), Ok((true, _))).then(|| PathBuf::from("(system)"));
    }
    let mut dirs = vec![paths.cublas()];
    if let Some(cuda) = std::env::var_os("CUDA_PATH") {
        let cuda = PathBuf::from(cuda);
        dirs.push(cuda.join("bin").join("x64"));
        dirs.push(cuda.join("bin"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path));
    }
    dirs.into_iter().find(|d| d.join("cublas64_13.dll").exists() && d.join("cublasLt64_13.dll").exists())
}

pub fn find_on_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(exe(name))).find(|p| p.exists())
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    Ok,
    Note,
    Fail,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// Stable id: gpu, driver, ram, disk, cublas, engine, model, uv, ffmpeg.
    pub id: String,
    pub title: String,
    pub status: Status,
    pub detail: String,
    pub fix: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub checks: Vec<Check>,
    pub gpus: Vec<Gpu>,
    pub ram_total_gib: f64,
    pub ram_avail_gib: f64,
    pub disk_free_gib: Option<f64>,
}

impl Report {
    pub fn problems(&self) -> usize {
        self.checks.iter().filter(|c| c.status == Status::Fail).count()
    }
}

fn check(id: &str, title: &str, status: Status, detail: impl Into<String>, fix: Option<&str>) -> Check {
    Check { id: id.into(), title: title.into(), status, detail: detail.into(), fix: fix.map(str::to_string) }
}

pub fn run(paths: &Paths) -> Report {
    use Status::*;
    let mut checks = Vec::new();

    let gpus = gpus();
    if gpus.is_empty() {
        checks.push(check(
            "gpu",
            "GPU",
            Fail,
            "no NVIDIA GPU found (nvidia-smi did not answer)",
            Some("Install the NVIDIA driver (R580 or newer) for a Blackwell GPU: GeForce RTX 50, RTX PRO 6000 or DGX Spark."),
        ));
    }
    for g in &gpus {
        let detail = format!("{} · compute {} · {:.1} GB", g.name, g.compute_cap, g.vram_mib as f64 / 1024.0);
        checks.push(if g.is_blackwell() {
            check("gpu", &format!("GPU {}", g.index), Ok, detail, None)
        } else {
            check(
                "gpu",
                &format!("GPU {}", g.index),
                Fail,
                detail,
                Some("Basalt runs only on Blackwell GPUs (compute 12.0 or 12.1): RTX 50 series, RTX PRO 6000, DGX Spark."),
            )
        });
    }
    if let Some(g) = gpus.first() {
        checks.push(if g.driver_major() >= MIN_DRIVER {
            check("driver", "NVIDIA driver", Ok, g.driver.clone(), None)
        } else {
            check("driver", "NVIDIA driver", Fail, format!("{} is too old", g.driver), Some("Update to R580 or newer from nvidia.com."))
        });
    }

    let (ram_total, ram_avail) = ram_gib();
    let detail = format!("{ram_total:.0} GiB ({ram_avail:.0} GiB available)");
    checks.push(if ram_total >= 30.0 {
        check("ram", "Memory", Ok, detail, None)
    } else {
        check("ram", "Memory", Note, detail, Some("Mixture-of-experts models keep experts in RAM: 32 GiB or more is recommended."))
    });

    let disk = free_disk_gib(&paths.root);
    checks.push(match disk {
        Some(free) if free >= 60.0 => check("disk", "Disk", Ok, format!("{free:.0} GiB free"), None),
        Some(free) => check("disk", "Disk", Note, format!("{free:.0} GiB free"), Some("A model pack is 20 to 40 GB.")),
        None => check("disk", "Disk", Note, "could not read free space", None),
    });

    checks.push(match find_cublas(paths) {
        Some(d) => check("cublas", "cuBLAS 13", Ok, d.display().to_string(), None),
        None => check("cublas", "cuBLAS 13", Fail, "not found", Some("Install sets it up from NVIDIA's cuBLAS package.")),
    });

    checks.push(match paths.current_engine() {
        Some(_) => check("engine", "Basalt", Ok, format!("v{}", paths.current_version().unwrap_or_default()), None),
        None => check("engine", "Basalt", Fail, "not installed", Some("Run the installer.")),
    });

    let models = crate::models::installed(paths);
    let configured = crate::config::read(paths).ok().flatten().map(|s| PathBuf::from(s.model));
    checks.push(match &configured {
        Some(m) if m.exists() => check(
            "model",
            "Model",
            Ok,
            m.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
            None,
        ),
        Some(m) => check("model", "Model", Fail, format!("{} is missing", m.display()), Some("Download it again or pick another model.")),
        None if !models.is_empty() => {
            check("model", "Model", Fail, format!("{} downloaded, none selected", models.len()), Some("Pick a model to serve."))
        }
        None => check("model", "Model", Fail, "none downloaded", Some("Pick a model to download.")),
    });

    checks.push(match (find_on_path("uv"), paths.uv_dir().join(exe("uv")).exists()) {
        (Some(p), _) => check("uv", "uv", Ok, p.display().to_string(), None),
        (None, true) => check("uv", "uv", Ok, "lavalight's own copy", None),
        (None, false) => check("uv", "uv", Note, "installed when needed", None),
    });

    let ff = crate::runtime::has_ffmpeg(paths);
    checks.push(check(
        "ffmpeg",
        "Video input",
        if ff { Ok } else { Note },
        if ff { "FFmpeg found" } else { "off (no FFmpeg)" },
        (!ff).then_some("Optional: install FFmpeg to send videos to the model."),
    ));

    Report { checks, gpus, ram_total_gib: ram_total, ram_avail_gib: ram_avail, disk_free_gib: disk }
}
