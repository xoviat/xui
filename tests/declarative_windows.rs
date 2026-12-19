//! Declarative-layer test for the Windows backend: builds the
//! declared tree, checks typed lookup and every common option
//! against native window state, drives the events attached after
//! build with raw messages, and verifies failure cleanup (a failed
//! build leaves no window behind).

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::PBM_GETPOS;
use xui::declarative as d;
use xui::{Color, Container, Size, Size96, Widget};

const TITLE: &str = "xui declarative test";
const ROLLBACK_TITLE: &str = "xui declarative rollback";

/// `TBM_GETPOS`, which windows-rs does not generate (track bar
/// messages start at `WM_USER`).
const TBM_GETPOS: u32 = 1024;

/// The window's bounds, read until two consecutive reads agree
/// (up to two seconds): the first frames can still be laying out
/// while the test thread reads.
fn stable_bounds(window: &support::Window) -> (i32, i32, i32, i32) {
    let mut previous = window.screen_bounds();
    for _ in 0..100 {
        thread::sleep(Duration::from_millis(10));
        let current = window.screen_bounds();
        if current == previous {
            return current;
        }
        previous = current;
    }
    previous
}

#[test]
fn declarative_build_lookup_options_and_events() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    // The application runs on its own thread with its own message
    // loop; every portable call below happens there, like real use.
    let app = thread::spawn(|| {
        // Rollback: a duplicate name fails the build and the
        // partially built window is destroyed with it. This runs
        // before the main window exists, so the test thread can
        // only ever observe the aftermath.
        let failed = d::MainWindow::new(ROLLBACK_TITLE)
            .children(vec![
                d::Label::new("dup", "a").into(),
                d::Label::new("dup", "b").into(),
            ])
            .build();
        let err = match failed {
            Ok(_) => panic!("a duplicate name must fail the build"),
            Err(err) => err,
        };
        assert!(
            err.to_string().contains("duplicate"),
            "unexpected error: {err}"
        );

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
            .size(Size96::new(360, 560))
            .layout(d::Layout::vbox().spacing(6))
            .children(vec![
                d::Label::new("status", "declared").into(),
                d::Label::new("secret", "secret").visible(false).into(),
                d::LineEdit::new("input", "typed").into(),
                d::PushButton::new("go", "go").into(),
                d::Composite::new("panel")
                    .layout(d::Layout::hbox())
                    .child(d::Label::new("near", "near").alignment(xui::Alignment2D::HNearVNear))
                    .child(d::Label::new("center", "center"))
                    .into(),
                d::Composite::new("stretch")
                    .layout(d::Layout::hbox())
                    .child(d::PushButton::new("wide3", "wide3").stretch_factor(3))
                    .child(d::PushButton::new("wide1", "wide1"))
                    .into(),
                d::Label::new("floor", "floor")
                    .min_size(Size::new(0, 80))
                    .into(),
                d::CheckBox::new("flag", "flag").enabled(false).into(),
                d::Slider::new("slide").range(0, 10).value(5).into(),
                d::ProgressBar::new("bar").range(0, 100).value(40).into(),
                d::CustomWidgetDecl::new("drawn", |canvas, bounds| {
                    canvas.fill_rect(bounds, Color::RED);
                })
                .max_size(Size::new(0, 60))
                .into(),
                d::Child::Custom(Box::new(Probe(built.clone()))),
            ])
            .build()
            .expect("declarative build");
        assert!(built.get(), "the custom child built");

        // Lookup checks: unknown names and kind mismatches are
        // errors, not panics.
        assert!(ui.label("missing").is_err(), "unknown name must fail");
        assert!(
            ui.label("go").is_err(),
            "a type mismatch must fail (go is a push button)"
        );

        // Events attach after build, including cross-widget
        // references (both handlers write the status label).
        let status = ui.label("status").expect("status lookup");
        ui.line_edit("input").expect("input lookup").on_text_changed({
            let status = status.clone();
            move || {
                let _ = status.set_text("edited");
            }
        });
        ui.push_button("go").expect("go lookup").on_clicked(move || {
            let _ = status.set_text("clicked");
        });

        ui.run().expect("run")
    });

    let window = support::Window::wait_for_title(TITLE, Duration::from_secs(5));
    // `wait_visible` also guarantees the rollback attempt above has
    // finished: the main window is built after it.
    window.wait_visible(Duration::from_secs(5));

    // Rollback: the failed build's window is gone.
    assert!(
        support::Window::find_by_title(ROLLBACK_TITLE).is_none(),
        "the failed build left its window behind"
    );

    // Lookups and options took effect natively.
    let status = window
        .find_child_with_text("STATIC", "declared")
        .expect("status label");
    let hidden = window
        .find_child_with_text("STATIC", "secret")
        .expect("hidden label");
    assert!(!hidden.is_visible(), "visible(false) not applied");

    let flag = window
        .find_child_with_text("BUTTON", "flag")
        .expect("flag check box");
    assert!(!flag.is_enabled(), "enabled(false) not applied");

    let floor = window
        .find_child_with_text("STATIC", "floor")
        .expect("min-size label");
    // The minimum is asserted on the layout's main axis (a vertical
    // box sizes widths from the preferred size, as in walk); bounds
    // are read once stable because the first frames can still be
    // laying out.
    let (_, _, _, floor_height) = stable_bounds(&floor);
    assert!(floor_height >= 80, "min_size not applied: {floor_height}");

    // The greedy self-drawn widget wants all the remaining height;
    // its maximum clamps the growth. Box min/max sizes apply on the
    // layout's main axis (walk's boxLayoutItems sizes the cross
    // axis from the preferred size).
    let drawn = window
        .find_child("XUI_CustomWidget_Class")
        .expect("custom widget");
    let (_, _, _, drawn_height) = stable_bounds(&drawn);
    assert!(drawn_height <= 60, "max_size not applied: {drawn_height}");

    // Alignment: the near-aligned label hugs the left of its hbox
    // while the default-aligned one is centered in the rest.
    let near = window
        .find_child_with_text("STATIC", "near")
        .expect("near label");
    let center = window
        .find_child_with_text("STATIC", "center")
        .expect("center label");
    let (near_x, ..) = stable_bounds(&near);
    let (center_x, ..) = stable_bounds(&center);
    assert!(
        near_x < center_x,
        "alignment not applied: near at {near_x}, center at {center_x}"
    );

    // Stretch: the factor-3 button takes more of the excess than
    // the factor-1 one.
    let wide3 = window
        .find_child_with_text("BUTTON", "wide3")
        .expect("stretch3 button");
    let wide1 = window
        .find_child_with_text("BUTTON", "wide1")
        .expect("stretch1 button");
    let (_, _, wide3_width, _) = stable_bounds(&wide3);
    let (_, _, wide1_width, _) = stable_bounds(&wide1);
    assert!(
        wide3_width > wide1_width,
        "stretch_factor not applied: {wide3_width} vs {wide1_width}"
    );

    // Type-specific properties: range and value.
    let slider = window
        .find_child("msctls_trackbar32")
        .expect("slider window");
    assert_eq!(slider.send(TBM_GETPOS, 0, 0), 5, "slider value");
    let progress = window
        .find_child("msctls_progress32")
        .expect("progress bar window");
    assert_eq!(progress.send(PBM_GETPOS, 0, 0), 40, "progress value");

    // Events attached after build, driven natively.
    let input = window
        .find_child_with_text("EDIT", "typed")
        .expect("line edit");
    input.set_text("changed");
    assert_eq!(status.text(), "edited", "text_changed handler missed");

    let go = window
        .find_child_with_text("BUTTON", "go")
        .expect("go button");
    go.click();
    assert_eq!(status.text(), "clicked", "clicked handler missed");

    // WM_CLOSE ends the message loop; the thread returns the exit
    // code that `run` produced.
    window.close();
    let exit = app.join().expect("application thread panicked");
    assert_eq!(exit, 0);
}

/// What both spellings of the same tree must produce: the same
/// names resolving to the same texts, options and nesting, and the
/// same lookup errors.
fn assert_tree(ui: &xui::declarative::BuiltUi) {
    assert_eq!(ui.label("status").expect("status").text(), "declared");
    let flag = ui.check_box("flag").expect("flag");
    assert!(!flag.enabled(), "enabled(false) not applied");
    assert_eq!(ui.push_button("go").expect("go").text(), "go");
    let panel = ui.composite("panel").expect("panel");
    assert_eq!(panel.children().len(), 1, "nested child missing");
    assert!(ui.label("missing").is_err(), "unknown name must fail");
    assert!(ui.label("go").is_err(), "type mismatch must fail");
}

/// The macro builds exactly what the builder API builds (the
/// review's rule for the DSL: sugar, not a second API): the same
/// tree through both spellings passes the same assertions.
#[test]
fn macro_and_builder_build_the_same_tree() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        // The macro spelling.
        {
            let ui = xui::d! {
                MainWindow("xui dsl test") {
                    size: Size96::new(240, 200),
                    layout: d::Layout::vbox(),
                    children: vec![
                        xui::d!(Label("status", "declared")).into(),
                        xui::d!(CheckBox("flag", "flag") { enabled: false }).into(),
                        xui::d!(Composite("panel") {
                            children: vec![
                                xui::d!(PushButton("go", "go")).into(),
                            ],
                        }).into(),
                    ],
                }
            }
            .build()
            .expect("macro build");
            assert_tree(&ui);
        }

        // The builder spelling of the same tree.
        {
            let ui = d::MainWindow::new("xui dsl test")
                .size(Size96::new(240, 200))
                .layout(d::Layout::vbox())
                .children(vec![
                    d::Label::new("status", "declared").into(),
                    d::CheckBox::new("flag", "flag").enabled(false).into(),
                    d::Composite::new("panel")
                        .child(d::PushButton::new("go", "go"))
                        .into(),
                ])
                .build()
                .expect("builder build");
            assert_tree(&ui);
        }
    });

    app.join().expect("application thread panicked");
}
