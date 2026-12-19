//! The `SettingsStore` contract and the install plumbing — the
//! library's half of walk's settings story. The INI backend lives
//! in the settings example (see its header); the semantics a
//! backend must provide (walk's) are exercised through the memory
//! store below, which is also what the lifecycle test uses.
//!
//! This test is portable on purpose: no UI, no files — it runs on
//! every platform's CI job, including macOS.

use std::rc::Rc;
use std::time::Duration;

use support::MemoryStore;
use xui::settings::{current, set_settings, SettingsStore};

mod support;

#[test]
fn install_and_replace_the_store() {
    let store = MemoryStore::new();
    store.put("mainWindow", "100 50 640 480").expect("put");
    set_settings(store.clone());
    let installed = current().expect("installed");
    assert_eq!(
        installed.get("mainWindow").as_deref(),
        Some("100 50 640 480"),
        "the installed store answers"
    );

    // A second install replaces the first (walk's SetSettings).
    let other = MemoryStore::new();
    other.put("mainWindow", "replaced").expect("put");
    set_settings(other);
    assert_eq!(
        current().expect("installed").get("mainWindow").as_deref(),
        Some("replaced"),
        "the store swaps"
    );
}

#[test]
fn walk_store_semantics_via_the_trait() {
    let store = MemoryStore::new();

    // get/put/remove round-trip through the trait object a hook
    // would hold.
    store.put("k", "v").expect("put");
    let shared: Rc<dyn SettingsStore> = Rc::new(store.clone());
    assert_eq!(shared.get("k").as_deref(), Some("v"), "trait dispatch");
    store.put_expiring("gone", "soon").expect("put_expiring");
    store.remove("k");
    assert!(store.get("k").is_none(), "removed");
    assert!(store.get("missing").is_none(), "absent");

    // Expiry: a record older than the window is dropped at save,
    // a fresh one stays (walk's PutExpiring + ExpireDuration +
    // IniFileSettings.Save).
    store.set_expire_duration(Duration::from_secs(86_400));
    store.seed_expiring("stale", "old", 900); // today=1000 → 100 days old
    store.put_expiring("fresh", "new").expect("fresh");
    store.save().expect("save");
    assert!(!store.has("stale"), "expired record dropped at save");
    assert!(store.has("fresh"), "fresh record kept");
}
