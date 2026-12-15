//! The Basalt v2 config lavalight writes (`config.json`), the options each model takes, and defaults chosen from the
//! machine. Option lists follow Basalt's docs/configuration/index.md; `basalt config check` has the last word.

use crate::doctor::Report;
use crate::paths::{exe, Paths};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::process::Command;

/// What the desktop app's settings page edits. Maps one-to-one onto a single-model Basalt config.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    /// Path to the `.basalt` file.
    pub model: String,
    /// The name the API reports, e.g. `qwen4`.
    pub alias: String,
    pub kv: Option<String>,
    pub max_context: u64,
    pub ple_io: Option<String>,
    pub vision: Option<String>,
    /// Seconds idle before the model leaves VRAM.
    pub idle_unload: Option<u64>,
    pub gpu: Option<String>,
    pub host: String,
    pub port: u16,
}

/// The choices a model offers.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Caps {
    pub family: &'static str,
    pub kv: Vec<&'static str>,
    pub kv_default: &'static str,
    /// Has an n-gram table, so `ple-io` applies.
    pub ngram: bool,
    pub vision: bool,
    pub max_context: u64,
}

/// Options by model family, from the model file name.
pub fn caps(model_file: &str, catalog: &[crate::models::Model]) -> Caps {
    let n = model_file.to_lowercase();
    let (family, kv, kv_default, ngram): (&str, &[&str], &str, bool) = if n.contains("flash-next") {
        ("Qwen3.8 Flash-Next", &["fp16", "int8", "nvfp4"], "fp16", false)
    } else if n.contains("qwen4") {
        ("Qwen4-35B-A3B", &["fp16", "int8", "nvfp4"], "fp16", true)
    } else if n.contains("deepseek") {
        ("DeepSeek", &["fp8", "fp16"], "fp8", true)
    } else if n.contains("qwen3.8-27b") {
        ("Qwen3.8-27B", &["fp16", "int8", "nvfp4"], "fp16", false)
    } else if n.contains("qwen3.6") {
        ("Qwen3.6-35B-A3B", &["fp16", "int8", "nvfp4"], "fp16", false)
    } else if n.contains("hy4") {
        ("Hy4-flash", &["fp16", "fp8", "f32"], "fp16", true)
    } else if n.contains("inkling") {
        ("Inkling 2 Mini", &["fp16", "fp8", "int8", "nvfp4"], "fp16", false)
    } else if n.contains("ernie") {
        ("ERNIE 5.5 Flash", &["fp8", "fp16"], "fp8", false)
    } else if n.contains("gemma") {
        ("Gemma 4", &["fp16", "fp8"], "fp16", false)
    } else {
        ("Unknown model", &[], "", false)
    };
    let entry = catalog.iter().filter(|m| n.starts_with(&m.id.to_lowercase())).max_by_key(|m| m.id.len());
    Caps {
        family,
        kv: kv.to_vec(),
        kv_default,
        ngram,
        vision: entry.map(|m| m.input.iter().any(|i| i == "image")).unwrap_or(false),
        max_context: entry.map(|m| m.max_context).unwrap_or(262_144),
    }
}

/// A short API name from the file name: `Qwen4-35B-A3B-NVFP4.basalt` -> `qwen4-35b-a3b`.
pub fn alias_for(model_file: &str) -> String {
    let stem = model_file.trim_end_matches(".basalt");
    let cut = ["-NVFP4", "-MXFP8", "-FP8", "-Q8", "-BF16"].iter().filter_map(|s| stem.find(s)).min().unwrap_or(stem.len());
    stem[..cut].to_lowercase()
}

/// Defaults for this machine. Measured on an RTX 5080 16 GB with 62 GiB RAM: Qwen4 at int8 KV and 262K context
/// keeps full decode speed (the KV pool grows on demand).
pub fn recommend(model_path: &Path, report: &Report, catalog: &[crate::models::Model]) -> Settings {
    let file = model_path.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let c = caps(&file, catalog);
    let kv = if c.kv.contains(&"int8") { Some("int8".to_string()) } else { None };
    let vram_gb = report.gpus.first().map(|g| g.vram_mib as f64 / 1024.0).unwrap_or(0.0);
    let ctx_cap = if vram_gb >= 15.0 { 262_144 } else { 65_536 };
    Settings {
        model: model_path.display().to_string(),
        alias: alias_for(&file),
        kv,
        max_context: c.max_context.min(ctx_cap),
        ple_io: (c.ngram && report.ram_total_gib >= 48.0).then(|| "ram".to_string()),
        vision: c.vision.then(|| "dynamic".to_string()),
        idle_unload: None,
        gpu: Some("0".into()),
        host: "127.0.0.1".into(),
        port: 8080,
    }
}

pub fn to_json(s: &Settings) -> Value {
    let mut entry = json!({ "model": s.model, "alias": s.alias, "max-context": s.max_context });
    let e = entry.as_object_mut().unwrap();
    if let Some(v) = &s.gpu { e.insert("gpu".into(), json!(v)); }
    if let Some(v) = &s.kv { e.insert("kv".into(), json!(v)); }
    if let Some(v) = &s.ple_io { e.insert("ple-io".into(), json!(v)); }
    if let Some(v) = &s.vision { e.insert("vision".into(), json!(v)); }
    if let Some(v) = s.idle_unload { e.insert("idle-unload".into(), json!(v)); }
    json!({
        "version": 2,
        "models": [entry],
        "server": { "host": s.host, "port": s.port, "open": false }
    })
}

/// Drop `//` comments outside strings (Basalt's config allows them).
pub fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let (mut in_str, mut escaped) = (false, false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if escaped { escaped = false } else if c == '\\' { escaped = true } else if c == '"' { in_str = false }
        } else if c == '"' {
            in_str = true;
            out.push(c);
        } else if c == '/' && chars.peek() == Some(&'/') {
            for c2 in chars.by_ref() {
                if c2 == '\n' { out.push('\n'); break; }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn from_json(v: &Value) -> Result<Settings> {
    let m = v["models"].get(0).context("the config has no model")?;
    let s = &v["server"];
    let str_of = |x: &Value| x.as_str().map(str::to_string);
    Ok(Settings {
        model: str_of(&m["model"]).context("the model entry has no file")?,
        alias: str_of(&m["alias"]).unwrap_or_default(),
        kv: str_of(&m["kv"]),
        max_context: m["max-context"].as_u64().unwrap_or(8192),
        ple_io: str_of(&m["ple-io"]),
        vision: str_of(&m["vision"]),
        idle_unload: m["idle-unload"].as_u64(),
        gpu: str_of(&m["gpu"]),
        host: str_of(&s["host"]).unwrap_or_else(|| "127.0.0.1".into()),
        port: s["port"].as_u64().unwrap_or(8080) as u16,
    })
}

pub fn read(paths: &Paths) -> Result<Option<Settings>> {
    let p = paths.config();
    if !p.exists() {
        return Ok(None);
    }
    let text = std::fs::read_to_string(&p)?;
    let v: Value = serde_json::from_str(&strip_comments(&text)).with_context(|| format!("{} is not valid JSON", p.display()))?;
    Ok(Some(from_json(&v)?))
}

pub fn write(paths: &Paths, s: &Settings) -> Result<()> {
    std::fs::create_dir_all(&paths.root)?;
    let tmp = paths.root.join("config.json.new");
    std::fs::write(&tmp, serde_json::to_string_pretty(&to_json(s))? + "\n")?;
    std::fs::rename(&tmp, paths.config())?;
    Ok(())
}

/// `basalt config check` on a settings candidate, before it is saved. Returns (ok, Basalt's message).
pub fn check(paths: &Paths, s: &Settings) -> Result<(bool, String)> {
    let engine = paths.current_engine().context("Basalt is not installed")?;
    let tmp = paths.root.join("config.check.json");
    std::fs::create_dir_all(&paths.root)?;
    std::fs::write(&tmp, serde_json::to_string_pretty(&to_json(s))?)?;
    let mut cmd = Command::new(engine.join(exe("bin/basalt")));
    cmd.args(["config", "check"]).arg(&tmp).current_dir(&engine).env("NO_COLOR", "1");
    let r = crate::proc::output(cmd);
    std::fs::remove_file(&tmp).ok();
    let (ok, text) = r?;
    Ok((ok, text.trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comments_are_stripped_but_not_inside_strings() {
        let t = "{ \"a\": \"http://x\", // note\n \"b\": 1 }";
        let v: Value = serde_json::from_str(&strip_comments(t)).unwrap();
        assert_eq!(v["a"], "http://x");
        assert_eq!(v["b"], 1);
    }

    #[test]
    fn alias_drops_the_format() {
        assert_eq!(alias_for("Qwen4-35B-A3B-NVFP4.basalt"), "qwen4-35b-a3b");
    }

    #[test]
    fn settings_round_trip() {
        let s = Settings {
            model: "m.basalt".into(), alias: "m".into(), kv: Some("int8".into()), max_context: 4096,
            ple_io: Some("ram".into()), vision: None, idle_unload: Some(600), gpu: Some("0".into()),
            host: "127.0.0.1".into(), port: 8081,
        };
        assert_eq!(from_json(&to_json(&s)).unwrap(), s);
    }
}
