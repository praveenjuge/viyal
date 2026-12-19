//! In-app updates. A signed `latest.json` on the newest GitHub release names the new build; the
//! updater checks it, downloads the zip in the background and swaps the app on restart.
//!
//! Two checks guard every update: the manifest must carry an Ed25519 signature from the key in
//! `update-key.txt`, and the new app must be signed by our Apple team and notarized. Builds that
//! aren't a signed `.app` (`cargo run`, tests) never start the updater.

use std::path::PathBuf;
use std::sync::Arc;

use rune::Waker;
use rune_update::config::UpdaterConfig;
use rune_update::engine::UpdateEngine;
use rune_update::feed::StaticJsonFeed;
use rune_update::hooks::DefaultHooks;
use rune_update::machine::View;
use rune_update::macos::{MacPlatform, MacUpdateConfig};
use rune_update::platform::Platform;
use rune_update::service::{QuitDecision, QuitRequester, UpdaterService};
use rune_update::store::FileUpdateStore;
use rune_update::transport::UreqTransport;
use rune_update::trust::{MacTeamPolicy, SignatureMode, TrustPolicy};

const BUNDLE_ID: &str = "com.praveenjuge.viyal";
const FEED: &str = "https://github.com/praveenjuge/viyal/releases/latest/download/latest.json";
const TEAM_ID: &str = "LW385M78LW";
const PUBLIC_KEY: &str = include_str!("update-key.txt");

/// Where downloads and the updater's own records live.
fn updates_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Caches").join(BUNDLE_ID).join("Updates"))
}

/// Runs the install step when the app was relaunched to apply an update, then exits.
/// Call first thing in `main`, before any window opens.
pub fn run_if_asked() {
    rune_update::macos::run_if_asked(updates_dir);
}

fn public_key() -> Option<[u8; 32]> {
    let hex = PUBLIC_KEY.trim();
    if hex.len() != 64 {
        return None;
    }
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
    }
    Some(key)
}

fn config() -> Option<UpdaterConfig> {
    let mut c = UpdaterConfig::new("Viyal", env!("CARGO_PKG_VERSION"));
    c.app_slug = "viyal".into();
    c.bundle_id = BUNDLE_ID.into();
    c.updates_dir = updates_dir();
    c.trust = TrustPolicy {
        ed25519_public_keys: vec![public_key()?],
        signature_mode: SignatureMode::Required,
        enforce_monotonic_sequence: true,
        mac_team: MacTeamPolicy::TeamId(TEAM_ID.into()),
        ..TrustPolicy::default()
    };
    Some(c)
}

pub struct Updater {
    svc: UpdaterService,
}

/// What the sidebar shows about updates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// A new version is downloaded and checked; restarting installs it.
    Ready(String),
    Installing,
}

impl Updater {
    /// Starts checking for updates in the background, or `None` when this build can't update
    /// itself (not a signed app bundle, a test run, or no key built in).
    pub fn start(waker: Waker) -> Option<Self> {
        let exe = std::env::current_exe().ok()?;
        if !exe.to_string_lossy().contains(".app/Contents/MacOS/") {
            return None;
        }
        let config = config()?;
        let store = Arc::new(FileUpdateStore::new(updates_dir()?.join("updater-store.json")));
        let feed = Arc::new(StaticJsonFeed::new(FEED).with_expected_identity("viyal", "desktop", "stable"));
        let engine = Arc::new(UpdateEngine::new(config.clone(), feed, Arc::new(UreqTransport::new()), store.clone()));
        let platform_config = config.clone();
        let make = Box::new(move || {
            MacPlatform::with_engine(&exe, platform_config, MacUpdateConfig::default(), engine, Arc::new(DefaultHooks))
                .map(|p| Arc::new(p) as Arc<dyn Platform>)
        });
        // Clicking "Restart to Update" is the consent, so quitting is approved at once.
        let quit: QuitRequester = Arc::new(|_, done| done(QuitDecision::Approved));
        let svc = UpdaterService::start(&config, make, Some(store), None, Some(quit), Some(waker));
        Some(Self { svc })
    }

    /// Takes in what the background worker found. True when the sidebar should redraw.
    pub fn poll(&mut self) -> bool {
        self.svc.poll()
    }

    /// True once the new build is in place and the app should quit so it can relaunch.
    pub fn take_quit(&mut self) -> bool {
        self.svc.take_handoff_quit()
    }

    pub fn status(&self) -> Option<Status> {
        match &self.svc.snapshot().state {
            View::Ready(v) => Some(Status::Ready(v.clone())),
            View::Installing(_) => Some(Status::Installing),
            _ => None,
        }
    }

    /// What a manual check found, once it's done: a short line for a note.
    pub fn check_result(&self) -> Option<String> {
        match &self.svc.snapshot().state {
            View::UpToDate => Some(format!("Viyal {} is the latest version", env!("CARGO_PKG_VERSION"))),
            View::Ready(v) => Some(format!("Viyal {v} is ready. Restart to update.")),
            View::DownloadRequired(v) => Some(format!("Viyal {v} is out. Move Viyal to Applications to update.")),
            View::Error(e) => Some(format!("Couldn't check for updates: {e}")),
            View::Disabled => Some("This copy of Viyal can't update itself".into()),
            _ => None,
        }
    }

    pub fn check(&mut self) {
        self.svc.check();
    }

    pub fn install(&mut self) {
        self.svc.install();
    }
}
