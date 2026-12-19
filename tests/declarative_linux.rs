//! Declarative-layer test for the GTK backend: builds the declared
//! tree in-process, checks typed lookup and the portable common
//! options, the events attached after build, and the build-failure
//! errors. Bounds-dependent behavior (min/max/alignment/stretch) is
//! pinned natively by `declarative_windows.rs`; this file covers
//! the portable contracts on the second backend. User clicks are a
//! Windows-only stage limit, so the `clicked` event is attached
//! here but only driven on Windows.

#![cfg(target_os = "linux")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::declarative as d;
use xui::{Application, Color, Size96, Widget};

const TITLE: &str = "xui declarative test";

#[test]
fn declarative_build_lookup_options_and_events() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        // Failure cases first: a duplicate name fails the build and
        // the partially built tree is dropped with it.
        let failed = d::MainWindow::new("rollback")
            .children(vec![
                d::Label::new("dup", "a").into(),
                d::Label::new("dup", "b").into(),
            ])
            .build();
        match failed {
            Ok(_) => panic!("a duplicate name must fail the build"),
            Err(err) => {
                let message = err.to_string();
                assert!(
                    message.contains("duplicate"),
                    "unexpected error: {message}"
                );
            }
        }

        // The escape hatch: a custom child builds anything the
        // widget API accepts, with no `Child` variant for it.
        struct Probe(std::rc::Rc<std::cell::Cell<bool>>);
        impl d::CustomChild for Probe {
            fn build_child(self: Box<Self>, parent: &dyn xui::Container) -> xui::Result<()> {
                let label = xui::Label::new(parent)?;
                label.set_text("custom built")?;
                self.0.set(true);
                Ok(())
            }
        }
        let built = std::rc::Rc::new(std::cell::Cell::new(false));

        let ui = d::MainWindow::new(TITLE)
            .size(Size96::new(320, 400))
            .layout(d::Layout::vbox().spacing(6))
            .children(vec![
                d::Label::new("status", "declared").into(),
                d::Label::new("secret", "secret").visible(false).into(),
                d::LineEdit::new("input", "typed").into(),
                d::PushButton::new("go", "go").into(),
                d::CheckBox::new("flag", "flag").enabled(false).into(),
                d::Slider::new("slide").range(0, 10).value(5).into(),
                d::ProgressBar::new("bar").range(0, 100).value(40).into(),
                d::CustomWidgetDecl::new("drawn", |canvas, bounds| {
                    canvas.fill_rect(bounds, Color::RED);
                })
                .into(),
                d::Child::Custom(Box::new(Probe(built.clone()))),
            ])
            .build()
            .expect("declarative build");
        assert!(built.get(), "the custom child built");

        // Typed lookup: unknown names and kind mismatches are
        // errors, not panics.
        let status = ui.label("status").expect("status lookup");
        assert!(
            ui.label("missing").is_err(),
            "an unknown name must fail lookup"
        );
        assert!(
            ui.label("go").is_err(),
            "a type mismatch must fail lookup (go is a push button)"
        );

        // The portable common options took effect.
        let hidden = ui.label("secret").expect("hidden lookup");
        assert!(!hidden.visible(), "visible(false) not applied");
        let flag = ui.check_box("flag").expect("flag lookup");
        assert!(!flag.enabled(), "enabled(false) not applied");

        // Type-specific properties round-trip.
        let slide = ui.slider("slide").expect("slider lookup");
        assert_eq!(slide.value(), 5, "slider value");
        let bar = ui.progress_bar("bar").expect("progress lookup");
        assert_eq!(bar.value(), 40, "progress value");

        // Events attach after build; the programmatic text change
        // fires exactly once. (The `clicked` handler attaches too,
        // but only a user click raises it — Windows drives that.)
        ui.line_edit("input")
            .expect("input lookup")
            .on_text_changed({
                let status = status.clone();
                move || {
                    let _ = status.set_text("edited");
                }
            });
        ui.push_button("go")
            .expect("go lookup")
            .on_clicked({
                let status = status.clone();
                move || {
                    let _ = status.set_text("clicked");
                }
            });

        let input = ui.line_edit("input").expect("input lookup");
        input.set_text("changed").expect("input.set_text");
        assert_eq!(status.text(), "edited", "text_changed handler missed");

        // The window closes itself shortly after the loop starts,
        // so `run` returns without a step loop.
        let _ = gtk4::glib::timeout_add_local(Duration::from_millis(500), || {
            Application::get().exit(0);
            gtk4::glib::ControlFlow::Break
        });

        ui.run().expect("run")
    });

    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0, "run returned a failure");
}
