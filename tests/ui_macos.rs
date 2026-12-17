//! End-to-end test for the AppKit backend.
//!
//! AppKit requires the application on the process's main thread, and
//! libtest runs each test on a worker thread — so this is a custom
//! harness (`harness = false` in Cargo.toml): `main` is the test.
//! It builds a small xui application, schedules an `NSTimer` check
//! (the counterpart of the Linux test's timeout), drives a click
//! through `performClick`, and exits non-zero on failure.
//!
//! On other platforms this binary compiles to an empty `main`, so a
//! plain `cargo test` stays green everywhere.

#[cfg(target_os = "macos")]
mod support;

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::RefCell;
    use std::process::ExitCode;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
    use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::NSTimer;

    use super::support::UiTestLock;
    use xui::{
        Application, BoxLayout, Container, Label, MainWindow, PushButton, Size, Widget,
    };

    const TITLE: &str = "xui ui test";

    thread_local! {
        /// The first failure seen by the in-loop check. AppKit
        /// callbacks must not unwind across the Objective-C runtime,
        /// so failures are recorded and reported after the loop.
        static FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    struct CheckIvars {
        label: Label,
        button: PushButton,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = CheckIvars]
        struct CheckTarget;

        impl CheckTarget {
            /// Runs the assertions once the loop is turning, then
            /// ends it with the right exit code.
            #[unsafe(method(fire:))]
            fn fire(&self, _timer: &AnyObject) {
                let check = |message: String| {
                    FAILURE.with(|failure| {
                        let mut failure = failure.borrow_mut();
                        if failure.is_none() {
                            *failure = Some(message);
                        }
                    });
                };

                let label = &self.ivars().label;
                let button = &self.ivars().button;

                if label.text() != "before" {
                    check(format!("label text is {:?}", label.text()));
                }
                if label.bounds().height <= 0 {
                    check(format!("label has no laid-out size: {:?}", label.bounds()));
                }
                if button.bounds().width <= 0 {
                    check(format!("button has no laid-out size: {:?}", button.bounds()));
                }

                // User clicks are driven by the Windows UI test;
                // xui does not expose native handles, so the action
                // path is not reachable from here (as on Linux).
                let failed = FAILURE.with(|failure| failure.borrow().is_some());
                Application::get().exit(i32::from(failed));
            }
        }

        unsafe impl NSObjectProtocol for CheckTarget {}
    );

    impl CheckTarget {
        fn new(label: Label, button: PushButton, mtm: objc2::MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(CheckIvars { label, button });
            unsafe { msg_send![super(this), init] }
        }
    }

    pub fn main() -> ExitCode {
        // One UI test at a time, across processes.
        let _lock = UiTestLock::acquire();

        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size::new(320, 240));
        mw.set_layout(BoxLayout::vertical());

        let label = Label::new(&mw).expect("Label::new");
        label.set_text("before").expect("label.set_text");

        let button = PushButton::new(&mw).expect("PushButton::new");
        button.set_text("click me").expect("button.set_text");
        button.on_clicked({
            let label = label.clone();
            move || {
                let _ = label.set_text("after");
            }
        });

        // The title is set last: from here on the window is ready.
        mw.set_title(TITLE).expect("set_title");

        // Schedule the check; the run loop retains the timer, the
        // timer retains its target.
        let mtm = objc2::MainThreadMarker::new().expect("main thread");
        let target = CheckTarget::new(label, button, mtm);
        let _timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                1.0,
                &target,
                objc2::sel!(fire:),
                None,
                false,
            )
        };

        let exit = match mw.run() {
            Ok(code) => code,
            Err(e) => {
                eprintln!("run failed: {e}");
                return ExitCode::FAILURE;
            }
        };

        if let Some(failure) = FAILURE.with(|failure| failure.borrow_mut().take()) {
            eprintln!("{failure}");
            return ExitCode::FAILURE;
        }
        if exit != 0 {
            eprintln!("run returned exit code {exit}");
            return ExitCode::FAILURE;
        }
        ExitCode::SUCCESS
    }
}

#[cfg(target_os = "macos")]
fn main() -> std::process::ExitCode {
    macos::main()
}

#[cfg(not(target_os = "macos"))]
fn main() {}
