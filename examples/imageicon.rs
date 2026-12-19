//! Port of walk's image icon example: a button that stamps the
//! click counter — drawn as three hex digits, segment by segment,
//! like walk's `makeDigitImage` — as the window's icon.
//!
//! Deviations: walk disposes the previous icon explicitly; xui's
//! [`Icon`] is plain pixel data with no lifecycle. `set_icon` is a
//! Windows API — on GTK4 and macOS it is a documented no-op (the
//! desktop or the app bundle owns the icon there), so those
//! windows keep their default icon.

use std::cell::Cell;

use image::RgbaImage;
use xui::{Alignment2D, BoxLayout, Container, Icon, MainWindow, PushButton, Size96};

/// walk's hexdigits: the seven-segment patterns for 0..F.
const HEXDIGITS: [u8; 16] = [
    0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F, 0x77, 0x7C, 0x39, 0x5E, 0x79,
    0x71,
];

/// walk's segment table: origin step per segment A..G.
struct Segment {
    sx: i32,
    sy: i32,
    dx: i32,
    dy: i32,
}

const SEGMENTS: [Segment; 7] = [
    Segment {
        sx: 0,
        sy: 0,
        dx: 1,
        dy: 0,
    },
    Segment {
        sx: 1,
        sy: 0,
        dx: 0,
        dy: 1,
    },
    Segment {
        sx: 1,
        sy: 1,
        dx: 0,
        dy: 1,
    },
    Segment {
        sx: 0,
        sy: 2,
        dx: 1,
        dy: 0,
    },
    Segment {
        sx: 0,
        sy: 1,
        dx: 0,
        dy: 1,
    },
    Segment {
        sx: 0,
        sy: 0,
        dx: 0,
        dy: 1,
    },
    Segment {
        sx: 0,
        sy: 1,
        dx: 1,
        dy: 0,
    },
];

/// walk's `digit`: one seven-segment digit, drawn as individual
/// pixels (the source image is 16x16, so the segments stay in
/// bounds — guarded anyway).
fn digit(image: &mut RgbaImage, digit: u32, x: i32, y: i32, size: i32) {
    let bits = HEXDIGITS[(digit % 16) as usize];
    for (index, segment) in SEGMENTS.iter().enumerate() {
        if (bits >> index) & 1 == 0 {
            continue;
        }
        let mut xx = x + segment.sx * size;
        let mut yy = y + segment.sy * size;
        for _ in 0..=size {
            if (0..16).contains(&xx) && (0..16).contains(&yy) {
                image.put_pixel(xx as u32, yy as u32, image::Rgba([0, 0, 0, 255]));
            }
            xx += segment.dx;
            yy += segment.dy;
        }
    }
}

/// walk's `makeDigitImage`: the last three decimal digits of `n`,
/// ones at the right.
fn make_digit_image(mut n: u32) -> RgbaImage {
    let mut image = RgbaImage::new(16, 16);
    for p in (1..=11).rev().step_by(5) {
        digit(&mut image, n % 10, p, 5, 3);
        n /= 10;
    }
    image
}

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Walk Image Icon Example")?;
    mw.set_size(Size96::new(300, 150));
    // walk: Layout: HBox with HSpacer on both sides — a centered
    // row.
    let layout = BoxLayout::horizontal();
    layout.set_alignment(Alignment2D::HCenterVCenter);
    mw.set_layout(layout);

    let counter = Cell::new(0u32);
    let button = PushButton::new(&mw)?;
    button.set_text("Push me")?;
    {
        let mw = mw.clone();
        button.on_clicked(move || {
            let icon = Icon::from_image(make_digit_image(counter.get()));
            counter.set(counter.get() + 1);
            mw.set_icon(&icon);
        });
    }

    mw.run()?;
    Ok(())
}
