//! The `gradientcomposite` example, ported from walk's
//! `examples/gradientcomposite`: a main window with a
//! five-vertex gradient mesh background and a `GradientComposite`
//! whose two colors and orientation follow six sliders and a
//! checkbox.
//!
//! Adaptations: walk's declarative `Bind(...)` expressions are
//! replaced by direct handlers (the `databinding` example — the
//! expression engine itself — is out of scope), and the
//! composite's `Border` flag has no xui equivalent yet. The
//! background paints on Windows and Linux; macOS has no widget
//! background API (documented no-op, as walk's gradient code is
//! Windows-only too).

use xui::{
    Background, BoxLayout, CheckBox, Color, Container, GradientBrush, GradientComposite,
    GradientTriangle, GradientVertex, GroupBox, GridLayout, Label, MainWindow, Margins, Size,
    Slider, Widget,
};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("xui GradientComposite Example")?;
    mw.set_min_max_size(Size::new(400, 0), Size::new(16_777_215, 16_777_215));

    // walk's mesh background: five vertexes, four triangles.
    let mesh = GradientBrush::new(
        vec![
            GradientVertex {
                x: 0.0,
                y: 0.0,
                color: Color::rgb(255, 255, 127),
            },
            GradientVertex {
                x: 1.0,
                y: 0.0,
                color: Color::rgb(127, 191, 255),
            },
            GradientVertex {
                x: 0.5,
                y: 0.5,
                color: Color::rgb(255, 255, 255),
            },
            GradientVertex {
                x: 1.0,
                y: 1.0,
                color: Color::rgb(127, 255, 127),
            },
            GradientVertex {
                x: 0.0,
                y: 1.0,
                color: Color::rgb(255, 127, 127),
            },
        ],
        vec![
            GradientTriangle {
                vertex1: 0,
                vertex2: 1,
                vertex3: 2,
            },
            GradientTriangle {
                vertex1: 1,
                vertex2: 3,
                vertex3: 2,
            },
            GradientTriangle {
                vertex1: 3,
                vertex2: 4,
                vertex3: 2,
            },
            GradientTriangle {
                vertex1: 4,
                vertex2: 0,
                vertex3: 2,
            },
        ],
    )?;
    mw.set_background(Some(Background::Gradient(mesh)));

    let layout = BoxLayout::horizontal();
    layout.set_margins(Margins::new(100, 100, 100, 100));
    mw.set_layout(layout);

    // walk: GradientComposite{Border: true, ...} — the border
    // flag is not ported yet; the rest matches.
    let gradient = GradientComposite::new(&mw)?;
    gradient.set_layout(BoxLayout::horizontal());

    let group = GroupBox::new(&gradient)?;
    group.set_title("Gradient Parameters")?;
    group.set_layout(BoxLayout::vertical());

    // walk: Vertical (Checked: true) — the checkbox and the
    // composite start in sync.
    let vertical_cb = CheckBox::new(&group)?;
    vertical_cb.set_text("Vertical")?;
    vertical_cb.set_checked(true);
    gradient.set_vertical(vertical_cb.checked());
    vertical_cb.on_checked_changed({
        let gradient = gradient.clone();
        let vertical_cb = vertical_cb.clone();
        move || gradient.set_vertical(vertical_cb.checked())
    });

    // The two color groups: Label + Slider pairs in a two-column
    // grid, exactly walk's layout.
    let (c1_red, c1_green, c1_blue) = color_group(&group, "Color1", 95, 191, 255)?;
    let (c2_red, c2_green, c2_blue) = color_group(&group, "Color2", 239, 63, 0)?;

    // walk's Bind("rgb(c1RedSld.Value, ...)"): every slider
    // recomputes its color from its group's three values.
    // Simpler and direct: one handler per group (the three
    // sliders share a closure that reads their values).
    let gradient_for_1 = gradient.clone();
    let (red1, green1, blue1) = (c1_red.clone(), c1_green.clone(), c1_blue.clone());
    let recompute_1 = move || {
        gradient_for_1.set_color1(Color::rgb(
            red1.value() as u8,
            green1.value() as u8,
            blue1.value() as u8,
        ));
    };
    for slider in [&c1_red, &c1_green, &c1_blue] {
        let recompute = recompute_1.clone();
        slider.on_value_changed(recompute);
    }

    let gradient_for_2 = gradient.clone();
    let (red2, green2, blue2) = (c2_red.clone(), c2_green.clone(), c2_blue.clone());
    let recompute_2 = move || {
        gradient_for_2.set_color2(Color::rgb(
            red2.value() as u8,
            green2.value() as u8,
            blue2.value() as u8,
        ));
    };
    for slider in [&c2_red, &c2_green, &c2_blue] {
        let recompute = recompute_2.clone();
        slider.on_value_changed(recompute);
    }

    // Walk's Bind applies the initial values; set them once here.
    gradient.set_color1(Color::rgb(95, 191, 255));
    gradient.set_color2(Color::rgb(239, 63, 0));

    mw.run()?;
    Ok(())
}

/// One color group: a group box with three Label+Slider rows in
/// a two-column grid (walk's generated dialog layout).
fn color_group(
    parent: &GroupBox,
    title: &str,
    red: i32,
    green: i32,
    blue: i32,
) -> xui::Result<(Slider, Slider, Slider)> {
    let group = GroupBox::new(parent)?;
    group.set_title(title)?;
    group.set_grid_layout(GridLayout::new(2));
    let grid = group.grid_layout().expect("grid attached");

    let mut made = Vec::new();
    for (label_text, value) in [("Red:", red), ("Green:", green), ("Blue:", blue)] {
        let label = Label::new(&group)?;
        label.set_text(label_text)?;
        let (row, column) = grid.place_next(1);
        grid.set_range(&label, row, column, 1, 1)?;

        let slider = Slider::new(&group)?;
        slider.set_range(0, 255);
        slider.set_value(value);
        let (row, column) = grid.place_next(1);
        grid.set_range(&slider, row, column, 1, 1)?;
        made.push(slider);
    }
    Ok((made[0].clone(), made[1].clone(), made[2].clone()))
}
