//! Point coding agents and chat apps at the local server. Tools with a config file lavalight can safely merge into
//! are set up in one click (a backup is kept); the rest get the exact settings to paste.

use crate::config::Settings;
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Integration {
    pub id: &'static str,
    pub name: &'static str,
    pub blurb: &'static str,
    /// lavalight can write the config itself.
    pub automatic: bool,
    /// Already pointed at this server.
    pub connected: bool,
    /// What to paste, and where.
    pub snippet: String,
    pub snippet_lang: &'static str,
    #[serde(rename = "where")]
    pub where_: String,
}

fn opencode_path() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".config").join("opencode").join("opencode.json"))
}

pub fn list(s: &Settings) -> Vec<Integration> {
    let base = format!("http://127.0.0.1:{}", s.port);
    let v1 = format!("{base}/v1");
    let a = &s.alias;
    let oc_connected = opencode_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .is_some_and(|t| t.contains(&v1) && t.contains("\"basalt\""));
    let ctx = s.max_context;
    vec![
        Integration {
            id: "opencode",
            name: "OpenCode",
            blurb: "Terminal coding agent. Adds a \"Basalt (local)\" provider and keeps your other providers.",
            automatic: true,
            connected: oc_connected,
            snippet: serde_json::to_string_pretty(&opencode_provider(s)).unwrap(),
            snippet_lang: "json",
            where_: "~/.config/opencode/opencode.json → \"provider\"".into(),
        },
        Integration {
            id: "claude-code",
            name: "Claude Code",
            blurb: "Uses Basalt's Anthropic-compatible /v1/messages. Set these before starting claude.",
            automatic: false,
            connected: false,
            snippet: if cfg!(windows) {
                format!("$env:ANTHROPIC_BASE_URL = \"{base}\"\n$env:ANTHROPIC_AUTH_TOKEN = \"local\"\n$env:ANTHROPIC_MODEL = \"{a}\"\n$env:ANTHROPIC_DEFAULT_HAIKU_MODEL = \"{a}\"\nclaude")
            } else {
                format!("export ANTHROPIC_BASE_URL={base}\nexport ANTHROPIC_AUTH_TOKEN=local\nexport ANTHROPIC_MODEL={a}\nexport ANTHROPIC_DEFAULT_HAIKU_MODEL={a}\nclaude")
            },
            snippet_lang: if cfg!(windows) { "powershell" } else { "sh" },
            where_: "your terminal".into(),
        },
        Integration {
            id: "openhands",
            name: "OpenHands",
            blurb: "Autonomous agent. The model name needs the openai/ prefix, or OpenHands reports \"LLM Provider NOT provided\".",
            automatic: false,
            connected: false,
            snippet: format!("Custom model:  openai/{a}\nBase URL:      {v1}\nAPI key:       local"),
            snippet_lang: "text",
            where_: "Settings → LLM → Advanced".into(),
        },
        Integration {
            id: "continue",
            name: "Continue",
            blurb: "VS Code and JetBrains assistant.",
            automatic: false,
            connected: false,
            snippet: format!("models:\n  - name: Basalt {a}\n    provider: openai\n    model: {a}\n    apiBase: {v1}\n    apiKey: local\n    defaultCompletionOptions:\n      contextLength: {ctx}"),
            snippet_lang: "yaml",
            where_: "~/.continue/config.yaml".into(),
        },
        Integration {
            id: "aider",
            name: "Aider",
            blurb: "Pair programming in your terminal.",
            automatic: false,
            connected: false,
            snippet: format!("aider --model openai/{a} --openai-api-base {v1} --openai-api-key local"),
            snippet_lang: "sh",
            where_: "your terminal".into(),
        },
        Integration {
            id: "openwebui",
            name: "Open WebUI / any OpenAI app",
            blurb: "Any app that takes an OpenAI-compatible endpoint.",
            automatic: false,
            connected: false,
            snippet: format!("API base URL:  {v1}\nAPI key:       local\nModel:         {a}"),
            snippet_lang: "text",
            where_: "the app's connection settings".into(),
        },
        Integration {
            id: "python",
            name: "Python (openai SDK)",
            blurb: "From your own code.",
            automatic: false,
            connected: false,
            snippet: format!("from openai import OpenAI\n\nclient = OpenAI(base_url=\"{v1}\", api_key=\"local\")\nr = client.chat.completions.create(\n    model=\"{a}\",\n    messages=[{{\"role\": \"user\", \"content\": \"Hello!\"}}],\n)\nprint(r.choices[0].message.content)"),
            snippet_lang: "python",
            where_: "your project".into(),
        },
    ]
}

fn opencode_provider(s: &Settings) -> Value {
    let mut input = vec!["text"];
    if s.vision.as_deref().is_some_and(|v| v != "off") {
        input.push("image");
    }
    json!({
        "basalt": {
            "npm": "@ai-sdk/openai-compatible",
            "name": "Basalt (local)",
            "options": { "baseURL": format!("http://127.0.0.1:{}/v1", s.port), "apiKey": "local" },
            "models": {
                s.alias.clone(): {
                    "name": format!("{} (Basalt)", s.alias),
                    "tool_call": true,
                    "reasoning": true,
                    "modalities": { "input": input, "output": ["text"] },
                    "limit": { "context": s.max_context, "output": 32768 }
                }
            }
        }
    })
}

/// Write the tool's config. Returns a description of what changed.
pub fn apply(id: &str, s: &Settings, make_default: bool) -> Result<String> {
    match id {
        "opencode" => {
            let path = opencode_path().context("no home folder")?;
            let mut v: Value = if path.exists() {
                let text = std::fs::read_to_string(&path)?;
                let backup = path.with_extension("json.lavalight-backup");
                if !backup.exists() {
                    std::fs::copy(&path, &backup)?;
                }
                serde_json::from_str(&crate::config::strip_comments(&text))
                    .with_context(|| format!("{} is not valid JSON", path.display()))?
            } else {
                json!({ "$schema": "https://opencode.ai/config.json" })
            };
            let obj = v.as_object_mut().context("opencode.json is not an object")?;
            let providers = obj.entry("provider").or_insert_with(|| json!({}));
            let p = providers.as_object_mut().context("\"provider\" is not an object")?;
            p.insert("basalt".into(), opencode_provider(s)["basalt"].clone());
            if make_default {
                obj.insert("model".into(), json!(format!("basalt/{}", s.alias)));
            }
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(&path, serde_json::to_string_pretty(&v)? + "\n")?;
            Ok(format!("OpenCode: provider \"basalt\" written to {}", path.display()))
        }
        other => anyhow::bail!("{other} is set up by pasting its settings"),
    }
}
