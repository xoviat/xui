//! Port of walk's radio button example: two radio groups whose
//! selection drives the enabled state of labels.
//!
//! Deviations from walk: the labels are enabled through each
//! button's `checked_changed` handler instead of walk's
//! `Enabled: Bind("aRB.Checked")` — xui has no data binding — and
//! the `RadioButtonGroup`/`Value`/`DataMember` binding machinery
//! is absent. Groups still form exactly as in walk: consecutive
//! radio siblings in one parent, and the labels between the two
//! groups break the run, so "A/B/C" and "1/2/3" stay separate.

use xui::{BoxLayout, Container, Label, MainWindow, RadioButton, Size96, Widget};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk RadioButton Example")?;
    mw.set_size(Size96::new(320, 240));
    mw.set_layout(BoxLayout::vertical());

    // Group one: A/B/C over the labels "A"/"B"/"C". walk's data
    // source starts with Bar = "b", so B begins checked.
    let a = RadioButton::new(&mw)?;
    a.set_text("A").expect("set_text");
    let b = RadioButton::new(&mw)?;
    b.set_text("B").expect("set_text");
    let c = RadioButton::new(&mw)?;
    c.set_text("C").expect("set_text");

    let label_a = Label::new(&mw)?;
    label_a.set_text("A").expect("set_text");
    let label_b = Label::new(&mw)?;
    label_b.set_text("B").expect("set_text");
    let label_c = Label::new(&mw)?;
    label_c.set_text("C").expect("set_text");

    for (button, label) in [
        (&a, &label_a),
        (&b, &label_b),
        (&c, &label_c),
    ] {
        let button = button.clone();
        let label = label.clone();
        let watched = button.clone();
        // Bind("...RB.Checked"): each label follows its button —
        // the handler fires for checking and unchecking alike.
        button.on_checked_changed(move || label.set_enabled(watched.checked()));
    }
    b.set_checked(true);

    // Group two:1/2/3 over the labels "1"/"2"/"3". walk's data
    // source starts with Baz = 0, which matches no value, so none
    // begins checked.
    let one = RadioButton::new(&mw)?;
    one.set_text("1").expect("set_text");
    let two = RadioButton::new(&mw)?;
    two.set_text("2").expect("set_text");
    let three = RadioButton::new(&mw)?;
    three.set_text("3").expect("set_text");

    let label_1 = Label::new(&mw)?;
    label_1.set_text("1").expect("set_text");
    let label_2 = Label::new(&mw)?;
    label_2.set_text("2").expect("set_text");
    let label_3 = Label::new(&mw)?;
    label_3.set_text("3").expect("set_text");

    for (button, label) in [
        (&one, &label_1),
        (&two, &label_2),
        (&three, &label_3),
    ] {
        let button = button.clone();
        let label = label.clone();
        let watched = button.clone();
        button.on_checked_changed(move || label.set_enabled(watched.checked()));
    }

    mw.run()?;
    Ok(())
}
