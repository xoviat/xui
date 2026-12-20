//! End-to-end test for the AppKit backend.
//!
//! AppKit requires the application on the process's main thread, and
//! libtest runs each test on a worker thread — so this is a custom
//! harness (`harness = false` in Cargo.toml): `main` is the test.
//! It builds a small xui application and, from an `NSTimer` on the
//! running loop (the counterpart of the Linux test's timeout),
//! asserts the initial text and the laid-out bounds, then ends the
//! loop with `Application::exit`. User clicks are not driven here:
//! xui does not expose native handles, so — as on Linux — they are
//! covered by the Windows UI test.
//!
//! The cross-backend nested scenario (`support::scenario`) does not
//! run here yet: it needs `LineEdit`, which is still gated as
//! unsupported on macOS, so this test keeps to the initial text and
//! bounds it can build. The gap is a stage limit, recorded in the
//! README's support matrix.
//!
//! On other platforms this binary compiles to an empty `main`, so a
//! plain `cargo test` stays green everywhere.

#[cfg(target_os = "macos")]
mod support;

#[cfg(target_os = "macos")]
mod macos {
    use std::cell::{Cell, RefCell};
    use std::process::ExitCode;

    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol};
    use objc2::{DefinedClass, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::NSTimer;

    use super::support::UiTestLock;
    use xui::{
        msg_box, Application, BoxLayout, Container, CustomWidget, Error, ImageView, Label,
        LinkLabel, ListBox, LogView, MainWindow, MsgBoxStyle, PushButton, Size96, StatusBar,
        TextEdit, Widget,
    };

    const TITLE: &str = "xui ui test";

    thread_local! {
        /// The first failure seen by the in-loop check. AppKit
        /// callbacks must not unwind across the Objective-C runtime,
        /// so failures are recorded and reported after the loop.
        static FAILURE: RefCell<Option<String>> = const { RefCell::new(None) };
        /// Whether the check ran at all, and whether it asked the
        /// loop to end — read by the watchdog for its diagnosis.
        static CHECK_RAN: Cell<bool> = const { Cell::new(false) };
        static EXIT_CALLED: Cell<bool> = const { Cell::new(false) };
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
                CHECK_RAN.with(|ran| ran.set(true));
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
                EXIT_CALLED.with(|called| called.set(true));
                Application::get().exit(i32::from(failed));
            }
        }

        unsafe impl NSObjectProtocol for CheckTarget {}
    );

    /// Watchdog state: present only so the class has the same
    /// shape as the other `define_class!` types (an ivars-less
    /// class could not call `init` through `super`).
    #[derive(Default)]
    struct WatchdogIvars {
        _unused: Cell<bool>,
    }

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[ivars = WatchdogIvars]
        struct Watchdog;

        impl Watchdog {
            /// Kills a stuck test with a diagnosis instead of letting
            /// the CI step time out blind.
            #[unsafe(method(fire:))]
            fn fire(&self, _timer: &AnyObject) {
                eprintln!(
                    "watchdog: the UI test did not finish within 10s \
                     (check ran: {}, exit requested: {}, recorded failure: {:?})",
                    CHECK_RAN.with(|ran| ran.get()),
                    EXIT_CALLED.with(|called| called.get()),
                    FAILURE.with(|failure| failure.borrow().clone()),
                );
                std::process::exit(1);
            }
        }

        unsafe impl NSObjectProtocol for Watchdog {}
    );

    impl CheckTarget {
        fn new(label: Label, button: PushButton, mtm: objc2::MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(CheckIvars { label, button });
            unsafe { msg_send![super(this), init] }
        }
    }

    impl Watchdog {
        fn new(mtm: objc2::MainThreadMarker) -> Retained<Self> {
            let this = Self::alloc(mtm).set_ivars(WatchdogIvars::default());
            unsafe { msg_send![super(this), init] }
        }
    }

    pub fn main() -> ExitCode {
        // One UI test at a time, across processes.
        let _lock = UiTestLock::acquire();

        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(BoxLayout::vertical());

        // gh-6 gate: timers are not ported here. A valid
        // duration reaches the platform check and fails with
        // the exact Unsupported; an invalid one is rejected
        // before it.
        let timer = mw.start_timer(std::time::Duration::from_millis(50), || {});
        assert!(
            matches!(timer, Err(Error::Unsupported(_))),
            "start_timer must be Unsupported on macOS"
        );
        let invalid = mw.start_timer(std::time::Duration::ZERO, || {});
        assert!(
            matches!(invalid, Err(Error::Invalid(_))),
            "invalid intervals are rejected before the platform check"
        );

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

        // Stage gate: the self-drawn widget is not ported here yet
        // (see the module docs and the README support matrix).
        assert!(
            CustomWidget::new(&mw, |_, _| {}).is_err(),
            "CustomWidget must stay gated on macOS"
        );
        assert!(
            TextEdit::new(&mw).is_err(),
            "TextEdit must stay gated on macOS"
        );
        assert!(
            ListBox::new(&mw).is_err(),
            "ListBox must stay gated on macOS"
        );
        assert!(
            ImageView::new(&mw).is_err(),
            "ImageView must stay gated on macOS"
        );
        assert!(
            StatusBar::new(&mw).is_err(),
            "StatusBar must stay gated on macOS"
        );
        assert!(
            LogView::new(&mw).is_err(),
            "LogView must stay gated on macOS"
        );
        assert!(
            LinkLabel::new(&mw).is_err(),
            "LinkLabel must stay gated on macOS"
        );
        assert!(
            xui::Bitmap::new(10, 10).is_err(),
            "Bitmap must stay gated on macOS"
        );
        assert!(
            xui::TabWidget::new(&mw).is_err(),
            "TabWidget must stay gated on macOS"
        );
        assert!(
            xui::NumberEdit::new(&mw).is_err(),
            "NumberEdit must stay gated on macOS"
        );
        assert!(
            xui::ToolBar::new(&mw).is_err(),
            "ToolBar must stay gated on macOS"
        );
        assert!(
            msg_box("gate", "gate", MsgBoxStyle::OK).is_err(),
            "msg_box must stay gated on macOS"
        );
        assert!(
            label.set_accessible_name("gate").is_err(),
            "set_accessible_name must stay gated on macOS"
        );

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
        // The watchdog turns a hung run loop into a fast, explained
        // failure instead of a CI timeout.
        let watchdog = Watchdog::new(mtm);
        let _watchdog_timer = unsafe {
            NSTimer::scheduledTimerWithTimeInterval_target_selector_userInfo_repeats(
                10.0,
                &watchdog,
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
