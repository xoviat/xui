//! The Windows backend: window lookup by pid and title, `WM_*`
//! message injection for clicks, `SendInput` keystrokes, and
//! `PrintWindow` screenshots that work even when the window is
//! covered.

use std::ffi::c_void;
use std::mem::size_of;

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HGDIOBJ, RGBQUAD,
};
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::Controls::{TCIF_TEXT, TCITEMW, TCM_GETITEMCOUNT, TCM_GETITEMRECT, TCM_GETITEMW};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumChildWindows, EnumWindows, GetClassNameW, GetClientRect, GetWindowTextW,
    GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SendMessageW, SetForegroundWindow,
    HTCLOSE, PW_RENDERFULLCONTENT, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_NCLBUTTONDOWN, WM_NCLBUTTONUP,
};

use crate::{Error, Rect, Result, Screenshot};

/// `MK_LBUTTON` — the wParam of a left-button message.
const MOUSE_LEFT: usize = 0x0001;

/// The native window handle, behind the public API.
pub type Handle = isize;

fn native(handle: Handle) -> HWND {
    HWND(handle as *mut c_void)
}

fn handle_of(hwnd: HWND) -> Handle {
    hwnd.0 as isize
}

fn from_wide(buffer: &[u16]) -> String {
    let length = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..length])
}

fn window_text(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; 1024];
    let length = unsafe { GetWindowTextW(hwnd, &mut buffer) };
    from_wide(&buffer[..length.max(0) as usize])
}

fn class_name(hwnd: HWND) -> String {
    let mut buffer = vec![0u16; 256];
    let length = unsafe { GetClassNameW(hwnd, &mut buffer) };
    from_wide(&buffer[..length.max(0) as usize])
}

struct FindWindowContext {
    pid: u32,
    title: String,
    found: Option<HWND>,
}

unsafe extern "system" fn find_window_probe(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let context = unsafe { &mut *(lparam.0 as *mut FindWindowContext) };
    let mut target_pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut target_pid)) };
    if target_pid == context.pid
        && unsafe { IsWindowVisible(hwnd) }.as_bool()
        && window_text(hwnd) == context.title
    {
        context.found = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

/// Find the visible top-level window of `pid` whose title
/// exactly matches `title`.
pub fn find_window(pid: u32, title: &str) -> Result<Option<Handle>> {
    let mut context = FindWindowContext {
        pid,
        title: title.to_string(),
        found: None,
    };
    let outcome =
        unsafe { EnumWindows(Some(find_window_probe), LPARAM(&mut context as *mut _ as isize)) };
    if let Err(error) = outcome
        && context.found.is_none()
    {
        return Err(Error::Platform(format!("EnumWindows failed: {error}")));
    }
    Ok(context.found.map(handle_of))
}

pub fn window_title(handle: Handle) -> Result<String> {
    Ok(window_text(native(handle)))
}

struct ChildContext {
    class: String,
    text: String,
    found: Option<HWND>,
}

unsafe extern "system" fn child_probe(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let context = unsafe { &mut *(lparam.0 as *mut ChildContext) };
    // Window class names are case-insensitive on Windows
    // ("Button", "Static", "Edit"); control text is not.
    if class_name(hwnd).eq_ignore_ascii_case(&context.class)
        && window_text(hwnd) == context.text
    {
        context.found = Some(hwnd);
        return BOOL(0);
    }
    BOOL(1)
}

fn find_child(parent: Handle, class: &str, text: &str) -> Option<Handle> {
    let mut context = ChildContext {
        class: class.to_string(),
        text: text.to_string(),
        found: None,
    };
    let _ = unsafe {
        EnumChildWindows(
            Some(native(parent)),
            Some(child_probe),
            LPARAM(&mut context as *mut _ as isize),
        )
    };
    // The probe stops the enumeration by returning FALSE when it
    // matches, so a FALSE result here means "found", not "failed".
    context.found.map(handle_of)
}

/// The first child of `parent` whose class and text both match.
pub fn child_by_text(parent: Handle, class: &str, text: &str) -> Result<Option<Handle>> {
    Ok(find_child(parent, class, text))
}

/// The client area of a window, `(width, height)`.
pub fn client_size(handle: Handle) -> Result<(i32, i32)> {
    let mut rect = RECT::default();
    unsafe { GetClientRect(native(handle), &mut rect) }
        .map_err(|error| Error::Platform(format!("GetClientRect failed: {error}")))?;
    Ok((rect.right - rect.left, rect.bottom - rect.top))
}

/// Inject a left click at client coordinates of `handle` —
/// `WM_LBUTTONDOWN`/`WM_LBUTTONUP` posted to the target, which
/// performs its own hit-testing exactly as for a real click.
pub fn click_at(handle: Handle, x: i32, y: i32) -> Result<()> {
    let lparam = LPARAM(((y as u32) << 16 | (x as u32)) as isize);
    unsafe {
        PostMessageW(Some(native(handle)), WM_LBUTTONDOWN, WPARAM(MOUSE_LEFT), lparam)
            .map_err(|error| Error::Platform(format!("PostMessage failed: {error}")))?;
        PostMessageW(Some(native(handle)), WM_LBUTTONUP, WPARAM(0), lparam)
            .map_err(|error| Error::Platform(format!("PostMessage failed: {error}")))?;
    }
    Ok(())
}

fn key_input(scan_unit: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: scan_unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Focus the window, then type `text` as unicode keystrokes.
pub fn type_text(handle: Handle, text: &str) -> Result<()> {
    if !unsafe { SetForegroundWindow(native(handle)) }.as_bool() {
        return Err(Error::Platform(
            "SetForegroundWindow failed (is another window holding focus?)".into(),
        ));
    }
    for unit in text.encode_utf16() {
        let inputs = [
            key_input(unit, KEYEVENTF_UNICODE),
            key_input(unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP),
        ];
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(Error::Platform(format!(
                "SendInput delivered {sent} of {} events",
                inputs.len()
            )));
        }
    }
    Ok(())
}

/// The text of the first child whose class matches.
pub fn child_text(parent: Handle, class: &str) -> Result<Option<String>> {
    struct TextContext {
        class: String,
        text: Option<String>,
    }
    unsafe extern "system" fn probe(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let context = unsafe { &mut *(lparam.0 as *mut TextContext) };
        if class_name(hwnd).eq_ignore_ascii_case(&context.class) {
            context.text = Some(window_text(hwnd));
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut context = TextContext {
        class: class.to_string(),
        text: None,
    };
    let ok = unsafe {
        EnumChildWindows(
            Some(native(parent)),
            Some(probe),
            LPARAM(&mut context as *mut _ as isize),
        )
    };
    if context.text.is_none() && !ok.as_bool() {
        return Err(Error::Platform("EnumChildWindows failed".into()));
    }
    Ok(context.text)
}

/// Locate a tab by its label: the tab control's handle plus the
/// item's rectangle in the control's client coordinates. The
/// label comes back through `TCM_GETITEMW` + `TCIF_TEXT`.
pub fn tab_item(handle: Handle, text: &str) -> Result<(Handle, Rect)> {
    let tab_control = find_child(handle, "SysTabControl32", "")
        .ok_or_else(|| Error::NotFound("a tab control".into()))?;

    let count = unsafe {
        SendMessageW(
            native(tab_control),
            TCM_GETITEMCOUNT,
            Some(WPARAM(0)),
            Some(LPARAM(0)),
        )
    }
    .0 as i32;

    for index in 0..count {
        let mut label = vec![0u16; 256];
        let mut item: TCITEMW = unsafe { std::mem::zeroed() };
        item.mask = TCIF_TEXT;
        item.pszText = windows::core::PWSTR(label.as_mut_ptr());
        item.cchTextMax = label.len() as i32;
        unsafe {
            SendMessageW(
                native(tab_control),
                TCM_GETITEMW,
                Some(WPARAM(index as usize)),
                Some(LPARAM(std::ptr::from_mut(&mut item) as isize)),
            );
        }
        let mut rect = RECT::default();
        unsafe {
            SendMessageW(
                native(tab_control),
                TCM_GETITEMRECT,
                Some(WPARAM(index as usize)),
                Some(LPARAM(std::ptr::from_mut(&mut rect) as isize)),
            );
        }
        if from_wide(&label) != text {
            continue;
        }
        return Ok((
            tab_control,
            Rect {
                x: rect.left,
                y: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
            },
        ));
    }
    Err(Error::NotFound(format!("a tab titled {text:?}")))
}

/// Close the window through the title bar's ✕: the
/// `WM_NCLBUTTONDOWN(HTCLOSE)`/`WM_NCLBUTTONUP` sequence a real
/// click on the button sends.
pub fn close_window(handle: Handle) -> Result<()> {
    unsafe {
        PostMessageW(
            Some(native(handle)),
            WM_NCLBUTTONDOWN,
            WPARAM(HTCLOSE as usize),
            LPARAM(0),
        )
        .map_err(|error| Error::Platform(format!("PostMessage failed: {error}")))?;
        PostMessageW(
            Some(native(handle)),
            WM_NCLBUTTONUP,
            WPARAM(HTCLOSE as usize),
            LPARAM(0),
        )
        .map_err(|error| Error::Platform(format!("PostMessage failed: {error}")))?;
    }
    Ok(())
}

/// Capture the window with `PrintWindow` into a top-down 32bpp
/// DIB, converted from BGRA to RGBA.
pub fn screenshot(handle: Handle) -> Result<Screenshot> {
    let hwnd = native(handle);
    let (width, height) = client_size(handle)?;
    if width <= 0 || height <= 0 {
        return Err(Error::Platform("the window has no client area".into()));
    }

    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return Err(Error::Platform("GetDC failed".into()));
        }
        let memory = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let previous = SelectObject(memory, bitmap.into());

        let printed = PrintWindow(hwnd, memory, PRINT_WINDOW_FLAGS(PW_RENDERFULLCONTENT));
        if !printed.as_bool() {
            let _ = SelectObject(memory, previous);
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(memory);
            let _ = ReleaseDC(None, screen);
            return Err(Error::Platform("PrintWindow failed".into()));
        }

        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: 0, // BI_RGB
            ..std::mem::zeroed()
        };
        let mut info = BITMAPINFO {
            bmiHeader: header,
            bmiColors: [RGBQUAD::default()],
        };
        let scanned = GetDIBits(
            memory,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr() as *mut c_void),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = SelectObject(memory, previous as HGDIOBJ);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(memory);
        let _ = ReleaseDC(None, screen);
        if scanned == 0 {
            return Err(Error::Platform("GetDIBits failed".into()));
        }

        // The DIB is BGRA; the public buffer is RGBA.
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Ok(Screenshot::new(width as u32, height as u32, pixels))
    }
}
