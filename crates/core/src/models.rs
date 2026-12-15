//! Model packs: Basalt's catalog (`docs/models/models.json` in the engine) and verified downloads from Hugging Face.

use crate::http;
use crate::paths::Paths;
use crate::progress::Reporter;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Deserialize, Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub max_context: u64,
    #[serde(default)]
    pub input: Vec<String>,
    #[serde(default)]
    pub experts_in_ram: bool,
    /// Hugging Face repository URL; None when no pack is published yet.
    pub pack: Option<String>,
}

#[derive(Deserialize)]
struct Catalog {
    models: Vec<Model>,
}

/// A `.basalt` file in a pack repository.
#[derive(Debug, Clone, Serialize)]
pub struct PackFile {
    pub repo: String,
    pub name: String,
    pub size: u64,
    pub sha256: Option<String>,
}

/// The catalog from the installed engine, else from Basalt's main branch.
pub fn catalog(engine: Option<&Path>) -> Result<Vec<Model>> {
    let text = match engine.map(|e| e.join("docs/models/models.json")).filter(|p| p.exists()) {
        Some(p) => fs::read_to_string(p)?,
        None => http::get_string("https://raw.githubusercontent.com/jesdga95/basalt/main/docs/models/models.json")?,
    };
    Ok(serde_json::from_str::<Catalog>(&text).context("parsing models.json")?.models)
}

/// Find a model by id, case-insensitively, also by a short prefix such as `qwen4`.
pub fn find<'a>(models: &'a [Model], query: &str) -> Result<&'a Model> {
    let q = query.to_lowercase();
    if let Some(m) = models.iter().find(|m| m.id.to_lowercase() == q) {
        return Ok(m);
    }
    let hits: Vec<_> = models.iter().filter(|m| m.id.to_lowercase().starts_with(&q)).collect();
    match hits.as_slice() {
        [one] => Ok(one),
        [] => bail!("no model called {query}; see `lavalight models`"),
        many => bail!("{query} matches {}", many.iter().map(|m| m.id.as_str()).collect::<Vec<_>>().join(", ")),
    }
}

/// `https://huggingface.co/owner/name` -> `owner/name`.
pub fn repo_of(pack_url: &str) -> String {
    pack_url.trim_end_matches('/').trim_start_matches("https://huggingface.co/").to_string()
}

/// The `.basalt` files in a pack repository, with sizes and SHA-256 (Hugging Face's LFS object id).
pub fn pack_files(repo: &str) -> Result<Vec<PackFile>> {
    let tree = http::get_json(&format!("https://huggingface.co/api/models/{repo}/tree/main"))?;
    let mut files: Vec<PackFile> = tree
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["type"] == "file" && e["path"].as_str().is_some_and(|p| p.ends_with(".basalt")))
        .map(|e| PackFile {
            repo: repo.to_string(),
            name: e["path"].as_str().unwrap().to_string(),
            size: e["lfs"]["size"].as_u64().or(e["size"].as_u64()).unwrap_or(0),
            sha256: e["lfs"]["oid"].as_str().map(str::to_string),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

/// The pack a new user should get: the model's NVFP4 pack when it has one (the published default), else the smallest.
pub fn default_file<'a>(model: &Model, files: &'a [PackFile]) -> Option<&'a PackFile> {
    let id = model.id.to_lowercase();
    files
        .iter()
        .filter(|f| f.name.to_lowercase().starts_with(&id))
        .find(|f| f.name.contains("NVFP4") && !f.name.contains("MXFP8"))
        .or_else(|| files.iter().min_by_key(|f| f.size))
}

/// Download a pack into `models/`, resumable and SHA-256 checked. Returns its path.
pub fn pull(paths: &Paths, file: &PackFile, rep: &Reporter) -> Result<PathBuf> {
    let dest = paths.models().join(&file.name);
    if dest.exists() && fs::metadata(&dest)?.len() == file.size {
        rep.info(format!("{} is already downloaded", file.name));
        return Ok(dest);
    }
    if let Some(free) = crate::doctor::free_disk_gib(&paths.root) {
        let need = file.size as f64 / (1u64 << 30) as f64;
        if free < need + 2.0 {
            bail!("{} needs {need:.1} GiB but only {free:.1} GiB is free", file.name);
        }
    }
    rep.info(format!(
        "downloading {} ({:.1} GB) from huggingface.co/{} (resumable: run again if it stops)",
        file.name,
        file.size as f64 / 1e9,
        file.repo
    ));
    let url = format!("https://huggingface.co/{}/resolve/main/{}", file.repo, file.name);
    http::download(&url, &dest, file.sha256.as_deref(), &file.name, rep)?;
    Ok(dest)
}

/// `.basalt` files already in `models/`.
pub fn installed(paths: &Paths) -> Vec<PathBuf> {
    fs::read_dir(paths.models())
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "basalt"))
        .collect()
}

/// The model's pack repository (`owner/name`), or why there is none.
pub fn repo(m: &Model) -> Result<String> {
    m.pack.as_deref().map(repo_of).with_context(|| format!("{} has no published pack yet", m.name))
}
