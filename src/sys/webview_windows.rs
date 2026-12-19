//! WebView2 hosting — REVIEW: browser hosting as its own backend
//! module so none of this grows `windows.rs`. The portable
//! `WebView` reaches it through the `webview_*` seam.
//!
//! Every asynchronous callback re-checks the host's generation
//! before touching the `Core` (the stage-41 rule: a destroyed
//! window's native id can be reused), and `webview2-com`'s
//! `windows` 0.62 types never leave this file — xui's own
//! `windows` 0.101 types live beside them for the plain Win32
//! calls, with no conversion between the generations (the
//! isolation the review prescribes).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;

use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DocumentTitleChangedEventHandler,
    NavigationCompletedEventHandler, SourceChangedEventHandler,
};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Input::KeyboardAndMouse::GetFocus;
use windows::Win32::UI::WindowsAndMessaging::{GetClassNameW, GetClientRect, GetParent};
use windows062::core::PCWSTR;
use windows062::Win32::Foundation::{HWND as Hwnd2, RECT as Rect2};

use crate::error::{Error, Result};
use crate::sys::{lookup, NativeId};
use crate::webview::WebViewPhase;

/// The host class registered in `ensure_window_classes` (the
/// name must match `WEBVIEW_CLASS` there — `focus_is_inside`
/// compares against it).
const HOST_CLASS: &str = "XUI_WebView_Class";

/// One engine per host window: the controller (bounds,
/// visibility, focus) and the view (navigation), plus the
/// generation the host had at creation — late callbacks
/// validate against it.
struct Engine {
    controller: ICoreWebView2Controller,
    webview: ICoreWebView2,
}

/// A navigation requested before the engine was ready (walk has
/// no counterpart: IE is created synchronously — REVIEW: queue
/// the initial request rather than erroring).
enum Request {
    Uri(String),
    Html(String),
}

thread_local! {
    /// One environment per UI thread/profile (REVIEW: sharing one
    /// environment when several WebViews exist).
    static ENVIRONMENT: RefCell<Option<ICoreWebView2Environment>> =
        const { RefCell::new(None) };
    static ENGINES: RefCell<HashMap<NativeId, Engine>> = RefCell::new(HashMap::new());
    static PENDING: RefCell<HashMap<NativeId, Vec<Request>>> = RefCell::new(HashMap::new());
}

/// Starts the engine for the host window — asynchronous by
/// design: `WebView::new` never blocks on a nested loop (REVIEW);
/// the phase moves to `Ready`/`Failed` when the callbacks land.
pub(crate) fn start(host: NativeId) -> Result<()> {
    let generation = lookup(host)
        .map(|core| core.generation)
        .ok_or_else(|| Error::Invalid("webview host is gone".into()))?;

    if let Some(environment) = ENVIRONMENT.with(|slot| slot.borrow().clone()) {
        create_controller(host, generation, &environment);
        return Ok(());
    }

    // WebView2 needs COM on the UI thread (0x800401F0 without
    // it). The thread keeps the initialization for its
    // lifetime — one UI thread, initialized once per WebView
    // created, released only with the thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }

    // A writable per-application default — never beside the
    // executable (REVIEW: profile directory policy). WebView2
    // creates the folder itself; `XUI_WEBVIEW_USER_DATA`
    // overrides it (REVIEW: applications get control of the
    // profile directory).
    let user_data = user_data_folder();
    let folder: Vec<u16> = user_data
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |error, environment| {
            match (error, environment) {
                (Ok(()), Some(environment)) => {
                    ENVIRONMENT.with(|slot| *slot.borrow_mut() = Some(environment.clone()));
                    create_controller(host, generation, &environment);
                }
                (Err(error), _) => fail(
                    host,
                    generation,
                    format!("WebView2 environment: {error} — is the WebView2 Runtime installed?"),
                ),
                (Ok(()), None) => fail(host, generation, "WebView2 environment: none created".into()),
            }
            Ok(())
        },
    ));
    unsafe {
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            PCWSTR(folder.as_ptr()),
            None::<&ICoreWebView2EnvironmentOptions>,
            &handler,
        )
        .map_err(|error| {
            Error::Platform(format!("CreateCoreWebView2EnvironmentWithOptions: {error}"))
        })?;
    }
    Ok(())
}

/// The environment answered (or already existed): create the
/// controller inside the host, wire the events, go `Ready` and
/// flush the queued navigations.
fn create_controller(host: NativeId, generation: u32, environment: &ICoreWebView2Environment) {
    let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
        move |error, controller| {
            let controller = match (error, controller) {
                (Ok(()), Some(controller)) => controller,
                (Err(error), _) => {
                    fail(host, generation, format!("WebView2 controller: {error}"));
                    return Ok(());
                }
                (Ok(()), None) => {
                    fail(host, generation, "WebView2 controller: none created".into());
                    return Ok(());
                }
            };
            let _ = set_controller_bounds(host, &controller);
            let _ = unsafe { controller.SetIsVisible(true) };
            let webview = match unsafe { controller.CoreWebView2() } {
                Ok(webview) => webview,
                Err(error) => {
                    fail(host, generation, format!("WebView2 view: {error}"));
                    return Ok(());
                }
            };
            // Insert before wiring: an initial SourceChanged can
            // arrive while the handlers register.
            ENGINES.with(|engines| {
                engines.borrow_mut().insert(
                    host,
                    Engine {
                        controller: controller.clone(),
                        webview: webview.clone(),
                    },
                );
            });
            register_events(host, generation, &webview);
            with_core(host, generation, |core| {
                core.webview.borrow().phase.replace(WebViewPhase::Ready);
            });
            let queued = PENDING
                .with(|pending| pending.borrow_mut().remove(&host))
                .unwrap_or_default();
            for request in queued {
                let _ = dispatch(host, request);
            }
            Ok(())
        },
    ));
    if let Err(error) = unsafe {
        environment.CreateCoreWebView2Controller(Hwnd2(host as *mut c_void), &handler)
    } {
        fail(
            host,
            generation,
            format!("CreateCoreWebView2Controller: {error}"),
        );
    }
}

/// Navigation completion, URI and title — each callback
/// re-validates the generation and publishes through the
/// portable state (cloning the event out first, so no state
/// borrow is held while handlers run).
fn register_events(host: NativeId, generation: u32, webview: &ICoreWebView2) {
    unsafe {
        let mut token = 0;
        let _ = webview.add_NavigationCompleted(
            &NavigationCompletedEventHandler::create(Box::new(move |_sender, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut success = windows062::core::BOOL::default();
                let _ = args.IsSuccess(&mut success);
                if success.as_bool() {
                    with_core(host, generation, |core| {
                        // The payload is the document URI — the
                        // SourceChanged handler keeps it fresh.
                        let (completed, uri) = {
                            let state = core.webview.borrow();
                            (
                                state.navigation_completed.clone(),
                                state.uri.borrow().clone(),
                            )
                        };
                        completed.publish(uri);
                    });
                } else {
                    let mut status = COREWEBVIEW2_WEB_ERROR_STATUS::default();
                    let _ = args.WebErrorStatus(&mut status);
                    with_core(host, generation, |core| {
                        let (failed, message) = {
                            let state = core.webview.borrow();
                            let message = format!("navigation failed ({status:?})");
                            *state.error.borrow_mut() = Some(message.clone());
                            (state.navigation_failed.clone(), message)
                        };
                        failed.publish(message);
                    });
                }
                Ok(())
            })),
            &mut token,
        );
        let _ = webview.add_SourceChanged(
            &SourceChangedEventHandler::create(Box::new(move |_sender, _args| {
                if let Some(uri) = read_string(webview_source, host) {
                    with_core(host, generation, |core| {
                        core.webview.borrow().uri.replace(uri);
                    });
                }
                Ok(())
            })),
            &mut token,
        );
        let _ = webview.add_DocumentTitleChanged(
            &DocumentTitleChangedEventHandler::create(Box::new(move |_sender, _args| {
                if let Some(title) = read_string(webview_title, host) {
                    with_core(host, generation, |core| {
                        core.webview.borrow().title.replace(title);
                    });
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

/// The view of a live engine (callbacks read through this).
fn engine_view(host: NativeId) -> Option<ICoreWebView2> {
    ENGINES.with(|engines| {
        engines
            .borrow()
            .get(&host)
            .map(|engine| engine.webview.clone())
    })
}

fn engine_controller(host: NativeId) -> Option<ICoreWebView2Controller> {
    ENGINES.with(|engines| {
        engines
            .borrow()
            .get(&host)
            .map(|engine| engine.controller.clone())
    })
}

/// Reads a string property (`Source`, `DocumentTitle`) through
/// the engine of `host`.
fn read_string(
    property: fn(&ICoreWebView2) -> Result<String>,
    host: NativeId,
) -> Option<String> {
    engine_view(host).and_then(|view| property(&view).ok())
}

fn webview_source(view: &ICoreWebView2) -> Result<String> {
    let mut source = windows062::core::PWSTR::default();
    unsafe { view.Source(&mut source) }
        .map_err(|error| Error::Platform(format!("Source: {error}")))?;
    Ok(webview2_com::take_pwstr(source))
}

fn webview_title(view: &ICoreWebView2) -> Result<String> {
    let mut title = windows062::core::PWSTR::default();
    unsafe { view.DocumentTitle(&mut title) }
        .map_err(|error| Error::Platform(format!("DocumentTitle: {error}")))?;
    Ok(webview2_com::take_pwstr(title))
}

fn with_core(host: NativeId, generation: u32, f: impl FnOnce(&crate::core::Core)) {
    // Generation check (REVIEW/stage-41): a late callback for a
    // destroyed host must not touch the window that reused the id.
    if let Some(core) = lookup(host).filter(|core| core.generation == generation) {
        f(&core);
    }
}

/// Initialization or creation failed: `Failed` phase plus the
/// actionable message, published as a navigation failure.
fn fail(host: NativeId, generation: u32, message: String) {
    with_core(host, generation, |core| {
        let (failed, payload) = {
            let state = core.webview.borrow();
            *state.error.borrow_mut() = Some(message.clone());
            state.phase.replace(WebViewPhase::Failed);
            (state.navigation_failed.clone(), message)
        };
        failed.publish(payload);
    });
}

fn set_controller_bounds(
    host: NativeId,
    controller: &ICoreWebView2Controller,
) -> windows062::core::Result<()> {
    let mut rect = RECT::default();
    unsafe {
        let _ = GetClientRect(HWND(host as *mut c_void), &mut rect);
        // The controller's bounds track the host's client area —
        // not merely the host HWND's position (REVIEW).
        controller.SetBounds(Rect2 {
            left: 0,
            top: 0,
            right: rect.right - rect.left,
            bottom: rect.bottom - rect.top,
        })
    }
}

/// Navigates to `uri`, queues it while initializing, or reports
/// the failure state (REVIEW: accepted ≠ loaded — completion
/// publishes through the portable events).
pub(crate) fn navigate(id: NativeId, uri: &str) -> Result<()> {
    dispatch(
        id,
        match phase(id)? {
            WebViewPhase::Ready => Request::Uri(uri.to_owned()),
            WebViewPhase::Failed => {
                return Err(Error::Platform(format!(
                    "cannot navigate: {}",
                    id_error(id).unwrap_or_else(|| "webview failed to initialize".into())
                )));
            }
            WebViewPhase::Initializing => {
                PENDING.with(|pending| {
                    pending
                        .borrow_mut()
                        .entry(id)
                        .or_default()
                        .push(Request::Uri(uri.to_owned()));
                });
                return Ok(());
            }
        },
    )
}

pub(crate) fn load_html(id: NativeId, html: &str) -> Result<()> {
    dispatch(
        id,
        match phase(id)? {
            WebViewPhase::Ready => Request::Html(html.to_owned()),
            WebViewPhase::Failed => {
                return Err(Error::Platform(format!(
                    "cannot load html: {}",
                    id_error(id).unwrap_or_else(|| "webview failed to initialize".into())
                )));
            }
            WebViewPhase::Initializing => {
                PENDING.with(|pending| {
                    pending
                        .borrow_mut()
                        .entry(id)
                        .or_default()
                        .push(Request::Html(html.to_owned()));
                });
                return Ok(());
            }
        },
    )
}

fn phase(id: NativeId) -> Result<WebViewPhase> {
    lookup(id)
        .map(|core| core.webview.borrow().phase.borrow().clone())
        .ok_or_else(|| Error::Invalid("webview is gone".into()))
}

fn id_error(id: NativeId) -> Option<String> {
    lookup(id).and_then(|core| core.webview.borrow().error.borrow().clone())
}

fn dispatch(host: NativeId, request: Request) -> Result<()> {
    match request {
        Request::Uri(uri) => {
            let wide: Vec<u16> = uri.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe { engine_view(host).ok_or_else(|| Error::Invalid("not ready".into()))?.Navigate(PCWSTR(wide.as_ptr())) }
                .map_err(|error| Error::Platform(format!("Navigate: {error}")))
        }
        Request::Html(html) => {
            let wide: Vec<u16> = html.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe { engine_view(host).ok_or_else(|| Error::Invalid("not ready".into()))?.NavigateToString(PCWSTR(wide.as_ptr())) }
                .map_err(|error| Error::Platform(format!("NavigateToString: {error}")))
        }
    }
}

/// The host was laid out: the controller follows the client area.
pub(crate) fn sync_bounds(id: NativeId) {
    if let Some(controller) = engine_controller(id) {
        let _ = set_controller_bounds(id, &controller);
    }
}

pub(crate) fn set_visible(id: NativeId, visible: bool) {
    if let Some(controller) = engine_controller(id) {
        let _ = unsafe { controller.SetIsVisible(visible) };
    }
}

/// The host took keyboard focus (`WM_SETFOCUS`): hand it to the
/// browser (REVIEW: focus needs the native operation).
pub(crate) fn on_focus(id: NativeId) {
    if let Some(controller) = engine_controller(id) {
        let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    }
}

/// The host is dying: close the controller (its callbacks stop
/// with it) and drop the queues (REVIEW: release before or
/// during host destruction).
pub(crate) fn shutdown(id: NativeId) {
    // try_with: this runs from `Core::drop`, which can arrive
    // while thread locals are already tearing down.
    let engine = ENGINES
        .try_with(|engines| engines.borrow_mut().remove(&id))
        .unwrap_or(None);
    if let Some(engine) = engine {
        let _ = unsafe { engine.controller.Close() };
    }
    let _ = PENDING.try_with(|pending| pending.borrow_mut().remove(&id));
}

/// Whether keyboard focus sits inside a browser host — the run
/// loop skips `IsDialogMessage` then, so browser shortcuts and
/// edit keys reach WebView2 instead of being eaten as dialog
/// keys (REVIEW: keyboard routing).
pub(crate) fn focus_is_inside() -> bool {
    unsafe {
        let mut current = GetFocus();
        while !current.0.is_null() {
            let mut class = [0u16; 64];
            let len = GetClassNameW(current, &mut class);
            if len > 0 && String::from_utf16_lossy(&class[..len as usize]) == HOST_CLASS {
                return true;
            }
            current = GetParent(current).unwrap_or_default();
        }
        false
    }
}

/// The writable per-application profile: `XUI_WEBVIEW_USER_DATA`
/// when set (the application's choice, and how the tests keep
/// the profile inside the build tree), else the user's data
/// directory + `xui-webview/<program>` — never beside the
/// executable (REVIEW: profile directory policy).
fn user_data_folder() -> PathBuf {
    if let Some(dir) = std::env::var_os("XUI_WEBVIEW_USER_DATA")
        && !dir.is_empty()
    {
        return PathBuf::from(dir);
    }
    let base = crate::settings::app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir().join("xui"));
    let app = std::env::current_exe()
        .ok()
        .and_then(|exe| {
            exe.file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "xui-app".to_string());
    base.join("xui-webview").join(app)
}
