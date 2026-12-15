//! Progress from long jobs (install, downloads, updates). The CLI prints it; the desktop app turns it into UI events.

use serde::Serialize;
use std::sync::Arc;

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Event {
    /// A new stage of the job, e.g. "Python environment".
    Step { text: String },
    Info { text: String },
    Warn { text: String },
    /// Bytes of a download so far. `total` is 0 when unknown.
    Download { label: String, done: u64, total: u64 },
    DownloadDone { label: String },
}

#[derive(Clone)]
pub struct Reporter(Arc<dyn Fn(Event) + Send + Sync>);

impl Reporter {
    pub fn new(f: impl Fn(Event) + Send + Sync + 'static) -> Self {
        Self(Arc::new(f))
    }
    pub fn silent() -> Self {
        Self::new(|_| {})
    }
    pub fn emit(&self, e: Event) {
        (self.0)(e)
    }
    pub fn step(&self, text: impl Into<String>) {
        self.emit(Event::Step { text: text.into() })
    }
    pub fn info(&self, text: impl Into<String>) {
        self.emit(Event::Info { text: text.into() })
    }
    pub fn warn(&self, text: impl Into<String>) {
        self.emit(Event::Warn { text: text.into() })
    }
}
