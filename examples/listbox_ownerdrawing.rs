//! The `listbox_ownerdrawing` example, ported from walk's
//! `examples/listbox_ownerdrawing`: a 10,000-line log whose
//! rows are custom drawn — alternating backgrounds, a
//! timestamp column behind a separator line, wrapped messages
//! with per-width heights — while a ticker appends a line every
//! second and the list follows the end.
//!
//! Adaptations: walk's canvas-based text measuring
//! (`lb.MeasureText`) is the portable
//! [`TextMeasurer`] passed into the styler (same numbers, no
//! surface to own); the model is the example's own (the list's
//! strings and the styler's entries are kept in step by hand —
//! xui's ListBox is string-based, walk's reads a model);
//! timestamps use `jiff` (the tableview example's shape);
//! `MultiSelection` is not ported yet, so the "one selection
//! means follow" check is simply true; the canvas drawing in
//! `StyleItem` paints on Windows (GTK keeps native rows with
//! the heights applied — documented in the inventory).

use std::cell::RefCell;
use std::rc::Rc;

use xui::{
    Color, Container, ItemStyler, ListItemStyle, ListBox, MainWindow, Rectangle, Size, Size96, TextMeasurer,
    Widget,
};

/// One log line (walk's `logEntry`): the timestamp is unix
/// milliseconds, formatted when drawn (walk's `time.StampMilli`).
struct LogEntry {
    timestamp_ms: i64,
    message: String,
}

/// The entries the styler reads — kept in step with the list's
/// own strings by hand (walk's model drives both).
struct LogModel {
    entries: RefCell<Vec<LogEntry>>,
}

impl LogModel {
    fn new() -> LogModel {
        LogModel {
            entries: RefCell::new(Vec::new()),
        }
    }

    fn push(&self, message: String) {
        let timestamp_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|since| since.as_millis() as i64)
            .unwrap_or(0);
        self.entries.borrow_mut().push(LogEntry {
            timestamp_ms,
            message,
        });
    }
}

/// The item styler (walk's `Styler`): the same margins, the
/// stamp-width cache and the per-text height cache — measured
/// through the [`TextMeasurer`] the backends pass in.
struct Styler {
    model: Rc<LogModel>,
    stamp_width: RefCell<Option<i32>>,
    heights: RefCell<std::collections::HashMap<(String, i32), i32>>,
}

/// walk's margins, in 1/96 inch units.
const MARGIN_H: i32 = 6;
const MARGIN_V: i32 = 2;
const LINE_W: i32 = 1;

/// The timestamp format walk draws (its `time.StampMilli`).
const STAMP_SAMPLE: &str = "Dec 19 05:30:00.000";

impl Styler {
    fn new(model: Rc<LogModel>) -> Styler {
        Styler {
            model,
            stamp_width: RefCell::new(None),
            heights: RefCell::new(std::collections::HashMap::new()),
        }
    }

    /// The width of the timestamp column (walk's `StampSize`).
    fn stamp_width(&self, measure: &dyn TextMeasurer) -> i32 {
        if let Some(width) = *self.stamp_width.borrow() {
            return width;
        }
        let width = measure.measure_text(STAMP_SAMPLE, 9_999_999, false).width;
        *self.stamp_width.borrow_mut() = Some(width);
        width
    }
}

impl ItemStyler for Styler {
    fn default_item_height(&self, dpi: u32, measure: &dyn TextMeasurer) -> i32 {
        let margin_v = xui::int_from_96dpi(MARGIN_V, dpi);
        let stamp = self.stamp_width(measure);
        let line = measure.measure_text("X", 9_999_999, false).height;
        stamp.max(line) + margin_v * 2
    }

    fn item_height(&self, text: &str, width: i32, dpi: u32, measure: &dyn TextMeasurer) -> i32 {
        let margin_h = xui::int_from_96dpi(MARGIN_H, dpi);
        let margin_v = xui::int_from_96dpi(MARGIN_V, dpi);
        let line_w = xui::int_from_96dpi(LINE_W, dpi);
        let stamp = self.stamp_width(measure);
        let inner = (width - margin_h * 4 - line_w - stamp).max(1);

        let key = (text.to_string(), inner);
        if let Some(height) = self.heights.borrow().get(&key) {
            return *height + margin_v * 2;
        }
        let height = measure.measure_text(text, inner, true).height.max(1);
        self.heights.borrow_mut().insert(key, height);
        height + margin_v * 2
    }

    fn item_height_depends_on_width(&self) -> bool {
        true
    }

    fn style_item(&self, style: &mut ListItemStyle, measure: &dyn TextMeasurer, dpi: u32) {
        let Some(canvas) = style.canvas() else {
            return;
        };
        let _ = canvas;

        // walk: odd rows on the button face (unless the state
        // already moved the background — a selection).
        if style.index % 2 == 1 && style.background_color == Color::rgb(255, 255, 255) {
            style.background_color = Color::rgb(240, 240, 240);
            style.draw_background();
        }

        let margin_h = xui::int_from_96dpi(MARGIN_H, dpi);
        let margin_v = xui::int_from_96dpi(MARGIN_V, dpi);
        let line_w = xui::int_from_96dpi(LINE_W, dpi);
        let stamp = self.stamp_width(measure);

        let bounds = style.bounds;
        let text_area = Rectangle::new(
            bounds.x + margin_h,
            bounds.y + margin_v,
            bounds.width - margin_h * 2,
            bounds.height - margin_v * 2,
        );

        // The timestamp column.
        let stamp_rect = Rectangle::new(
            text_area.x,
            text_area.y,
            stamp,
            text_area.height,
        );
        let stamp_text = format_stamp(
            self.model
                .entries
                .borrow()
                .get(style.index)
                .map(|entry| entry.timestamp_ms)
                .unwrap_or(0),
        );
        style.draw_text(&stamp_text, stamp_rect, true);

        // The separator line between the columns (the color is
        // read first: taking the canvas borrows the style).
        let line_x = text_area.x + stamp + margin_h;
        let line_color = style.line_color;
        if let Some(canvas) = style.canvas() {
            canvas.draw_line(
                xui::Point::new(line_x, text_area.y - margin_v),
                xui::Point::new(line_x, text_area.y - margin_v + text_area.height),
                line_color,
            );
        }

        // The message, wrapped, with the separator's width taken
        // off (walk's TextEditControl|TextWordbreak|TextEndEllipsis).
        let message_rect = Rectangle::new(
            line_x + margin_h + line_w,
            text_area.y,
            (text_area.x + text_area.width) - (line_x + margin_h + line_w),
            text_area.height,
        );
        let message = self
            .model
            .entries
            .borrow()
            .get(style.index)
            .map(|entry| entry.message.clone())
            .unwrap_or_default();
        style.draw_text(&message, message_rect, true);
    }
}

/// The timestamp as walk's `time.StampMilli` renders it.
fn format_stamp(timestamp_ms: i64) -> String {
    let Ok(timestamp) = jiff::Timestamp::from_millisecond(timestamp_ms) else {
        return String::new();
    };
    let zoned = timestamp.to_zoned_datetime(jiff::tz::TimeZone::system());
    jiff::fmt::strtime::format("%b %d %H:%M:%S%.3f", &zoned).unwrap_or_default()
}

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("xui ListBox Owner Drawing Example")?;
    mw.set_min_max_size(Size::new(200, 200), Size::new(16_777_215, 16_777_215));
    mw.set_size(Size96::new(800, 600));
    mw.set_layout(xui::BoxLayout::vertical());

    let model = Rc::new(LogModel::new());
    // walk builds 10,000 entries up front.
    let mut initial = Vec::new();
    for i in (1..=10_000).rev() {
        let message = format!(
            "Some stuff just happend. {}",
            "blah ".repeat((i % 100) as usize).trim_end()
        );
        model.push(message.clone());
        initial.push(message);
    }

    let list = ListBox::new(&mw)?;
    list.set_items(initial);
    list.set_item_styler(Box::new(Styler::new(model.clone())));

    // The ticker: walk's `time.NewTicker` + `mw.Synchronize`.
    // A background thread cannot hold the list or the model
    // (`Rc` is not `Send`), so it queues plain strings behind an
    // `Arc` and pokes the window; the handler — registered here,
    // on the UI thread, where its captures are legal — appends
    // and follows the end while the selection allows it (walk's
    // ItemVisible && len(SelectedIndexes) <= 1 — single
    // selection here, so only the visibility check remains).
    let pending: std::sync::Arc<std::sync::Mutex<Vec<String>>> =
        std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    mw.on_wake({
        let list = list.clone();
        let model = model.clone();
        let pending = pending.clone();
        move || {
            let queued: Vec<String> = pending
                .lock()
                .map(|mut queued| std::mem::take(&mut *queued))
                .unwrap_or_default();
            if queued.is_empty() {
                return;
            }
            let last = list.items().len();
            let track_latest = last == 0 || list.item_visible(last - 1);
            for message in queued {
                model.push(message.clone());
                list.append_item(message);
            }
            if track_latest {
                list.ensure_item_visible(list.items().len().saturating_sub(1));
            }
        }
    });
    let poke = mw.wake_handle();
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        if let Ok(mut queued) = pending.lock() {
            queued.push("Some new stuff.".to_string());
        }
        poke.wake();
    });

    mw.run()?;
    Ok(())
}
