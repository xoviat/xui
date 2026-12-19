//! Port of walk's settings example: the same window and table, with
//! their state persisted across runs — window geometry and table
//! column widths/order keyed by the widgets' names.
//!
//! Deviation from walk: walk ships `IniFileSettings` in its
//! library; xui's library ships only the [`SettingsStore`] trait,
//! so this example writes walk's exact INI backend on top of it
//! (`key[|YYYY-MM-DD]=value` lines, sorted, expiring records
//! dropped at save) — one self-contained implementation a user can
//! replace with a registry, JSON, or anything else. The window
//! state is position+size (walk stores the full
//! `WINDOWPLACEMENT`; show/maximized state is a v1 gap), and the
//! table's columns restore once, as walk's do.
//!
//! [`SettingsStore`]: xui::settings::SettingsStore

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use xui::settings::{app_data_dir, set_settings, SettingsStore};
use xui::{
    Alignment1D, BoxLayout, Container, MainWindow, Result, Size, TableModel, TableView,
    TableViewColumn, Widget,
};

/// walk's `IniFileSettings`, example-side (walk keeps it in the
/// library; the trait keeps it out of xui's).
#[derive(Clone)]
struct IniFileSettings {
    path: std::path::PathBuf,
    records: Rc<RefCell<HashMap<String, Record>>>,
    expire: Rc<std::cell::Cell<std::time::Duration>>,
}

struct Record {
    value: String,
    /// walk's date-only timestamp, days since the epoch.
    timestamp: Option<i64>,
}

impl IniFileSettings {
    /// walk's `NewIniFileSettings(fileName)` under the app-data
    /// directory of the given names (walk takes them from
    /// `App()`).
    fn new(organization: &str, product: &str, file: &str) -> xui::Result<IniFileSettings> {
        Ok(IniFileSettings {
            path: app_data_dir()?.join(organization).join(product).join(file),
            records: Rc::new(RefCell::new(HashMap::new())),
            expire: Rc::new(std::cell::Cell::new(std::time::Duration::ZERO)),
        })
    }
}

/// walk's ini rules: keys carry no `|=`, values no line breaks,
/// timestamps are `YYYY-MM-DD`, saves are sorted and drop expired
/// records.
impl SettingsStore for IniFileSettings {
    fn get(&self, key: &str) -> Option<String> {
        self.records.borrow().get(key).map(|record| record.value.clone())
    }

    fn put(&self, key: &str, value: &str) -> Result<()> {
        validate(key, value)?;
        self.records.borrow_mut().insert(
            key.to_string(),
            Record {
                value: value.to_string(),
                timestamp: None,
            },
        );
        Ok(())
    }

    fn put_expiring(&self, key: &str, value: &str) -> Result<()> {
        validate(key, value)?;
        self.records.borrow_mut().insert(
            key.to_string(),
            Record {
                value: value.to_string(),
                timestamp: Some(today()),
            },
        );
        Ok(())
    }

    fn remove(&self, key: &str) {
        self.records.borrow_mut().remove(key);
    }

    fn expire_duration(&self) -> std::time::Duration {
        self.expire.get()
    }

    fn set_expire_duration(&self, duration: std::time::Duration) {
        self.expire.set(duration);
    }

    fn load(&self) -> Result<()> {
        if !self.path.exists() {
            return Ok(());
        }
        let content = std::fs::read_to_string(&self.path)
            .map_err(|error| xui::Error::Invalid(format!("cannot read settings: {error}")))?;
        let mut records = self.records.borrow_mut();
        for line in content.lines() {
            let Some(assign) = line.find('=') else {
                return Err(xui::Error::Invalid(format!(
                    "bad line format: missing '=': {line}"
                )));
            };
            let (raw_key, value) = (line[..assign].trim(), line[assign + 1..].trim());
            let (key, timestamp) = match raw_key.split_once('|') {
                Some((key, date)) => (key, Some(parse_day(date).unwrap_or_else(today))),
                None => (raw_key, None),
            };
            records.insert(
                key.to_string(),
                Record {
                    value: value.to_string(),
                    timestamp,
                },
            );
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        let expire = self.expire.get();
        let mut lines: Vec<(String, String, Option<i64>)> = Vec::new();
        for (key, record) in self.records.borrow().iter() {
            // walk compares time.Since(record time) to the
            // window; timestamps here are days, so age in seconds.
            let expired = expire > std::time::Duration::ZERO
                && record
                    .timestamp
                    .map(|day| {
                        (today() - day).max(0) as u64 * 86_400 >= expire.as_secs()
                    })
                    .unwrap_or(false);
            if !expired {
                lines.push((key.clone(), record.value.clone(), record.timestamp));
            }
        }
        lines.sort_by(|a, b| a.0.cmp(&b.0));

        let mut content = String::new();
        for (key, value, timestamp) in &lines {
            let _ = write!(content, "{key}");
            if let Some(timestamp) = timestamp {
                let _ = write!(content, "|{}", format_day(*timestamp));
            }
            let _ = writeln!(content, "={value}");
        }

        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|error| xui::Error::Invalid(format!("cannot create dir: {error}")))?;
        }
        std::fs::write(&self.path, content.replace('\n', "\r\n"))
            .map_err(|error| xui::Error::Invalid(format!("cannot write settings: {error}")))?;
        Ok(())
    }
}

fn validate(key: &str, value: &str) -> Result<()> {
    if key.is_empty() {
        return Err(xui::Error::Invalid("key must not be empty".into()));
    }
    if key.contains(['|', '=', '\r', '\n']) {
        return Err(xui::Error::Invalid(format!(
            "invalid character in key {key:?}"
        )));
    }
    if value.contains(['\r', '\n']) {
        return Err(xui::Error::Invalid("line break in value".into()));
    }
    Ok(())
}

/// walk's `time.Now()` truncated to its date-only timestamp.
fn today() -> i64 {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs() as i64)
        .unwrap_or(0);
    seconds / 86_400
}

fn parse_day(text: &str) -> Option<i64> {
    let (year, rest) = text.split_once('-')?;
    let (month, day) = rest.split_once('-')?;
    let year: i64 = year.parse().ok()?;
    let month: i64 = month.parse().ok()?;
    let day: i64 = day.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

fn format_day(days: i64) -> String {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}")
}

/// walk's Foo (its example's model without the StyleCell-only
/// `checked` field).
struct Foo {
    index: usize,
    bar: String,
    baz: f64,
    quux: i64,
}

struct FooModel {
    items: RefCell<Vec<Foo>>,
    seed: std::cell::Cell<u64>,
}

impl FooModel {
    fn new() -> FooModel {
        let model = FooModel {
            items: RefCell::new(Vec::new()),
            seed: std::cell::Cell::new(0x2545_F491_4F6C_DD1D),
        };
        model.reset_rows();
        model
    }

    fn next_random(&self) -> u64 {
        let mut value = self.seed.get();
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.seed.set(value);
        value
    }

    /// walk's `ResetRows` (the caller refreshes — walk's model
    /// publishes `RowsReset`).
    fn reset_rows(&self) {
        let mut items = Vec::with_capacity(1000);
        for index in 0..1000 {
            let bar = "*".repeat((self.next_random() % 5 + 1) as usize);
            // The locals avoid clippy's placeholder-name list; the
            // fields keep walk's names.
            let baz_value = f64::from((self.next_random() % 100_000) as f32) / 100.0;
            let quux_time = (self.next_random() % 1_500_000_000) as i64;
            items.push(Foo {
                index,
                bar,
                baz: baz_value,
                quux: quux_time,
            });
        }
        *self.items.borrow_mut() = items;
    }
}

impl TableModel for FooModel {
    fn row_count(&self) -> usize {
        self.items.borrow().len()
    }

    fn cell_text(&self, row: usize, column: usize) -> String {
        let items = self.items.borrow();
        let Some(item) = items.get(row) else {
            return String::new();
        };
        match column {
            0 => item.index.to_string(),
            1 => item.bar.clone(),
            2 => format!("{}", item.baz),
            3 => jiff::Timestamp::from_second(item.quux)
                .ok()
                .map(|timestamp| {
                    let zoned = timestamp.to_zoned_datetime(jiff::tz::TimeZone::system());
                    jiff::fmt::strtime::format("%Y-%m-%d %H:%M:%S", &zoned).unwrap_or_default()
                })
                .unwrap_or_default(),
            _ => String::new(),
        }
    }
}

fn main() -> Result<()> {
    // walk: the settings file under the app-data names, loaded
    // before the window exists.
    let settings = IniFileSettings::new(
        "The Walk Authors",
        "Walk Settings Example",
        "settings.ini",
    )?;
    settings.load()?;
    // All settings marked as expiring expire after this window
    // without use (walk's SetExpireDuration: three months).
    settings.set_expire_duration(std::time::Duration::from_secs(90 * 24 * 60 * 60));
    set_settings(settings.clone());

    run_main_window()?;

    // walk: Save() after the window's state was written by Run.
    settings.save()?;
    Ok(())
}

fn run_main_window() -> Result<()> {
    let mw = MainWindow::new()?;
    // Name is needed for settings persistence.
    mw.set_name("mainWindow");
    mw.set_title("Walk Settings Example")?;
    mw.set_min_max_size(Size::new(800, 600), Size::default());
    let layout = BoxLayout::vertical();
    layout.set_margins(xui::Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    let model = Rc::new(FooModel::new());
    let view = TableView::new(&mw)?;
    view.set_name("tableView");
    view.set_columns_orderable(true)?;
    // Column titles are walk's column Names (the settings keys).
    view.add_column(TableViewColumn::new("#"))?;
    view.add_column(TableViewColumn::new("Bar"))?;
    view.add_column(TableViewColumn::new("Baz").alignment(Alignment1D::Far))?;
    view.add_column(TableViewColumn::new("Quux").width(150))?;
    view.set_model(model.clone())?;

    mw.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// A settings file in the test's own temp dir.
    fn temp_store(name: &str) -> (IniFileSettings, std::path::PathBuf) {
        let dir = std::env::temp_dir().join("xui-settings-example-tests");
        let path = dir.join(name);
        let _ = std::fs::remove_file(&path);
        (IniFileSettings { path: dir.join(name), records: Rc::new(RefCell::new(HashMap::new())), expire: Rc::new(std::cell::Cell::new(Duration::ZERO)) }, path)
    }

    #[test]
    fn roundtrip_save_load() {
        let (store, path) = temp_store("roundtrip.ini");
        store.put("mainWindow", "100 50 640 480").expect("put");
        store.put_expiring("tableView", "a\u{1e}b\u{1f}1,2").expect("put_expiring");
        store.save().expect("save");

        // The file is walk's format: sorted, date-stamped keys,
        // CRLF line endings.
        let content = std::fs::read_to_string(&path).expect("read");
        assert!(content.contains("\r\n"), "CRLF endings: {content:?}");
        let lines: Vec<&str> = content.split("\r\n").filter(|line| !line.is_empty()).collect();
        assert_eq!(lines.len(), 2, "two records");
        assert!(lines[0].starts_with("mainWindow="), "sorted first: {:?}", lines[0]);
        assert!(
            lines[1].starts_with("tableView|"),
            "expiring keys carry the date: {:?}",
            lines[1]
        );
        assert!(lines[1].contains("=a\u{1e}b\u{1f}1,2"), "value intact");

        // A fresh store reads it back.
        let reloaded = IniFileSettings {
            path: path.clone(),
            records: Rc::new(RefCell::new(HashMap::new())),
            expire: Rc::new(std::cell::Cell::new(Duration::ZERO)),
        };
        reloaded.load().expect("load");
        assert_eq!(
            reloaded.get("mainWindow").as_deref(),
            Some("100 50 640 480"),
            "round trip"
        );
        assert_eq!(
            reloaded.get("tableView").as_deref(),
            Some("a\u{1e}b\u{1f}1,2"),
            "expiring round trip"
        );
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn expiry_drops_stale_records_at_save() {
        let (store, path) = temp_store("expiry.ini");
        store.set_expire_duration(Duration::from_secs(86_400)); // one day
        // A record 100 days old (walk's PutExpiring stamps the day
        // it was written; tests backdate it directly).
        store
            .records
            .borrow_mut()
            .insert("stale".into(), Record { value: "old".into(), timestamp: Some(today() - 100) });
        store.put_expiring("fresh", "new").expect("fresh");
        store.save().expect("save");
        // walk's Save prunes expired records from the file (the
        // in-memory map keeps them, as walk's does).
        let content = std::fs::read_to_string(&path).expect("read");
        assert!(!content.contains("stale="), "stale dropped: {content:?}");
        assert!(content.contains("fresh|"), "fresh kept: {content:?}");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn validation_matches_walk() {
        let (store, _path) = temp_store("validation.ini");
        assert!(store.put("bad=key", "v").is_err(), "key with '='");
        assert!(store.put("bad|key", "v").is_err(), "key with '|'");
        assert!(store.put("", "v").is_err(), "empty key");
        assert!(store.put("k", "two\nlines").is_err(), "value with a line break");
        assert!(store.put("ok", "value=with=equals").is_ok(), "= is fine in values");
    }
}
