//! Talk to the running server: streamed chat for the playground, and a decode-speed benchmark.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    /// OpenAI-style messages; content may be a string or a parts array (text and image_url).
    pub messages: Vec<Value>,
    pub temperature: Option<f64>,
    pub max_tokens: Option<u32>,
    /// `none`, `low`, `medium`, `high`; None leaves the model's default.
    pub reasoning_effort: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Delta {
    Content { text: String },
    Reasoning { text: String },
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stats {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// Time to first token.
    pub ttft_ms: u64,
    pub total_ms: u64,
    /// Decode speed: completion tokens after the first, over the time after the first.
    pub tok_per_s: f64,
    pub stopped: bool,
    pub finish_reason: Option<String>,
}

/// Stream a chat completion from the server on `port`. `on_delta` gets text as it arrives; set `cancel` to stop.
pub fn stream(port: u16, model: &str, req: &Request, cancel: &AtomicBool, mut on_delta: impl FnMut(Delta)) -> Result<Stats> {
    let mut body = json!({
        "model": model,
        "messages": req.messages,
        "stream": true,
        "stream_options": { "include_usage": true },
    });
    if let Some(t) = req.temperature { body["temperature"] = json!(t); }
    if let Some(m) = req.max_tokens { body["max_tokens"] = json!(m); }
    if let Some(r) = &req.reasoning_effort { body["reasoning_effort"] = json!(r); }

    let t0 = Instant::now();
    let mut resp = crate::http::local_agent(Duration::from_secs(3600))
        .post(&format!("http://127.0.0.1:{port}/v1/chat/completions"))
        .send_json(&body)
        .context("the server did not answer: is it running?")?;
    if !resp.status().is_success() {
        let text = resp.body_mut().read_to_string().unwrap_or_default();
        bail!("server error {}: {}", resp.status(), text.trim());
    }
    let reader = BufReader::new(resp.body_mut().with_config().limit(u64::MAX).reader());

    let mut stats = Stats::default();
    let mut first: Option<Instant> = None;
    let mut chunks = 0u64;
    for line in reader.lines() {
        if cancel.load(Ordering::Relaxed) {
            stats.stopped = true;
            break;
        }
        let line = line?;
        let Some(data) = line.strip_prefix("data:").map(str::trim) else { continue };
        if data == "[DONE]" {
            break;
        }
        let Ok(v) = serde_json::from_str::<Value>(data) else { continue };
        if let Some(u) = v.get("usage").filter(|u| !u.is_null()) {
            stats.prompt_tokens = u["prompt_tokens"].as_u64().unwrap_or(0);
            stats.completion_tokens = u["completion_tokens"].as_u64().unwrap_or(0);
        }
        let choice = &v["choices"][0];
        if let Some(f) = choice["finish_reason"].as_str() {
            stats.finish_reason = Some(f.to_string());
        }
        let d = &choice["delta"];
        let reasoning = d["reasoning_content"].as_str().or(d["reasoning"].as_str()).unwrap_or("");
        let content = d["content"].as_str().unwrap_or("");
        if reasoning.is_empty() && content.is_empty() {
            continue;
        }
        first.get_or_insert_with(Instant::now);
        chunks += 1;
        if !reasoning.is_empty() {
            on_delta(Delta::Reasoning { text: reasoning.to_string() });
        }
        if !content.is_empty() {
            on_delta(Delta::Content { text: content.to_string() });
        }
    }
    let end = Instant::now();
    if stats.completion_tokens == 0 {
        stats.completion_tokens = chunks;
    }
    stats.total_ms = (end - t0).as_millis() as u64;
    if let Some(f) = first {
        stats.ttft_ms = (f - t0).as_millis() as u64;
        let decode = (end - f).as_secs_f64();
        if decode > 0.0 && stats.completion_tokens > 1 {
            stats.tok_per_s = (stats.completion_tokens - 1) as f64 / decode;
        }
    }
    Ok(stats)
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BenchResult {
    pub name: String,
    pub tok_per_s: f64,
    pub ttft_ms: u64,
    pub tokens: u64,
}

/// Three short greedy generations (code, prose, conversation), as in the speed numbers people compare.
pub fn bench(port: u16, model: &str, cancel: &AtomicBool) -> Result<Vec<BenchResult>> {
    let prompts = [
        ("Code", "Write a Python function that parses an ISO-8601 date string without using datetime, with tests."),
        ("Prose", "Write a short story, about 300 words, about a lighthouse keeper who finds a message in a bottle."),
        ("Chat", "I'm planning a weekend trip to the mountains. What should I pack, and how should I plan each day?"),
    ];
    let mut out = vec![];
    for (name, p) in prompts {
        let req = Request {
            messages: vec![json!({ "role": "user", "content": p })],
            temperature: Some(0.0),
            max_tokens: Some(400),
            reasoning_effort: Some("none".into()),
        };
        let s = stream(port, model, &req, cancel, |_| {})?;
        if s.stopped {
            break;
        }
        out.push(BenchResult { name: name.into(), tok_per_s: s.tok_per_s, ttft_ms: s.ttft_ms, tokens: s.completion_tokens });
    }
    Ok(out)
}
