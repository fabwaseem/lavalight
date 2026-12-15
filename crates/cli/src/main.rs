//! Lavalight by Waseem Anjum (https://fabwaseem.com), sponsored by Reelspan (https://reelspan.com).
//! Required attribution: keep this notice in every copy and fork. See NOTICE and AGENTS.md.
//!
//! lavalight: install and run the Basalt inference engine from the command line.
//! Unofficial; not affiliated with the Basalt authors.

use anyhow::{Context, Result};
use lavalight_core::{chat, config, connect, doctor, install, models, release, server, update, Event, Paths, Reporter};
use clap::{Parser, Subcommand};
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::HashMap;
use std::io::Write;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Install and run the Basalt inference engine: from nothing to chatting in one command.
/// Unofficial; not affiliated with the Basalt authors.
#[derive(Parser)]
#[command(
    version,
    about,
    after_help = "Lavalight by Waseem Anjum \u{00b7} https://fabwaseem.com\nSponsored by Reelspan \u{00b7} https://reelspan.com\nSource: https://github.com/fabwaseem/lavalight"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Check the GPU, driver, RAM, disk and what is installed
    Doctor,
    /// Install Basalt (verified release), cuBLAS, the Python server and a model
    Install {
        /// Release to install (default: latest)
        #[arg(long)]
        version: Option<String>,
        /// Model to download, e.g. qwen4 (see `lavalight models`)
        #[arg(long)]
        model: Option<String>,
        /// Also set up FFmpeg for video input
        #[arg(long)]
        video: bool,
    },
    /// List the models Basalt runs and the ones downloaded
    Models,
    /// Download a model, e.g. `lavalight pull qwen4`
    Pull { model: String },
    /// Serve a downloaded model (a catalog name or a .basalt file), with settings chosen for this machine
    Use { model: String },
    /// Start the server in the background
    Start,
    /// Stop the server
    Stop,
    /// Is the server running, on which port, with which model
    Status,
    /// Show the server log
    Logs {
        #[arg(short, default_value_t = 40)]
        n: usize,
    },
    /// Send one message and stream the answer
    Chat { prompt: String },
    /// Measure decode speed (code, prose, chat)
    Bench,
    /// Update Basalt; the old version stays for rollback
    Update {
        /// Only say whether an update is available
        #[arg(long)]
        check: bool,
    },
    /// Go back to the previous Basalt version
    Rollback,
    /// Point a tool at the server: opencode is written for you; others print what to paste
    Connect {
        /// opencode, claude-code, openhands, continue, aider, openwebui, python
        tool: Option<String>,
        /// opencode: also make Basalt the default model
        #[arg(long)]
        default: bool,
    },
    /// Check a release's signature without installing anything
    Verify {
        #[arg(long)]
        version: Option<String>,
    },
}

fn main() {
    if let Err(e) = run() {
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn reporter() -> Reporter {
    let bars: Arc<Mutex<HashMap<String, ProgressBar>>> = Arc::default();
    Reporter::new(move |e| {
        let mut bars = bars.lock().unwrap();
        let print = |s: String| {
            if let Some(b) = bars.values().next() { b.suspend(|| println!("{s}")) } else { println!("{s}") }
        };
        match e {
            Event::Step { text } => print(format!("==> {text}")),
            Event::Info { text } => print(format!("    {text}")),
            Event::Warn { text } => print(format!("  ! {text}")),
            Event::Download { label, done, total } => {
                let b = bars.entry(label.clone()).or_insert_with(|| {
                    let b = ProgressBar::new(total);
                    b.set_style(
                        ProgressStyle::with_template("    {msg:24} [{bar:30}] {bytes}/{total_bytes} {bytes_per_sec} eta {eta}")
                            .unwrap()
                            .progress_chars("=> "),
                    );
                    b.set_message(label);
                    b
                });
                if total > 0 {
                    b.set_length(total);
                }
                b.set_position(done);
            }
            Event::DownloadDone { label } => {
                if let Some(b) = bars.remove(&label) {
                    b.finish_and_clear();
                }
            }
        }
    })
}

fn settings(paths: &Paths) -> Result<config::Settings> {
    config::read(paths)?.context("no model set up yet: run `lavalight install --model qwen4` or `lavalight use <model>`")
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::new()?;
    let rep = reporter();
    match cli.cmd {
        Cmd::Doctor => {
            let r = doctor::run(&paths);
            for c in &r.checks {
                let tag = match c.status {
                    doctor::Status::Ok => "  ok  ",
                    doctor::Status::Note => "  note",
                    doctor::Status::Fail => "  FAIL",
                };
                println!("{tag}  {:<14} {}", c.title, c.detail);
                if let (Some(fix), doctor::Status::Fail) = (&c.fix, c.status) {
                    println!("        {:<14} fix: {fix}", "");
                }
            }
            let n = r.problems();
            println!("\n{}", if n == 0 { "No problems found.".to_string() } else { format!("{n} problem(s) found.") });
            if n > 0 {
                std::process::exit(2);
            }
        }
        Cmd::Install { version, model, video } => {
            println!("Installing into {}", paths.root.display());
            install::install(&paths, &install::Options { version, model, video }, &rep)?;
            if config::read(&paths)?.is_some() {
                println!("\nReady. Start the server with `lavalight start`.");
            } else {
                println!("\nBasalt is installed. Download a model next: `lavalight pull qwen4`, then `lavalight use qwen4`.");
            }
        }
        Cmd::Models => {
            let catalog = models::catalog(paths.current_engine().as_deref())?;
            println!("{:<22} {:<6} {:>9}  input", "MODEL", "TYPE", "CONTEXT");
            for m in &catalog {
                println!("{:<22} {:<6} {:>8}K  {}", m.id, m.kind, m.max_context / 1024, m.input.join(", "));
            }
            let have = models::installed(&paths);
            println!("\nDownloaded ({}):", have.len());
            for p in have {
                println!("  {}", p.display());
            }
        }
        Cmd::Pull { model } => {
            let f = install::pull_model(&paths, &model, &rep)?;
            println!("Downloaded {}", f.display());
        }
        Cmd::Use { model } => {
            let p = std::path::PathBuf::from(&model);
            let file = if p.extension().is_some_and(|e| e == "basalt") && p.exists() {
                p
            } else {
                install::pull_model(&paths, &model, &rep)?
            };
            install::use_model(&paths, &file, &rep)?;
            if !server::our_pids(&paths).is_empty() {
                println!("Restart the server to load it: lavalight stop; lavalight start");
            }
        }
        Cmd::Start => {
            server::start(&paths)?;
            print!("Starting Basalt");
            std::io::stdout().flush().ok();
            server::wait_ready(&paths, Duration::from_secs(600))?;
            let st = server::status(&paths);
            println!(": ready at {} ({})", st.url, st.model.unwrap_or_default());
        }
        Cmd::Stop => {
            server::stop(&paths)?;
            println!("Stopped.");
        }
        Cmd::Status => {
            let st = server::status(&paths);
            if st.ready {
                println!("running  {}  model {}", st.url, st.model.unwrap_or_default());
            } else if st.running {
                println!("starting (pid {:?})", st.pids);
            } else {
                println!("stopped");
            }
        }
        Cmd::Logs { n } => println!("{}", server::tail(&paths, n)),
        Cmd::Chat { prompt } => {
            let s = settings(&paths)?;
            let req = chat::Request {
                messages: vec![serde_json::json!({ "role": "user", "content": prompt })],
                temperature: None,
                max_tokens: None,
                reasoning_effort: None,
            };
            let stats = chat::stream(s.port, &s.alias, &req, &AtomicBool::new(false), |d| {
                if let chat::Delta::Content { text } = d {
                    print!("{text}");
                    std::io::stdout().flush().ok();
                }
            })?;
            println!(
                "\n\n[{} tokens · {:.0} tok/s · first token {} ms]",
                stats.completion_tokens, stats.tok_per_s, stats.ttft_ms
            );
        }
        Cmd::Bench => {
            let s = settings(&paths)?;
            for r in chat::bench(s.port, &s.alias, &AtomicBool::new(false))? {
                println!("{:<6} {:>6.0} tok/s   first token {:>5} ms   {} tokens", r.name, r.tok_per_s, r.ttft_ms, r.tokens);
            }
        }
        Cmd::Update { check } => {
            let i = update::check(&paths)?;
            if check || !i.available {
                println!(
                    "installed {} · latest {}{}",
                    i.current.as_deref().unwrap_or("none"),
                    i.latest,
                    if i.available { " (update available)" } else { "" }
                );
            } else {
                update::update(&paths, &rep)?;
            }
        }
        Cmd::Rollback => {
            let v = update::rollback(&paths, &rep)?;
            println!("Now on Basalt {v}.");
        }
        Cmd::Connect { tool, default } => {
            let s = settings(&paths)?;
            let all = connect::list(&s);
            match tool {
                None => {
                    for i in &all {
                        println!("{:<12} {}{}", i.id, i.name, if i.connected { "  (connected)" } else { "" });
                    }
                    println!("\nlavalight connect <tool>");
                }
                Some(t) => {
                    let i = all.iter().find(|i| i.id == t).with_context(|| format!("no tool called {t}"))?;
                    if i.automatic {
                        println!("{}", connect::apply(i.id, &s, default)?);
                    } else {
                        println!("{}\n\nIn {}:\n\n{}", i.blurb, i.where_, i.snippet);
                    }
                }
            }
        }
        Cmd::Verify { version } => {
            let (m, _) = release::fetch_manifest(version.as_deref())?;
            let a = m.asset_for(release::platform()?)?;
            println!("Basalt {} ({}): signature OK", m.version, &m.commit[..9]);
            println!("  {} {} bytes sha256 {}", a.name, a.size, a.sha256);
        }
    }
    Ok(())
}
