//! Lavalight by Waseem Anjum (https://fabwaseem.com), sponsored by Reelspan (https://reelspan.com).
//! Required attribution: keep this notice in every copy and fork. See NOTICE and AGENTS.md.
//!
//! The desktop app: the core library's functions as commands, long jobs as events, a tray icon.

mod self_update;

use lavalight_core::{chat, config, connect, doctor, install, models, server, update, Event, Paths, Reporter};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};

type R<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Default)]
struct App {
    /// The running job's name; one at a time.
    busy: Mutex<Option<String>>,
    chat_cancel: Arc<AtomicBool>,
    quitting: AtomicBool,
}

fn paths() -> R<Paths> {
    Paths::new().map_err(err)
}

/// App preferences, beside lavalight's data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Prefs {
    /// Start the server when the app opens.
    start_on_launch: bool,
    /// Stop the server when the app quits (frees the GPU).
    stop_on_quit: bool,
    /// Closing the window keeps the app in the tray.
    close_to_tray: bool,
    /// Check for new versions of the app and download them in the background.
    auto_update: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { start_on_launch: false, stop_on_quit: true, close_to_tray: true, auto_update: true }
    }
}

fn prefs_file() -> R<PathBuf> {
    Ok(paths()?.root.join("app-prefs.json"))
}

fn load_prefs() -> Prefs {
    prefs_file()
        .ok()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

// ------------------------------------------------------------------ jobs

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobEvent {
    job: String,
    event: Event,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JobEnd {
    job: String,
    ok: bool,
    error: Option<String>,
}

/// Run `f` on a worker thread as job `name`, sending its progress as `job` events and its end as `job-end`.
fn spawn_job(app: &AppHandle, name: &str, f: impl FnOnce(&Paths, &Reporter) -> anyhow::Result<()> + Send + 'static) -> R<()> {
    let state = app.state::<App>();
    {
        let mut busy = state.busy.lock().unwrap();
        if let Some(j) = busy.as_ref() {
            return Err(format!("wait for \"{j}\" to finish first"));
        }
        *busy = Some(name.to_string());
    }
    let app = app.clone();
    let name = name.to_string();
    std::thread::spawn(move || {
        let a2 = app.clone();
        let n2 = name.clone();
        let rep = Reporter::new(move |event| {
            a2.emit("job", JobEvent { job: n2.clone(), event }).ok();
        });
        let result = paths().map_err(anyhow::Error::msg).and_then(|p| f(&p, &rep));
        *app.state::<App>().busy.lock().unwrap() = None;
        app.emit("job-end", JobEnd { job: name, ok: result.is_ok(), error: result.err().map(err) }).ok();
    });
    Ok(())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())?
}

#[tauri::command]
fn current_job(state: State<App>) -> Option<String> {
    state.busy.lock().unwrap().clone()
}

// ------------------------------------------------------------------ overview

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Overview {
    root: String,
    version: Option<String>,
    previous: Option<String>,
    settings: Option<config::Settings>,
    caps: Option<config::Caps>,
    server: server::Status,
    installed_models: Vec<String>,
    app_version: &'static str,
}

#[tauri::command]
async fn overview() -> R<Overview> {
    blocking(|| {
        let p = paths()?;
        let settings = config::read(&p).map_err(err)?;
        let catalog = models::catalog(p.current_engine().as_deref()).unwrap_or_default();
        let caps = settings.as_ref().map(|s| {
            let file = PathBuf::from(&s.model).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            config::caps(&file, &catalog)
        });
        Ok(Overview {
            root: p.root.display().to_string(),
            version: p.current_version(),
            previous: p.previous_version(),
            caps,
            server: server::status(&p),
            installed_models: models::installed(&p).iter().map(|f| f.display().to_string()).collect(),
            settings,
            app_version: env!("CARGO_PKG_VERSION"),
        })
    })
    .await
}

#[tauri::command]
async fn run_doctor() -> R<doctor::Report> {
    blocking(|| Ok(doctor::run(&paths()?))).await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Live {
    gpus: Vec<doctor::Gpu>,
    ram_total_gib: f64,
    ram_avail_gib: f64,
    server: server::Status,
}

/// Fast numbers for the dashboard, polled every couple of seconds.
#[tauri::command]
async fn live() -> R<Live> {
    blocking(|| {
        let p = paths()?;
        let (t, a) = doctor::ram_gib();
        Ok(Live { gpus: doctor::gpus(), ram_total_gib: t, ram_avail_gib: a, server: server::status(&p) })
    })
    .await
}

// ------------------------------------------------------------------ install, models

#[tauri::command]
fn start_install(app: AppHandle, opts: install::Options) -> R<()> {
    spawn_job(&app, "install", move |p, rep| install::install(p, &opts, rep))
}

#[tauri::command]
async fn catalog() -> R<Vec<models::Model>> {
    blocking(|| {
        let p = paths()?;
        models::catalog(p.current_engine().as_deref()).map_err(err)
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackInfo {
    file: String,
    size: u64,
    downloaded: bool,
    partial: u64,
}

/// The default pack for a catalog model: its file name, size and whether it is on disk.
#[tauri::command]
async fn pack_info(id: String) -> R<PackInfo> {
    blocking(move || {
        let p = paths()?;
        let catalog = models::catalog(p.current_engine().as_deref()).map_err(err)?;
        let m = models::find(&catalog, &id).map_err(err)?;
        let files = models::pack_files(&models::repo(m).map_err(err)?).map_err(err)?;
        let f = models::default_file(m, &files).ok_or("no .basalt file in the pack")?;
        let dest = p.models().join(&f.name);
        let partial = lavalight_core::http::part_path(&dest).ok().and_then(|pp| std::fs::metadata(pp).ok()).map(|m| m.len()).unwrap_or(0);
        Ok(PackInfo {
            downloaded: std::fs::metadata(&dest).map(|m| m.len() == f.size).unwrap_or(false),
            file: dest.display().to_string(),
            size: f.size,
            partial,
        })
    })
    .await
}

#[tauri::command]
fn start_pull(app: AppHandle, id: String) -> R<()> {
    spawn_job(&app, "pull", move |p, rep| install::pull_model(p, &id, rep).map(|_| ()))
}

/// Serve this model file; restarts the server when it is running.
#[tauri::command]
fn start_use_model(app: AppHandle, file: String) -> R<()> {
    spawn_job(&app, "use-model", move |p, rep| {
        install::use_model(p, std::path::Path::new(&file), rep)?;
        restart_if_running(p, rep)
    })
}

#[tauri::command]
async fn delete_model(file: String) -> R<()> {
    blocking(move || {
        let p = paths()?;
        let f = PathBuf::from(&file);
        if !f.starts_with(p.models()) {
            return Err("only models lavalight downloaded can be deleted here".into());
        }
        if config::read(&p).ok().flatten().is_some_and(|s| PathBuf::from(s.model) == f) {
            return Err("this model is in use: switch to another one first".into());
        }
        std::fs::remove_file(&f).map_err(|e| e.to_string())
    })
    .await
}

fn restart_if_running(p: &Paths, rep: &Reporter) -> anyhow::Result<()> {
    if server::our_pids(p).is_empty() {
        return Ok(());
    }
    rep.step("Restarting the server");
    server::stop(p)?;
    server::start(p)?;
    server::wait_ready(p, Duration::from_secs(600))
}

// ------------------------------------------------------------------ server

#[tauri::command]
fn start_server(app: AppHandle) -> R<()> {
    spawn_job(&app, "start", |p, rep| {
        rep.step("Loading the model");
        server::start(p)?;
        server::wait_ready(p, Duration::from_secs(600))
    })
}

#[tauri::command]
async fn stop_server() -> R<()> {
    blocking(|| server::stop(&paths()?).map_err(err)).await
}

#[tauri::command]
fn restart_server(app: AppHandle) -> R<()> {
    spawn_job(&app, "start", |p, rep| {
        rep.step("Restarting");
        server::stop(p)?;
        server::start(p)?;
        server::wait_ready(p, Duration::from_secs(600))
    })
}

#[tauri::command]
async fn server_log(lines: usize) -> R<String> {
    blocking(move || Ok(server::tail(&paths()?, lines))).await
}

// ------------------------------------------------------------------ settings

#[tauri::command]
async fn check_settings(settings: config::Settings) -> R<(bool, String)> {
    blocking(move || config::check(&paths()?, &settings).map_err(err)).await
}

/// Check, save and (when running) restart with the new settings.
#[tauri::command]
fn start_save_settings(app: AppHandle, settings: config::Settings) -> R<()> {
    spawn_job(&app, "settings", move |p, rep| {
        rep.step("Checking the settings");
        let (ok, msg) = config::check(p, &settings)?;
        if !ok {
            anyhow::bail!("{msg}");
        }
        config::write(p, &settings)?;
        rep.info("saved");
        restart_if_running(p, rep)
    })
}

#[tauri::command]
fn get_prefs() -> Prefs {
    load_prefs()
}

#[tauri::command]
async fn set_prefs(prefs: Prefs) -> R<()> {
    blocking(move || {
        let f = prefs_file()?;
        std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?;
        std::fs::write(f, serde_json::to_string_pretty(&prefs).unwrap()).map_err(|e| e.to_string())
    })
    .await
}

// ------------------------------------------------------------------ playground

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ChatEvent {
    id: String,
    delta: chat::Delta,
}

#[tauri::command]
async fn chat_send(app: AppHandle, state: State<'_, App>, id: String, req: chat::Request) -> R<chat::Stats> {
    let cancel = state.chat_cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    blocking(move || {
        let p = paths()?;
        let s = config::read(&p).map_err(err)?.ok_or("no model set up yet")?;
        chat::stream(s.port, &s.alias, &req, &cancel, |delta| {
            app.emit("chat", ChatEvent { id: id.clone(), delta }).ok();
        })
        .map_err(err)
    })
    .await
}

#[tauri::command]
fn chat_stop(state: State<App>) {
    state.chat_cancel.store(true, Ordering::Relaxed);
}

#[tauri::command]
async fn bench(state: State<'_, App>) -> R<Vec<chat::BenchResult>> {
    let cancel = state.chat_cancel.clone();
    cancel.store(false, Ordering::Relaxed);
    blocking(move || {
        let p = paths()?;
        let s = config::read(&p).map_err(err)?.ok_or("no model set up yet")?;
        chat::bench(s.port, &s.alias, &cancel).map_err(err)
    })
    .await
}

// ------------------------------------------------------------------ connect, updates

#[tauri::command]
async fn integrations() -> R<Vec<connect::Integration>> {
    blocking(|| {
        let s = config::read(&paths()?).map_err(err)?.ok_or("no model set up yet")?;
        Ok(connect::list(&s))
    })
    .await
}

#[tauri::command]
async fn connect_apply(id: String, make_default: bool) -> R<String> {
    blocking(move || {
        let s = config::read(&paths()?).map_err(err)?.ok_or("no model set up yet")?;
        connect::apply(&id, &s, make_default).map_err(err)
    })
    .await
}

#[tauri::command]
async fn update_check() -> R<update::Info> {
    blocking(|| update::check(&paths()?).map_err(err)).await
}

#[tauri::command]
fn start_update(app: AppHandle) -> R<()> {
    spawn_job(&app, "update", |p, rep| update::update(p, rep).map(|_| ()))
}

#[tauri::command]
fn start_rollback(app: AppHandle) -> R<()> {
    spawn_job(&app, "update", |p, rep| update::rollback(p, rep).map(|_| ()))
}

// ------------------------------------------------------------------ app self-update

#[tauri::command]
fn app_update_status(app: AppHandle) -> self_update::Status {
    app.state::<self_update::SelfUpdate>().status()
}

/// Checks now. Downloads too when automatic updates are on.
#[tauri::command]
async fn app_update_check(app: AppHandle) -> self_update::Status {
    self_update::check(app, load_prefs().auto_update).await
}

#[tauri::command]
async fn app_update_download(app: AppHandle) -> self_update::Status {
    self_update::download(app).await
}

/// Restarts into the downloaded version. The server keeps running across the restart.
#[tauri::command]
fn app_update_install(app: AppHandle) -> R<()> {
    app.state::<App>().quitting.store(true, Ordering::Relaxed);
    let r = self_update::install(&app, true);
    if r.is_err() {
        app.state::<App>().quitting.store(false, Ordering::Relaxed);
    }
    r
}

#[tauri::command]
fn open_folder(which: String) -> R<()> {
    let p = paths()?;
    let dir = match which.as_str() {
        "models" => p.models(),
        "logs" => p.logs(),
        _ => p.root.clone(),
    };
    std::fs::create_dir_all(&dir).ok();
    tauri_plugin_opener::open_path(dir.display().to_string(), None::<&str>).map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: AppHandle) {
    quit_app(&app);
}

// ------------------------------------------------------------------ window, tray

fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        w.show().ok();
        w.unminimize().ok();
        w.set_focus().ok();
    }
}

fn quit_app(app: &AppHandle) {
    app.state::<App>().quitting.store(true, Ordering::Relaxed);
    let prefs = load_prefs();
    if prefs.stop_on_quit {
        if let Ok(p) = paths() {
            server::stop(&p).ok();
        }
    }
    // A downloaded update installs as the app quits, so the next launch is the new version.
    let upd = app.state::<self_update::SelfUpdate>();
    if prefs.auto_update && upd.is_ready() && upd.status().can_install {
        self_update::install(app, false).ok();
    }
    app.exit(0);
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Lavalight", true, None::<&str>)?;
    let start = MenuItem::with_id(app, "start", "Start server", true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop server", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &start, &stop, &sep, &quit])?;
    TrayIconBuilder::with_id("main")
        .icon(app.default_window_icon().unwrap().clone())
        .tooltip("Lavalight")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id.as_ref() {
            "open" => show_main(app),
            "start" => {
                start_server(app.clone()).ok();
            }
            "stop" => {
                if let Ok(p) = paths() {
                    std::thread::spawn(move || server::stop(&p).ok());
                }
            }
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_main(app)))
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--minimized"])))
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![
            current_job,
            overview,
            run_doctor,
            live,
            start_install,
            catalog,
            pack_info,
            start_pull,
            start_use_model,
            delete_model,
            start_server,
            stop_server,
            restart_server,
            server_log,
            check_settings,
            start_save_settings,
            get_prefs,
            set_prefs,
            chat_send,
            chat_stop,
            bench,
            integrations,
            connect_apply,
            update_check,
            start_update,
            start_rollback,
            app_update_status,
            app_update_check,
            app_update_download,
            app_update_install,
            open_folder,
            quit,
        ])
        .setup(|app| {
            app.manage(self_update::SelfUpdate::new(app.package_info().version.to_string()));
            self_update::spawn_background(app.handle().clone(), || load_prefs().auto_update);
            build_tray(app)?;
            if std::env::args().any(|a| a == "--minimized") {
                if let Some(w) = app.get_webview_window("main") {
                    w.hide().ok();
                }
            }
            if load_prefs().start_on_launch {
                if let Ok(p) = paths() {
                    if p.current_engine().is_some() && p.config().exists() {
                        start_server(app.handle().clone()).ok();
                    }
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if !app.state::<App>().quitting.load(Ordering::Relaxed) && load_prefs().close_to_tray {
                    window.hide().ok();
                    api.prevent_close();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running the app");
}

#[allow(dead_code)]
fn _assert_value_used(_: Value) {}
