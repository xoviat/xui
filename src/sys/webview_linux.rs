//! WebKitGTK 6 hosting — REVIEW: browser hosting as its own
//! backend module; WebKitGTK 6 matches xui's GTK4 stack (wry
//! would drag in GTK3 — no second toolkit). The view sits
//! directly in xui's `Fixed` hierarchy, so GTK does the
//! allocation and there are no controller bounds to mirror.
//! Every callback validates the host's generation (stage-41)
//! before touching the `Core`, and the engine registry holds
//! weak widget references so the portable tree stays the owner.

use std::cell::RefCell;
use std::collections::HashMap;

use gtk4::prelude::*;
use webkit6::prelude::*;

use crate::error::{Error, Result};
use crate::sys::{lookup, NativeId};
use crate::webview::WebViewPhase;

struct Engine {
    view: gtk4::glib::object::WeakRef<webkit6::WebView>,
}

thread_local! {
    static ENGINES: RefCell<HashMap<NativeId, Engine>> = RefCell::new(HashMap::new());
}

/// The widget `create_widget(Kind::WebView, ...)` installs in the
/// parent's `Fixed` — WebKit's view directly in xui's hierarchy.
pub(crate) fn new_widget() -> gtk4::Widget {
    webkit6::WebView::new().upcast()
}

/// Wires the engine for the host: property/load signals publish
/// through the portable state. GTK creates the view
/// synchronously, so the phase goes straight to `Ready` (walk's
/// IE is synchronous too; only WebView2 initializes in the
/// background).
pub(crate) fn start(host: NativeId) -> Result<()> {
    let core = lookup(host).ok_or_else(|| Error::Invalid("webview host is gone".into()))?;
    let generation = core.generation;
    let view = match super::linux::widget(host)?.downcast::<webkit6::WebView>() {
        Ok(view) => view,
        Err(_) => return Err(Error::Invalid("host is not a web view".into())),
    };

    // The URI and title properties feed the portable state; the
    // closures hold weak references (no signal/widget cycle).
    let for_uri = view.downgrade();
    view.connect_notify_local(Some("uri"), move |_, _| {
        if let Some(view) = for_uri.upgrade()
            && let Some(uri) = view.uri()
        {
            with_core(host, generation, |core| {
                core.webview.borrow().uri.replace(uri.to_string());
            });
        }
    });
    let for_title = view.downgrade();
    view.connect_notify_local(Some("title"), move |_, _| {
        if let Some(view) = for_title.upgrade()
            && let Some(title) = view.title()
        {
            with_core(host, generation, |core| {
                core.webview.borrow().title.replace(title.to_string());
            });
        }
    });

    view.connect_load_changed(move |_, event| {
        if event == webkit6::LoadEvent::Finished {
            with_core(host, generation, |core| {
                // The payload is the document URI — the `uri`
                // property notify keeps it fresh.
                let (completed, uri) = {
                    let state = core.webview.borrow();
                    (
                        state.navigation_completed.clone(),
                        state.uri.borrow().clone(),
                    )
                };
                completed.publish(uri);
            });
        }
    });
    view.connect_load_failed(move |_, _event, uri, error| {
        with_core(host, generation, |core| {
            let (failed, message) = {
                let state = core.webview.borrow();
                let message = format!("navigation to {uri} failed: {error}");
                *state.error.borrow_mut() = Some(message.clone());
                (state.navigation_failed.clone(), message)
            };
            failed.publish(message);
        });
        // Not handled: WebKit's default handling stands.
        false
    });

    ENGINES.with(|engines| {
        engines.borrow_mut().insert(
            host,
            Engine {
                view: view.downgrade(),
            },
        );
    });
    with_core(host, generation, |core| {
        core.webview.borrow().phase.replace(WebViewPhase::Ready);
    });
    Ok(())
}

pub(crate) fn navigate(id: NativeId, uri: &str) -> Result<()> {
    with_engine(id, |view| view.load_uri(uri))
        .ok_or_else(|| Error::Invalid("webview engine is not ready".into()))
}

pub(crate) fn load_html(id: NativeId, html: &str) -> Result<()> {
    with_engine(id, |view| view.load_html(html, None))
        .ok_or_else(|| Error::Invalid("webview engine is not ready".into()))
}

/// The window with this id is gone: drop the engine (REVIEW:
/// removal paths for id-keyed maps).
pub(crate) fn forget_engine(id: NativeId) {
    // try_with: this runs from `Core::drop`, which can arrive
    // while thread locals are already tearing down.
    let _ = ENGINES.try_with(|engines| engines.borrow_mut().remove(&id));
}

fn with_engine<R>(id: NativeId, f: impl FnOnce(&webkit6::WebView) -> R) -> Option<R> {
    let weak = ENGINES
        .with(|engines| engines.borrow().get(&id).map(|engine| engine.view.clone()))?;
    let view = weak.upgrade()?;
    Some(f(&view))
}

fn with_core(host: NativeId, generation: u32, f: impl FnOnce(&crate::core::Core)) {
    // Generation check (stage-41): a late signal for a destroyed
    // host must not touch the window that reused the id.
    if let Some(core) = lookup(host).filter(|core| core.generation == generation) {
        f(&core);
    }
}
