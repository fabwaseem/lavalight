//! Lavalight by Waseem Anjum (https://fabwaseem.com), sponsored by Reelspan (https://reelspan.com).
//!
//! Self-update for the desktop app. New versions come from the project's GitHub Releases as signed
//! installers: `latest.json` names the version and, per platform, the installer URL and its minisign
//! signature. The plugin checks that signature against the public key built into the app before anything
//! is installed, so a tampered or corrupted download is refused.
//!
//! Flow: check in the background (shortly after launch, then every few hours) -> download the signed
//! installer in the background -> the user restarts when they like, or the update installs when they quit.
//! One check or download at a time; every state change is sent to the interface as an `app-update` event.

use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_updater::{Error as UpdErr, Update, UpdaterExt};

/// First background check, after the app has settled.
const FIRST_CHECK: Duration = Duration::from_secs(20);
/// Background checks after that.
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// Progress events while downloading, at most this often.
const PROGRESS_EVERY: Duration = Duration::from_millis(250);
pub const RELEASES_URL: &str = "https://github.com/fabwaseem/lavalight/releases";

#[derive(Clone, Copy, Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "camelCase")]
pub enum Phase {
    /// Not checked yet.
    Idle,
    Checking,
    UpToDate,
    /// A newer version exists and isn't downloaded.
    Available,
    Downloading,
    /// Downloaded and verified; installs on restart or quit.
    Ready,
    Installing,
    Error,
}

#[derive(Clone, Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub phase: Phase,
    pub current: String,
    /// The newer version, once one is found.
    pub version: Option<String>,
    pub notes: Option<String>,
    pub date: Option<String>,
    pub downloaded: u64,
    pub total: Option<u64>,
    pub error: Option<String>,
    /// Unix seconds of the last finished check.
    pub checked_at: Option<u64>,
    /// False where this build can't replace itself (a development build); the interface then links to
    /// the releases page instead.
    pub can_install: bool,
    pub releases_url: String,
}

pub struct SelfUpdate {
    status: Mutex<Status>,
    /// The update found by the last check, and its verified installer once downloaded.
    pending: Mutex<Option<(Update, Option<Vec<u8>>)>>,
    busy: AtomicBool,
}

impl SelfUpdate {
    pub fn new(current: String) -> Self {
        Self {
            status: Mutex::new(Status {
                phase: Phase::Idle,
                current,
                version: None,
                notes: None,
                date: None,
                downloaded: 0,
                total: None,
                error: None,
                checked_at: None,
                can_install: can_install(),
                releases_url: RELEASES_URL.into(),
            }),
            pending: Mutex::new(None),
            busy: AtomicBool::new(false),
        }
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap().clone()
    }

    pub fn is_ready(&self) -> bool {
        matches!(&*self.pending.lock().unwrap(), Some((_, Some(_))))
    }
}

/// Release builds replace themselves. Development builds don't, so running `tauri dev` can't install over
/// a real copy of the app, unless they're pointed at a test endpoint (`LAVALIGHT_UPDATE_ENDPOINT`).
fn can_install() -> bool {
    !cfg!(debug_assertions) || std::env::var_os("LAVALIGHT_UPDATE_ENDPOINT").is_some()
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn set(app: &AppHandle, f: impl FnOnce(&mut Status)) {
    let st = app.state::<SelfUpdate>();
    let snapshot = {
        let mut s = st.status.lock().unwrap();
        f(&mut s);
        s.clone()
    };
    app.emit("app-update", snapshot).ok();
}

/// Releases a busy flag however the task ends.
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn friendly(e: &UpdErr) -> String {
    match e {
        UpdErr::Reqwest(_) => "Couldn't reach GitHub. Lavalight will try again later.".into(),
        UpdErr::Minisign(_) | UpdErr::SignatureUtf8(_) | UpdErr::Base64(_) => {
            "The download didn't match its signature, so it wasn't installed.".into()
        }
        other => other.to_string(),
    }
}

fn updater(app: &AppHandle) -> Result<tauri_plugin_updater::Updater, UpdErr> {
    let b = app.updater_builder().timeout(Duration::from_secs(60));
    #[cfg(debug_assertions)]
    let b = match std::env::var("LAVALIGHT_UPDATE_ENDPOINT") {
        // Development only: point a dev build at a local latest.json to exercise the flow.
        Ok(u) => b.endpoints(vec![u.parse().map_err(|_| UpdErr::ReleaseNotFound)?])?,
        Err(_) => b,
    };
    b.build()
}

/// Looks for a newer version. With `download`, also fetches and verifies it.
pub async fn check(app: AppHandle, download: bool) -> Status {
    let st = app.state::<SelfUpdate>();
    if st.busy.swap(true, Ordering::AcqRel) {
        return st.status();
    }
    let _busy = Busy(&st.busy);

    // A verified download is already waiting: nothing to do until it's installed.
    if st.is_ready() {
        return st.status();
    }

    set(&app, |s| {
        s.phase = Phase::Checking;
        s.error = None;
    });

    let found = match updater(&app) {
        Ok(u) => u.check().await,
        Err(e) => Err(e),
    };
    match found {
        Ok(Some(update)) => {
            let date = update.raw_json.get("pub_date").and_then(|d| d.as_str()).map(String::from);
            set(&app, |s| {
                s.phase = Phase::Available;
                s.version = Some(update.version.clone());
                s.notes = update.body.clone().filter(|b| !b.trim().is_empty());
                s.date = date;
                s.downloaded = 0;
                s.total = None;
                s.checked_at = Some(now());
            });
            *st.pending.lock().unwrap() = Some((update, None));
            if download && st.status().can_install {
                fetch(&app).await;
            }
        }
        // No newer version, no published release yet, or a release without this platform.
        Ok(None) | Err(UpdErr::ReleaseNotFound) | Err(UpdErr::TargetNotFound(_)) | Err(UpdErr::TargetsNotFound(..)) => {
            *st.pending.lock().unwrap() = None;
            set(&app, |s| {
                s.phase = Phase::UpToDate;
                s.version = None;
                s.notes = None;
                s.date = None;
                s.checked_at = Some(now());
            });
        }
        Err(e) => set(&app, |s| {
            s.phase = Phase::Error;
            s.error = Some(friendly(&e));
            s.checked_at = Some(now());
        }),
    }
    st.status()
}

/// Downloads the update the last check found. The plugin verifies the signature before returning the bytes.
pub async fn download(app: AppHandle) -> Status {
    let st = app.state::<SelfUpdate>();
    if st.busy.swap(true, Ordering::AcqRel) {
        return st.status();
    }
    let _busy = Busy(&st.busy);
    fetch(&app).await;
    st.status()
}

async fn fetch(app: &AppHandle) {
    let st = app.state::<SelfUpdate>();
    let Some(update) = st.pending.lock().unwrap().as_ref().map(|(u, _)| u.clone()) else {
        return;
    };
    set(app, |s| {
        s.phase = Phase::Downloading;
        s.downloaded = 0;
        s.total = None;
        s.error = None;
    });

    let mut got: u64 = 0;
    let mut last = Instant::now() - PROGRESS_EVERY;
    let progress_app = app.clone();
    let result = update
        .download(
            move |chunk, total| {
                got += chunk as u64;
                if last.elapsed() >= PROGRESS_EVERY {
                    last = Instant::now();
                    set(&progress_app, |s| {
                        s.downloaded = got;
                        s.total = total;
                    });
                }
            },
            || {},
        )
        .await;

    match result {
        Ok(bytes) => {
            let size = bytes.len() as u64;
            if let Some((_, slot)) = st.pending.lock().unwrap().as_mut() {
                *slot = Some(bytes);
            }
            set(app, |s| {
                s.phase = Phase::Ready;
                s.downloaded = size;
                s.total = Some(size);
            });
        }
        // Keep the found update, so the user can try the download again.
        Err(e) => set(app, |s| {
            s.phase = Phase::Error;
            s.error = Some(format!("Download failed. {}", friendly(&e)));
        }),
    }
}

/// Installs the downloaded update. On Windows the installer takes over and this process exits; elsewhere
/// the new version is in place and the app restarts into it. With `restart` false (quitting) the app isn't
/// started again.
pub fn install(app: &AppHandle, restart: bool) -> Result<(), String> {
    let st = app.state::<SelfUpdate>();
    if !st.status().can_install {
        return Err("This build can't update itself. Download the new version from the releases page.".into());
    }
    let taken = st.pending.lock().unwrap().take();
    let Some((update, Some(bytes))) = taken else {
        return Err("No downloaded update to install.".into());
    };
    set(app, |s| s.phase = Phase::Installing);
    let update = update.restart_after_install(restart);
    match update.install(&bytes) {
        Ok(()) => {
            // Windows doesn't get here (the installer has taken over). Linux: start the new version.
            if restart {
                app.restart();
            }
            Ok(())
        }
        Err(e) => {
            let msg = format!("Couldn't install the update. {}", friendly(&e));
            *st.pending.lock().unwrap() = Some((update, Some(bytes)));
            set(app, |s| {
                s.phase = Phase::Error;
                s.error = Some(msg.clone());
            });
            Err(msg)
        }
    }
}

/// Background checks while the app runs, when the user has automatic updates on.
pub fn spawn_background(app: AppHandle, enabled: impl Fn() -> bool + Send + 'static) {
    tauri::async_runtime::spawn(async move {
        tokio_sleep(FIRST_CHECK).await;
        loop {
            if enabled() {
                check(app.clone(), true).await;
            }
            tokio_sleep(CHECK_EVERY).await;
        }
    });
}

async fn tokio_sleep(d: Duration) {
    // The async runtime is Tokio; sleeping on a blocking thread keeps this free of a direct tokio dependency.
    tauri::async_runtime::spawn_blocking(move || std::thread::sleep(d)).await.ok();
}
