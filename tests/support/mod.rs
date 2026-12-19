//! The UI test facility: find windows, read and set their state, click
//! controls, and take screenshots.
//!
//! The interaction side uses raw window messages (`EnumWindows`,
//! `WM_GETTEXT`, `BM_CLICK`, ...) — the same approach as Rust GUI test
//! drivers like `forgewright`: no COM, no UIA, nothing that can
//! deadlock against the application's message loop. The screenshots
//! use `xcap`, which also works on Linux once the GTK backend exists.
//!
//! The tests themselves are gated per platform; this module currently
//! has a Windows implementation only.

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(target_os = "windows")]
mod windows;

// Each test binary uses a different slice of the Windows helpers
// (the settings tests only need the window finders), so the
// re-export itself may go unused per crate.
#[allow(unused_imports)]
#[cfg(target_os = "windows")]
pub use windows::*;

/// The cross-backend nested-tree scenario, shared by every backend's
/// UI test (portable, so it is available on all platforms).
pub mod scenario;

/// Serializes UI tests so that a plain `cargo test` can run them
/// alongside everything else: one UI test at a time, across test
/// threads and across processes (two simultaneous `cargo test` runs in
/// the same checkout).
///
/// The lock is held by a file lock, so the operating system releases
/// it even when a test panics or a process is killed — there is no
/// stale lock to clean up. Each UI test acquires it before starting
/// its application and drops it at the end.
pub struct UiTestLock {
    // Holding the file keeps the OS lock; the field type documents
    // that the guard is not Copy.
    _file: std::fs::File,
}

impl UiTestLock {
    /// Blocks until the UI test lock is free, then takes it.
    pub fn acquire() -> UiTestLock {
        static WAITING_LOGGED: AtomicBool = AtomicBool::new(false);

        let path = lock_path();
        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(false)
            .open(&path)
            .unwrap_or_else(|e| panic!("cannot open {}: {e}", path.display()));

        if file.try_lock().is_err() {
            // Only print once per test run, and only when we really
            // have to wait for another UI test.
            if !WAITING_LOGGED.swap(true, Ordering::SeqCst) {
                eprintln!("ui tests: waiting for the UI test lock ({})", path.display());
            }
            file.lock()
                .unwrap_or_else(|e| panic!("cannot lock {}: {e}", path.display()));
        }

        UiTestLock { _file: file }
    }
}

fn lock_path() -> PathBuf {
    // `cargo test` runs with the crate root as the working directory,
    // but be independent of it anyway.
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("ui-test.lock")
}

#[cfg(test)]
mod tests {
    #[test]
    fn ui_test_lock_is_reentrant_across_handles() {
        // Two acquisitions in sequence (the same process, different
        // handles) must serialize: if this ever deadlocks, the file
        // lock does not work as the facility assumes.
        let a = super::UiTestLock::acquire();
        drop(a);
        let b = super::UiTestLock::acquire();
        drop(b);
    }
}


// ---------------------------------------------------------------------------
// The walk-semantics settings store shared by the settings tests: expiring
// records carry a day, `save` prunes them (walk's IniFileSettings does the
// same with real dates).
// ---------------------------------------------------------------------------

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use xui::settings::SettingsStore;

/// walk's store semantics in memory: expiring records carry a day
/// and `save` prunes them, as `IniFileSettings.Save` does.
#[derive(Clone)]
// Per-binary usage varies: the contract test never seeds or
// dumps, the lifecycle test never round-trips through the trait.
#[allow(dead_code)]
pub struct MemoryStore {
    inner: Rc<Inner>,
}

#[allow(dead_code)]
struct Inner {
    records: RefCell<HashMap<String, (String, Option<i64>)>>,
    expire: Cell<Duration>,
    /// Set by the test to inject a "today" for expiry.
    today: Cell<i64>,
}

#[allow(dead_code)]
impl MemoryStore {
    pub fn new() -> MemoryStore {
        MemoryStore {
            inner: Rc::new(Inner {
                records: RefCell::new(HashMap::new()),
                expire: Cell::new(Duration::ZERO),
                today: Cell::new(1_000),
            }),
        }
    }

    /// Seeds an expiring record as of `day` (walk's timestamps are
    /// date-only; only the test needs to backdate them).
    pub fn seed_expiring(&self, key: &str, value: &str, day: i64) {
        self.inner
            .records
            .borrow_mut()
            .insert(key.to_string(), (value.to_string(), Some(day)));
    }

    /// Seeds any record with an optional backdated day (test
    /// setup: geometry uses `None`, expiring keys a past day).
    pub fn seed(&self, key: &str, value: &str, day: Option<i64>) {
        self.inner
            .records
            .borrow_mut()
            .insert(key.to_string(), (value.to_string(), day));
    }

    /// Everything stored, sorted by key (what a `save` would keep
    /// after pruning).
    pub fn dump(&self) -> Vec<(String, String)> {
        let mut entries: Vec<(String, String)> = self
            .inner
            .records
            .borrow()
            .iter()
            .map(|(key, (value, _))| (key.clone(), value.clone()))
            .collect();
        entries.sort();
        entries
    }

    pub fn has(&self, key: &str) -> bool {
        self.inner.records.borrow().contains_key(key)
    }

    fn expired_at_save(&self, timestamp: i64, expire: Duration) -> bool {
        // Timestamps are days; the window is a Duration — compare
        // in seconds (walk compares time.Since to the duration).
        let age_days = self.inner.today.get() - timestamp;
        expire > Duration::ZERO && (age_days.max(0) as u64).saturating_mul(86_400) >= expire.as_secs()
    }
}

impl SettingsStore for MemoryStore {
    fn get(&self, key: &str) -> Option<String> {
        self.inner
            .records
            .borrow()
            .get(key)
            .map(|(value, _)| value.clone())
    }

    fn put(&self, key: &str, value: &str) -> xui::Result<()> {
        self.inner
            .records
            .borrow_mut()
            .insert(key.to_string(), (value.to_string(), None));
        Ok(())
    }

    fn put_expiring(&self, key: &str, value: &str) -> xui::Result<()> {
        let day = self.inner.today.get();
        self.inner
            .records
            .borrow_mut()
            .insert(key.to_string(), (value.to_string(), Some(day)));
        Ok(())
    }

    fn remove(&self, key: &str) {
        self.inner.records.borrow_mut().remove(key);
    }

    fn expire_duration(&self) -> Duration {
        self.inner.expire.get()
    }

    fn set_expire_duration(&self, duration: Duration) {
        self.inner.expire.set(duration);
    }

    fn load(&self) -> xui::Result<()> {
        Ok(())
    }

    fn save(&self) -> xui::Result<()> {
        // walk's IniFileSettings.Save drops expired records when
        // writing; the memory store models that by pruning.
        let expire = self.inner.expire.get();
        let today = self.inner.today.get();
        let expired: Vec<String> = self
            .inner
            .records
            .borrow()
            .iter()
            .filter(|(_, (_, timestamp))| {
                timestamp
                    .map(|day| self.expired_at_save(day, expire))
                    .unwrap_or(false)
            })
            .map(|(key, _)| key.clone())
            .collect();
        let _ = today;
        for key in expired {
            self.inner.records.borrow_mut().remove(&key);
        }
        Ok(())
    }
}
