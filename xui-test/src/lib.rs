//! Drive compiled GUI binaries from test code: launch a process,
//! wait for its window, click buttons, tabs and edits, type text,
//! close it with the title bar's ✕, and capture screenshots with
//! `PrintWindow`.
//!
//! This crate is **test tooling only**. It never depends on
//! `xui` — it talks to a compiled binary as an outside process —
//! so a GUI built with `xui` never pulls it in. Use it as a
//! dev-dependency of *your* test crate:
//!
//! ```toml
//! [dev-dependencies]
//! xui-test = { path = "..." } # or the registry, once published
//! ```
//!
//! ```no_run
//! use std::time::Duration;
//!
//! let mut gui = xui_test::launch("target/debug/examples/hello.exe")?;
//! let window = gui.wait_for_window("xui hello", Duration::from_secs(5))?;
//! window.click_button("Click me")?;
//! window.screenshot()?.save_png("clicked.png")?;
//! window.close()?; // the title bar's ✕
//! gui.wait_for_exit(Duration::from_secs(5))?;
//! # Ok::<(), xui_test::Error>(())
//! ```
//!
//! Only the Windows backend is implemented (`PrintWindow`,
//! `SendInput`, `WM_*` message injection); on other targets every
//! operation returns [`Error::Unsupported`].

mod error;

pub use error::{Error, Result};

use std::ffi::OsStr;
use std::process::{Child, Command, ExitStatus};
use std::time::{Duration, Instant};

#[cfg(windows)]
mod windows;
#[cfg(not(windows))]
mod unsupported;

#[cfg(windows)]
use windows as platform;
#[cfg(not(windows))]
use unsupported as platform;

/// A screen rectangle in a window's own coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Rect {
    pub(crate) fn center(&self) -> (i32, i32) {
        (self.x + self.width / 2, self.y + self.height / 2)
    }
}

/// Launch `program` (with no arguments) as a GUI under test.
pub fn launch(program: impl AsRef<OsStr>) -> Result<Gui> {
    let mut command = Command::new(program);
    launch_command(&mut command)
}

/// Launch an arbitrarily configured [`Command`]. Stdio is left
/// inherited so example output stays visible in test logs.
pub fn launch_command(command: &mut Command) -> Result<Gui> {
    let child = command.spawn()?;
    Ok(Gui { child })
}

/// A launched GUI process.
///
/// Dropping it kills the process, so a failing test never leaves
/// an orphaned window behind.
pub struct Gui {
    child: Child,
}

impl Gui {
    /// Wait until a window whose title exactly matches `title`
    /// and belongs to this process appears.
    pub fn wait_for_window(&mut self, title: &str, timeout: Duration) -> Result<Window> {
        let pid = self.child.id();
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(handle) = platform::find_window(pid, title)? {
                return Ok(Window { handle });
            }
            if let Some(status) = self.child.try_wait()? {
                return Err(Error::Platform(format!(
                    "the process exited ({status}) before its window {title:?} appeared"
                )));
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout(format!(
                    "a window titled {title:?} from pid {pid}"
                )));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// Wait for the process to exit, up to `timeout`.
    pub fn wait_for_exit(&mut self, timeout: Duration) -> Result<ExitStatus> {
        let deadline = Instant::now() + timeout;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(Error::Timeout("the process to exit".into()));
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// The exit status if the process has already finished.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>> {
        Ok(self.child.try_wait()?)
    }

    /// Kill the process (idempotent).
    pub fn kill(&mut self) -> Result<()> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(())
    }
}

impl Drop for Gui {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A window of a launched GUI, located by title.
pub struct Window {
    handle: platform::Handle,
}

impl Window {
    /// The window's current title.
    pub fn title(&self) -> Result<String> {
        platform::window_title(self.handle)
    }

    /// Click the push button (class `BUTTON`) whose text exactly
    /// matches `text`, at its center.
    pub fn click_button(&self, text: &str) -> Result<()> {
        self.click_control("BUTTON", text)
    }

    /// Click the edit control (class `EDIT`) whose text exactly
    /// matches `text` — `""` selects an empty edit — to give it
    /// the keyboard focus before [`Window::type_text`].
    pub fn click_edit(&self, text: &str) -> Result<()> {
        self.click_control("EDIT", text)
    }

    /// Click the tab whose label exactly matches `text` in the
    /// window's tab control.
    pub fn click_tab(&self, text: &str) -> Result<()> {
        let (tab_control, item) = platform::tab_item(self.handle, text)?;
        let (x, y) = item.center();
        platform::click_at(tab_control, x, y)
    }

    /// Click a child control of the given window class, whose
    /// text exactly matches `text`, at its center.
    pub fn click_control(&self, class: &str, text: &str) -> Result<()> {
        let child = platform::child_by_text(self.handle, class, text)?.ok_or_else(|| {
            Error::NotFound(format!("a {class} control with text {text:?}"))
        })?;
        let size = platform::client_size(child)?;
        platform::click_at(child, size.0 / 2, size.1 / 2)
    }

    /// Click at client coordinates `(x, y)` of the window
    /// itself — for custom-drawn areas with no child control.
    pub fn click(&self, x: i32, y: i32) -> Result<()> {
        platform::click_at(self.handle, x, y)
    }

    /// Type `text` into the focused control with synthetic
    /// keystrokes. Click the target first (see
    /// [`Window::click_edit`]).
    pub fn type_text(&self, text: &str) -> Result<()> {
        platform::type_text(self.handle, text)
    }

    /// The text of the first child control of the given window
    /// class — e.g. `"EDIT"` to read back what was typed.
    pub fn child_text(&self, class: &str) -> Result<String> {
        platform::child_text(self.handle, class)?
            .ok_or_else(|| Error::NotFound(format!("a {class} control")))
    }

    /// Close the window with the title bar's ✕ — the same
    /// `WM_NCLBUTTONDOWN`/`HTCLOSE` sequence a real click sends.
    pub fn close(&self) -> Result<()> {
        platform::close_window(self.handle)
    }

    /// Capture the window's pixels with `PrintWindow`, even when
    /// the window is partially covered.
    pub fn screenshot(&self) -> Result<Screenshot> {
        platform::screenshot(self.handle)
    }
}

/// An RGBA screenshot of a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Screenshot {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Screenshot {
    pub(crate) fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        debug_assert_eq!(rgba.len(), width as usize * height as usize * 4);
        Screenshot {
            width,
            height,
            rgba,
        }
    }

    /// `(width, height)` in pixels.
    pub fn dimensions(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// The `RGBA` sample at `(x, y)`; out-of-bounds coordinates
    /// return zeroes.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let offset = ((y * self.width + x) * 4) as usize;
        let rgba = &self.rgba[offset..offset + 4];
        [rgba[0], rgba[1], rgba[2], rgba[3]]
    }

    /// The raw buffer, row-major, 4 bytes per pixel.
    pub fn as_rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Write the screenshot as a PNG, creating parent
    /// directories as needed.
    pub fn save_png(&self, path: impl AsRef<std::path::Path>) -> Result<()> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let file = std::fs::File::create(path)?;
        let mut writer = std::io::BufWriter::new(file);
        let mut encoder = png::Encoder::new(&mut writer, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let to_platform = |error: png::EncodingError| Error::Platform(error.to_string());
        let mut writer = encoder.write_header().map_err(to_platform)?;
        writer.write_image_data(&self.rgba).map_err(to_platform)?;
        Ok(())
    }
}
