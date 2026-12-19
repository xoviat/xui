//! The browser widget: a native web view behind xui's seam,
//! port of walk's `WebView` shape with a modern API. walk hosts
//! the IE ActiveX control; xui hosts WebView2 on Windows and
//! WebKitGTK 6 on Linux, and returns [`Error::Unsupported`] on
//! macOS (a slot for a future WKWebView).
//!
//! Opt-in with `--features webview`: the feature pulls in
//! `webview2-com` (Windows), `webkit6` (Linux) and `url` (for
//! [`WebView::navigate_to_file`]). System requirements are
//! documented in the README — the WebView2 Runtime on Windows,
//! the WebKitGTK package on Linux.
//!
//! Construction is asynchronous on Windows (WebView2 initializes
//! in the background): [`WebView::new`] returns with the widget
//! in [`WebViewPhase::Initializing`], navigation requests queue
//! until the engine is ready, and [`WebViewPhase::Failed`] with
//! [`navigation_error`](WebView::navigation_error) reports a
//! missing runtime. A successful [`navigate`](WebView::navigate)
//! means the request was *accepted* — the document load reports
//! through [`navigation_completed`](WebView::navigation_completed)
//! or [`navigation_failed`](WebView::navigation_failed).

use std::cell::RefCell;
use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::{Error, Result};
use crate::event::PayloadEvent;
use crate::sys;

/// Where the engine is in its lifecycle (walk has no
/// counterpart: its IE control is created synchronously).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewPhase {
    /// The engine is starting (WebView2 initializes
    /// asynchronously); navigation requests queue.
    Initializing,
    /// Ready: navigation requests go straight to the engine.
    Ready,
    /// Initialization failed — see
    /// [`navigation_error`](WebView::navigation_error) (the
    /// WebView2 Runtime missing is the usual cause on Windows).
    Failed,
}

/// The grouped browser state a [`Core`] carries (REVIEW: grouped
/// per-kind state, events included).
pub(crate) struct WebViewState {
    pub(crate) uri: RefCell<String>,
    pub(crate) title: RefCell<String>,
    pub(crate) phase: RefCell<WebViewPhase>,
    pub(crate) error: RefCell<Option<String>>,
    pub(crate) navigation_completed: PayloadEvent<String>,
    pub(crate) navigation_failed: PayloadEvent<String>,
}

impl WebViewState {
    pub(crate) fn new() -> Self {
        Self {
            uri: RefCell::new(String::new()),
            title: RefCell::new(String::new()),
            phase: RefCell::new(WebViewPhase::Initializing),
            error: RefCell::new(None),
            navigation_completed: PayloadEvent::new(),
            navigation_failed: PayloadEvent::new(),
        }
    }
}

/// A native browser view, port of walk's `WebView` (walk's IE
/// surface — URL changed, navigating/navigated, downloads — is
/// reshaped here into navigate/complete/fail with a lifecycle
/// phase; browser chrome and downloads stay out of scope).
#[derive(Clone)]
pub struct WebView(pub(crate) Rc<Core>);

impl WebView {
    /// Creates a browser view as a child of `parent` and starts
    /// the engine (asynchronously on Windows).
    pub fn new(parent: &dyn Container) -> Result<WebView> {
        let core = crate::widgets::create_child(
            Kind::WebView,
            parent.core(),
            crate::layout::Orientation::Horizontal,
        )?;
        sys::webview_create(core.id)?;
        parent.add_child(&core)?;
        Ok(WebView(core))
    }

    /// Navigates to `uri` — accepted, not necessarily loaded:
    /// completion reports through
    /// [`navigation_completed`](Self::navigation_completed),
    /// failure through [`navigation_failed`](Self::navigation_failed).
    /// Before the engine is ready the request queues (walk's
    /// `SetURL` sets the IE control's URL directly).
    pub fn navigate(&self, uri: &str) -> Result<()> {
        if uri.trim().is_empty() {
            return Err(Error::Invalid("empty web view uri".into()));
        }
        sys::webview_navigate(self.0.id, uri)
    }

    /// Navigates to a local file through a properly escaped
    /// absolute `file:` URI (the PDF use case — the application
    /// never concatenates URI strings itself).
    pub fn navigate_to_file(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let path = path.as_ref();
        let uri = url::Url::from_file_path(path).map_err(|()| {
            Error::Invalid(format!(
                "not an absolute file path: {}",
                path.display()
            ))
        })?;
        self.navigate(uri.as_str())
    }

    /// Shows `html` directly (walk has no counterpart; the
    /// engines call it NavigateToString/LoadHtml).
    pub fn load_html(&self, html: &str) -> Result<()> {
        sys::webview_load_html(self.0.id, html)
    }

    /// The engine's lifecycle phase.
    pub fn phase(&self) -> WebViewPhase {
        self.0.webview.borrow().phase.borrow().clone()
    }

    /// The current document URI (updated by the engine as
    /// navigation proceeds; walk's `URL` property).
    pub fn uri(&self) -> String {
        self.0.webview.borrow().uri.borrow().clone()
    }

    /// The current document title (walk has no counterpart).
    pub fn title(&self) -> String {
        self.0.webview.borrow().title.borrow().clone()
    }

    /// Why initialization or the last navigation failed, if it
    /// did (read after [`navigation_failed`](Self::navigation_failed)
    /// or from [`WebViewPhase::Failed`]).
    pub fn navigation_error(&self) -> Option<String> {
        self.0.webview.borrow().error.borrow().clone()
    }

    /// Published when a navigation finishes successfully
    /// (walk's `DocumentCompleted`).
    pub fn navigation_completed(&self) -> PayloadEvent<String> {
        self.0.webview.borrow().navigation_completed.clone()
    }

    /// Convenience for [`navigation_completed`](Self::navigation_completed);
    /// the handler receives the document URI.
    pub fn on_navigation_completed<F: Fn(&String) + 'static>(&self, handler: F) {
        self.0.webview.borrow().navigation_completed.attach(handler);
    }

    /// Published when initialization or a navigation fails
    /// (walk's `NavigatedError`).
    pub fn navigation_failed(&self) -> PayloadEvent<String> {
        self.0.webview.borrow().navigation_failed.clone()
    }

    /// Convenience for [`navigation_failed`](Self::navigation_failed);
    /// the handler receives the failure's message.
    pub fn on_navigation_failed<F: Fn(&String) + 'static>(&self, handler: F) {
        self.0.webview.borrow().navigation_failed.attach(handler);
    }
}

impl crate::core::sealed::Sealed for WebView {}

impl Widget for WebView {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}
