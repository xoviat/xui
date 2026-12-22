//! Win32 implementation of the automation facility: raw window
//! messages, no COM and no UIA.

// Each test binary drives a different subset of the facility, so
// methods unused by a particular binary must not warn there.
#![allow(dead_code)]

use std::path::Path;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::RECT;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetMenu, GetMenuItemCount,
    GetMenuItemInfoW, GetMenuState, GetParent, GetWindowLongPtrW, GetWindowLongW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowRect, HMENU, IsWindowVisible,
    MENUITEMINFOW, MF_BYCOMMAND, MIIM_ID, MIIM_STRING, MIIM_SUBMENU, SendMessageW,
    SetWindowPos, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOZORDER, WM_CLOSE, WM_GETTEXT,
    WM_GETTEXTLENGTH, WM_SETTEXT, GWL_HWNDPARENT, GWL_STYLE,
};

/// Press and release a button control as a mouse would.
const BM_CLICK: u32 = 0x00F5;

/// A window (top-level or child), by handle.
#[derive(Clone, Copy, Debug)]
pub struct Window(HWND);

impl Window {
    /// Waits for a top-level window with the given title to appear.
    pub fn wait_for_title(title: &str, timeout: Duration) -> Window {
        let start = Instant::now();
        loop {
            if let Some(window) = Self::find_by_title(title) {
                return window;
            }
            if start.elapsed() >= timeout {
                panic!("window {title:?} did not appear within {timeout:?}");
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Finds a top-level window with an exact title.
    pub fn find_by_title(title: &str) -> Option<Window> {
        struct Find {
            title: String,
            found: Option<HWND>,
        }
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let find = unsafe { &mut *(lparam.0 as *mut Find) };
            if text_of(hwnd) == find.title {
                find.found = Some(hwnd);
                return BOOL(0); // stop enumerating
            }
            BOOL(1)
        }

        let mut find = Find {
            title: title.to_string(),
            found: None,
        };
        unsafe {
            let _ = EnumWindows(
                Some(callback),
                LPARAM(&mut find as *mut Find as isize),
            );
        }
        find.found.map(Window)
    }

    /// Waits until the window is visible (the application has shown
    /// it and run its first layout pass).
    pub fn wait_visible(&self, timeout: Duration) {
        let start = Instant::now();
        loop {
            if unsafe { IsWindowVisible(self.0) }.as_bool() {
                return;
            }
            if start.elapsed() >= timeout {
                panic!("window did not become visible within {timeout:?}");
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// The window class name, e.g. "BUTTON".
    pub fn class_name(&self) -> String {
        let mut buf = [0u16; 256];
        let len = unsafe { GetClassNameW(self.0, &mut buf) };
        if len <= 0 {
            String::new()
        } else {
            String::from_utf16_lossy(&buf[..len as usize])
        }
    }

    /// The window text, read with `WM_GETTEXT` so that it works for
    /// child windows across threads and across processes.
    pub fn text(&self) -> String {
        unsafe {
            let len = SendMessageW(self.0, WM_GETTEXTLENGTH, None, None).0 as usize;
            if len == 0 {
                return String::new();
            }
            let mut buf = vec![0u16; len + 1];
            let copied = SendMessageW(
                self.0,
                WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            )
            .0 as usize;
            String::from_utf16_lossy(&buf[..copied])
        }
    }

    /// All descendant windows.
    pub fn children(&self) -> Vec<Window> {
        struct Collect {
            found: Vec<HWND>,
        }
        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let collect = unsafe { &mut *(lparam.0 as *mut Collect) };
            collect.found.push(hwnd);
            BOOL(1)
        }

        let mut collect = Collect {
            found: Vec::new(),
        };
        unsafe {
            let _ = EnumChildWindows(
                Some(self.0),
                Some(callback),
                LPARAM(&mut collect as *mut Collect as isize),
            );
        }
        collect.found.into_iter().map(Window).collect()
    }

    /// The first descendant window with the given class name, such as
    /// "BUTTON" or "STATIC". The comparison is case-insensitive:
    /// Windows registers its system classes as "Button", "Static", ...
    pub fn find_child(&self, class: &str) -> Option<Window> {
        self.children()
            .into_iter()
            .find(|window| window.class_name().eq_ignore_ascii_case(class))
    }

    /// The first descendant window with the given class and text,
    /// e.g. a push button labeled "click me" or a line edit
    /// containing "input". The text comparison is exact.
    pub fn find_child_with_text(&self, class: &str, text: &str) -> Option<Window> {
        self.children().into_iter().find(|window| {
            window.class_name().eq_ignore_ascii_case(class) && window.text() == text
        })
    }

    /// Sets a window's text with `WM_SETTEXT`. The system marshals
    /// the string to the window's thread, so a change notification
    /// (such as `EN_CHANGE`) has been delivered when this returns.
    pub fn set_text(&self, text: &str) {
        let text: Vec<u16> = text
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        self.send(WM_SETTEXT, 0, text.as_ptr() as isize);
    }

    /// Waits for a descendant window with the given class name to
    /// appear.
    pub fn wait_for_child(&self, class: &str, timeout: Duration) -> Window {
        let start = Instant::now();
        loop {
            if let Some(window) = self.find_child(class) {
                return window;
            }
            if start.elapsed() >= timeout {
                panic!(
                    "child window of class {class:?} did not appear within {timeout:?}; \
                     window is: {}",
                    self.describe()
                );
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Diagnostic description: class name, text, and all descendants.
    pub fn describe(&self) -> String {
        let children: Vec<String> = self
            .children()
            .iter()
            .map(|child| format!("{}({:?})", child.class_name(), child.text()))
            .collect();
        format!(
            "class={:?} text={:?} children=[{}]",
            self.class_name(),
            self.text(),
            children.join(", ")
        )
    }

    /// The raw window handle, for messages that reference another
    /// window (such as `WM_HSCROLL`'s lParam).
    pub fn handle(&self) -> isize {
        self.0.0 as isize
    }

    /// The window's owner link (`GWLP_HWNDPARENT`) — what
    /// `set_owner` moves (walk's `FormBase::SetOwner`).
    pub fn owner_handle(&self) -> isize {
        unsafe { GetWindowLongPtrW(self.0, GWL_HWNDPARENT) }
    }

    /// The window's style bits (`GWL_STYLE`), for asserting style
    /// bookkeeping such as tab stops.
    pub fn style(&self) -> u32 {
        unsafe { GetWindowLongW(self.0, GWL_STYLE) as u32 }
    }

    /// Whether the window is currently visible (`IsWindowVisible`).
    pub fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.0).as_bool() }
    }

    /// Whether the window is enabled (`IsWindowEnabled`).
    pub fn is_enabled(&self) -> bool {
        unsafe { IsWindowEnabled(self.0).as_bool() }
    }

    /// The parent window (`GetParent`), e.g. to reach a widget's
    /// container without relying on creation order.
    pub fn parent(&self) -> Window {
        unsafe { Window(GetParent(self.0).expect("GetParent")) }
    }

    /// The color of a pixel of the window, captured with
    /// `PrintWindow` like the screenshots (works while hidden).
    /// Coordinates are window-relative — (0, 0) is the top-left of
    /// the outer rectangle, matching `capture`'s output. Returns
    /// the COLORREF-style value (0x00BBGGRR); 0 when the capture
    /// or the coordinates fail.
    pub fn pixel(&self, x: i32, y: i32) -> u32 {
        use std::ffi::c_void;
        use std::mem::size_of;

        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, HGDIOBJ, SelectObject,
        };
        use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
        use windows::Win32::UI::WindowsAndMessaging::PW_RENDERFULLCONTENT;

        unsafe {
            let (width, height) = {
                let (_, _, w, h) = self.screen_bounds();
                (w.max(1), h.max(1))
            };

            // A top-down 32 bpp DIB section, as in `capture`:
            // PrintWindow's output reaches the bits directly.
            let header = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let info = BITMAPINFO {
                bmiHeader: header,
                ..Default::default()
            };

            let hdc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(hdc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
            else {
                let _ = DeleteDC(hdc);
                return 0;
            };
            let previous = SelectObject(hdc, HGDIOBJ(bitmap.0));
            let printed = PrintWindow(self.0, hdc, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));

            let mut color = 0;
            if printed.as_bool()
                && !bits.is_null()
                && (0..width).contains(&x)
                && (0..height).contains(&y)
            {
                let len = width as usize * height as usize * 4;
                let pixel = std::slice::from_raw_parts(bits as *const u8, len);
                let offset = (y as usize * width as usize + x as usize) * 4;
                // DIB sections are BGRA; return COLORREF order.
                let (b, g, r) = (pixel[offset], pixel[offset + 1], pixel[offset + 2]);
                color = u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16);
            }

            let _ = SelectObject(hdc, previous);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(hdc);
            color
        }
    }

    /// The command id of the menu item with the given text,
    /// searching submenus (for driving menu commands in tests).
    pub fn menu_item_id(&self, text: &str) -> Option<u32> {
        unsafe {
            let menu = GetMenu(self.0);
            if menu.is_invalid() {
                return None;
            }
            find_menu_item(menu, text)
        }
    }

    /// The menu state flags of a command (`MF_GRAYED`,
    /// `MF_CHECKED`, ...), searched through submenus.
    pub fn menu_item_state(&self, id: u32) -> u32 {
        unsafe {
            let menu = GetMenu(self.0);
            if menu.is_invalid() {
                return 0;
            }
            GetMenuState(menu, id, MF_BYCOMMAND)
        }
    }

    /// Resizes the window without moving it (`SetWindowPos` with
    /// outer width/height). The message round-trip is synchronous,
    /// so a repaint triggered by the resize has run when this
    /// returns.
    pub fn resize(&self, width: i32, height: i32) {
        unsafe {
            let _ = SetWindowPos(
                self.0,
                None,
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    /// The window's rectangle in screen coordinates as
    /// `(x, y, width, height)` — enough to compare the positions of
    /// sibling windows without knowing their parent's origin.
    pub fn screen_bounds(&self) -> (i32, i32, i32, i32) {
        let mut rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.0, &mut rect);
        }
        (
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
        )
    }

    /// Sends a message and waits for the result. The application's
    /// thread handles it — which is what makes `click` synchronous.
    pub fn send(&self, msg: u32, wp: usize, lp: isize) -> isize {
        unsafe { SendMessageW(self.0, msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
    }

    /// Clicks a button control. `BM_CLICK` makes the control behave
    /// as if the user pressed and released it, so `BN_CLICKED` reaches
    /// the parent and the click handlers run before this returns.
    pub fn click(&self) {
        self.send(BM_CLICK, 0, 0);
    }

    /// Closes the window (`WM_CLOSE`), which ends the application's
    /// message loop.
    pub fn close(&self) {
        self.send(WM_CLOSE, 0, 0);
    }
}

/// Finds a menu item's command id by text, recursing into
/// submenus.
fn find_menu_item(menu: HMENU, text: &str) -> Option<u32> {
    unsafe {
        let count = GetMenuItemCount(Some(menu));
        for index in 0..count {
            let mut buffer = [0u16; 256];
            let mut info = MENUITEMINFOW {
                cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_ID | MIIM_STRING | MIIM_SUBMENU,
                dwTypeData: PWSTR(buffer.as_mut_ptr()),
                cch: buffer.len() as u32 - 1,
                ..Default::default()
            };
            GetMenuItemInfoW(menu, index as u32, true, &mut info).ok()?;
            if !info.hSubMenu.is_invalid() {
                if let Some(id) = find_menu_item(info.hSubMenu, text) {
                    return Some(id);
                }
            } else {
                let len = buffer.iter().position(|&c| c == 0).unwrap_or(0);
                if String::from_utf16_lossy(&buffer[..len]) == text {
                    return Some(info.wID);
                }
            }
        }
        None
    }
}

fn text_of(hwnd: HWND) -> String {
    unsafe {
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; len as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }
}

/// Captures the window to a PNG file. Best effort: returns an error
/// instead of failing the test when the platform cannot capture.
///
/// The capture uses `PrintWindow`, which asks the window to paint
/// itself into a bitmap — so it also works while the window is
/// hidden or covered by other windows, unlike a screen grab.
pub fn screenshot(title: &str, path: &Path) -> Result<(), String> {
    let window = Window::find_by_title(title)
        .ok_or_else(|| format!("window {title:?} not found"))?;
    window.capture(path)
}

impl Window {
    /// Captures this window, including its title bar, to a PNG file.
    pub fn capture(&self, path: &Path) -> Result<(), String> {
        use std::ffi::c_void;
        use std::fs::File;
        use std::mem::size_of;

        use windows::Win32::Graphics::Gdi::{
            BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection,
            DIB_RGB_COLORS, DeleteDC, DeleteObject, HGDIOBJ, SelectObject,
        };
        use windows::Win32::Storage::Xps::{PRINT_WINDOW_FLAGS, PrintWindow};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowRect, PW_RENDERFULLCONTENT,
        };

        unsafe {
            let mut rect = windows::Win32::Foundation::RECT::default();
            GetWindowRect(self.0, &mut rect).map_err(|e| format!("GetWindowRect: {e}"))?;
            let width = rect.right - rect.left;
            let height = rect.bottom - rect.top;
            if width <= 0 || height <= 0 {
                return Err(format!("window has empty bounds ({width}x{height})"));
            }

            // A top-down 32 bpp DIB section: rows arrive in order.
            let header = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            };
            let info = BITMAPINFO {
                bmiHeader: header,
                ..Default::default()
            };

            let hdc = CreateCompatibleDC(None);
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bitmap = CreateDIBSection(
                Some(hdc),
                &info,
                DIB_RGB_COLORS,
                &mut bits,
                None,
                0,
            )
            .map_err(|e| format!("CreateDIBSection: {e}"))?;
            let old = SelectObject(hdc, HGDIOBJ(bitmap.0));

            // PW_RENDERFULLCONTENT: render the real content. The
            // window paints itself into our bitmap, so this works
            // even when nothing of it is on screen.
            let printed = PrintWindow(
                self.0,
                hdc,
                PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT),
            );

            let mut rgba = Vec::with_capacity((width * height * 4) as usize);
            if !printed.as_bool() || bits.is_null() {
                SelectObject(hdc, old);
                let _ = DeleteObject(HGDIOBJ(bitmap.0));
                let _ = DeleteDC(hdc);
                return Err("PrintWindow failed".into());
            }
            let src = std::slice::from_raw_parts(bits as *const u8, (width * height * 4) as usize);
            let (src, _) = src.as_chunks::<4>();
            for pixel in src {
                // DIB sections are BGRA; PNG wants RGBA.
                rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], 255]);
            }

            SelectObject(hdc, old);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            let _ = DeleteDC(hdc);

            if let Some(parent) = path.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let file = File::create(path).map_err(|e| format!("create {}: {e}", path.display()))?;
            let mut encoder = png::Encoder::new(file, width as u32, height as u32);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            let mut writer = encoder
                .write_header()
                .map_err(|e| format!("png header: {e}"))?;
            writer
                .write_image_data(&rgba)
                .map_err(|e| format!("png data: {e}"))?;
            Ok(())
        }
    }
}
