//! WebView lifecycle test (Windows): inline HTML completes,
//! `navigate_to_file` produces an escaped `file:` URI, a resize
//! and hide/show keep the engine alive, and destroying while a
//! load is in flight is clean. No remote websites — inline HTML
//! and a local fixture only (REVIEW).

#![cfg(all(feature = "webview", target_os = "windows"))]

mod support;

use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, BoxLayout, Container, MainWindow, Size96, WebView, Widget};

#[test]
fn webview_lifecycle_without_network() {
    let _lock = UiTestLock::acquire();

    // A local fixture with a space and a non-ASCII character —
    // the file: URI must escape both (REVIEW: URI escaping).
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/ui-test");
    std::fs::create_dir_all(&dir).expect("ui-test dir");
    let fixture = dir.join("webview fixture é.html");
    std::fs::write(&fixture, "<html><body>fixture</body></html>").expect("fixture");

    // Keep the browser profile inside the build tree: the
    // user's data directory is not writable in every test
    // environment (AppData is restricted in sandboxes), and
    // `env::set_var` is unsafe in edition 2024 — the test
    // process is single-purpose.
    unsafe {
        std::env::set_var(
            "XUI_WEBVIEW_USER_DATA",
            dir.join("webview-profile"),
        );
    }

    let (tx, rx) = mpsc::channel::<String>();

    let app = thread::spawn(move || -> xui::Result<()> {
        let outcome = (|| -> xui::Result<()> {
        let mw = MainWindow::new()?;
        // Title before the browser: if WebView construction
        // fails, the window still exists for the test thread
        // to find, and the stage timeout joins this thread to
        // report the error.
        mw.set_title("webview test")?;
        mw.set_size(Size96::new(480, 360));
        mw.set_layout(BoxLayout::vertical());

        let view = WebView::new(&mw)?;

        // The state machine: each completion drives the next
        // step and reports through the channel — the test
        // thread cannot touch `Rc` handles. The handler reads
        // the view through its own clone (the receiver borrow
        // of `on_navigation_completed` must not overlap the
        // capture).
        let step = std::cell::Cell::new(0u32);
        let reader = view.clone();
        {
            let tx = tx.clone();
            let mw = mw.clone();
            let fixture = fixture.clone();
            view.on_navigation_completed(move |_| match step.get() {
                0 => {
                    let _ = tx.send("html1".into());
                    step.set(1);
                    let _ = reader.navigate_to_file(&fixture);
                }
                1 => {
                    let _ = tx.send(format!("file {}", reader.uri()));
                    step.set(2);
                    // Resize mid-session: the controller must
                    // follow the host's client area (REVIEW).
                    mw.set_size(Size96::new(520, 400));
                    let _ = reader.load_html("<html><body>two</body></html>");
                }
                2 => {
                    let _ = tx.send("resized".into());
                    step.set(3);
                    // Hide/show keeps the engine usable
                    // (REVIEW: visibility needs the native op).
                    reader.set_visible(false);
                    reader.set_visible(true);
                    let _ = reader.load_html("<html><body>three</body></html>");
                }
                _ => {
                    let _ = tx.send("lifecycle".into());
                    // Destroy while the next load is in flight
                    // (REVIEW: destruction while loading).
                    let _ = reader.load_html("<html><body>never seen</body></html>");
                    Application::get().exit(0);
                }
            });
        }

        // Queued while WebView2 initializes (REVIEW: the
        // friendlier choice) — it still completes.
        view.load_html("<html><body><h1>xui</h1></body></html>")?;
        mw.run()?;
        Ok(())
        })();
        if let Err(error) = &outcome {
            // libtest shows this with the failed test's output —
            // the stage panics above reference it.
            eprintln!("webview app thread failed: {error}");
        }
        outcome
    });

    let window = support::Window::wait_for_title("webview test", Duration::from_secs(15));
    window.wait_visible(Duration::from_secs(5));

    // Every stage: on timeout or mismatch, close the window and
    // join the app thread — its `Result` explains the failure
    // (a bare title timeout hides why the browser never ran).
    let stage = |wanted: &str| -> String {
        match rx.recv_timeout(Duration::from_secs(30)) {
            Ok(got) => {
                assert_eq!(got, wanted, "stage {wanted}");
                got
            }
            Err(error) => {
                window.close();
                panic!("stage {wanted}: {error} (the app thread's own error is above)");
            }
        }
    };

    // Stage 1: inline HTML completed.
    stage("html1");
    // Stage 2: the local fixture's escaped file: URI.
    let file = match rx.recv_timeout(Duration::from_secs(30)) {
        Ok(got) => got,
        Err(error) => {
            window.close();
            panic!("stage file uri: {error} (the app thread's own error is above)");
        }
    };
    // The stage message is "file <uri>" — judge the URI itself.
    let uri = file.strip_prefix("file ").unwrap_or(&file);
    assert!(uri.starts_with("file:"), "file uri, got {uri}");
    assert!(uri.contains("%20"), "space escaped, got {uri}");
    assert!(!uri.contains(' '), "no raw space in the uri, got {uri}");
    assert!(uri.contains("%C3%A9"), "unicode escaped, got {uri}");
    // Stages 3 and 4: resize and hide/show kept the engine
    // usable, then the self-destruction with a load in flight.
    stage("resized");
    stage("lifecycle");

    // The application exits itself after the last stage; the
    // join proves the loop ended with the load in flight.
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
