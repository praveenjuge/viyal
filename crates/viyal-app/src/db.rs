//! The database service. The UI thread never touches SQLite or the disk: it sends a job, the
//! service runs it on its own thread against the [`Library`], and the job's reply lands in the
//! inbox, which `poll` drains on the next frame. Scenes and tests run jobs inline instead, so a
//! reply is applied before the handler returns.

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};

use rune::Waker;
use viyal_core::Library;

use crate::state::State;

/// Applied to the state on the UI thread.
pub type Reply = Box<dyn FnOnce(&mut State) + Send>;
/// Runs on the service thread.
pub type Job = Box<dyn FnOnce(&Library) -> Reply + Send>;

#[derive(Clone, Default)]
pub struct Inbox {
    queue: Arc<Mutex<Vec<Reply>>>,
    waker: Arc<Mutex<Option<Waker>>>,
}

impl Inbox {
    pub fn push(&self, reply: Reply) {
        if let Ok(mut q) = self.queue.lock() {
            q.push(reply);
        }
        self.wake();
    }

    pub fn take(&self) -> Vec<Reply> {
        self.queue.lock().map(|mut q| std::mem::take(&mut *q)).unwrap_or_default()
    }

    pub fn set_waker(&self, waker: Waker) {
        if let Ok(mut w) = self.waker.lock() {
            *w = Some(waker);
        }
    }

    pub fn wake(&self) {
        let waker = self.waker.lock().ok().and_then(|w| w.clone());
        if let Some(w) = waker {
            w();
        }
    }
}

pub enum Db {
    /// A service thread; replies wake the window.
    Thread { tx: Sender<Job>, root: PathBuf },
    /// Runs jobs on the caller's thread at once (scenes and tests).
    Inline { lib: Box<Library> },
    /// No library could be opened.
    Closed { reason: String },
}

impl Db {
    pub fn spawn(root: PathBuf, inbox: Inbox) -> Self {
        let lib = match Library::open(&root) {
            Ok(lib) => lib,
            Err(e) => return Self::Closed { reason: e.to_string() },
        };
        let (tx, rx) = mpsc::channel::<Job>();
        let spawned = std::thread::Builder::new().name("viyal-db".into()).spawn(move || {
            while let Ok(job) = rx.recv() {
                inbox.push(job(&lib));
            }
        });
        match spawned {
            Ok(_) => Self::Thread { tx, root },
            Err(e) => Self::Closed { reason: e.to_string() },
        }
    }

    pub fn inline(root: PathBuf) -> Self {
        match Library::open(&root) {
            Ok(lib) => Self::Inline { lib: Box::new(lib) },
            Err(e) => Self::Closed { reason: e.to_string() },
        }
    }

    pub fn root(&self) -> Option<PathBuf> {
        match self {
            Self::Thread { root, .. } => Some(root.clone()),
            Self::Inline { lib } => Some(lib.root().to_path_buf()),
            Self::Closed { .. } => None,
        }
    }

    pub fn closed_reason(&self) -> Option<&str> {
        match self {
            Self::Closed { reason } => Some(reason),
            _ => None,
        }
    }
}

/// Runs `job` against the library and applies its reply to `s`: now when inline, on a later
/// frame when threaded.
pub fn run(s: &mut State, job: impl FnOnce(&Library) -> Reply + Send + 'static) {
    let reply = match &s.db {
        Db::Thread { tx, .. } => {
            if tx.send(Box::new(job)).is_err() {
                s.error = Some("The library stopped responding. Restart Viyal.".into());
            }
            return;
        }
        Db::Inline { lib } => job(lib),
        Db::Closed { .. } => return,
    };
    reply(s);
}

/// Applies every reply that arrived since the last frame. True when any did.
pub fn drain(s: &mut State) -> bool {
    let replies = s.inbox.take();
    let any = !replies.is_empty();
    for reply in replies {
        reply(s);
    }
    any
}
