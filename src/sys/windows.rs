//! Win32 implementation of the platform layer.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{c_void, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::PathBuf;
use std::iter;
use std::rc::Rc;
use std::sync::OnceLock;

use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, SYSTEMTIME, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BitBlt, BS_HATCHED, COLOR_BTNFACE,
    COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, ScreenToClient,
    COLOR_WINDOWTEXT, CreateBrushIndirect, CreateCompatibleBitmap, CreateCompatibleDC,
    CreateDIBSection, CreateFontIndirectW, CreatePen, CreateSolidBrush, DEFAULT_GUI_FONT,
    DeleteDC, DeleteObject, DIB_RGB_COLORS, DrawTextW, DT_BOTTOM, DT_CENTER, DT_LEFT,
    DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_TOP, DT_VCENTER, DT_CALCRECT, DT_EDITCONTROL,
    DT_WORDBREAK, Ellipse, EndPaint, FillRect, GetDC, GetStockObject,
    GetTextExtentPoint32W, GetTextMetricsW, GetSysColor, HBITMAP, HBRUSH, HDC, HFONT,
    HGDIOBJ, HS_CROSS, InvalidateRect, LineTo, LOGFONTW, LOGBRUSH, MoveToEx, NULL_PEN,
    PAINTSTRUCT, PS_SOLID, ReleaseDC, SelectObject, SetBkMode, SetBrushOrgEx, SetTextColor,
    SetViewportOrgEx, SRCCOPY, TEXTMETRICW, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{
    BCM_GETIDEALSIZE, BST_CHECKED, BST_UNCHECKED, DRAWITEMSTRUCT, EM_GETPASSWORDCHAR,
    EM_SETPASSWORDCHAR, EM_SETREADONLY, PBM_SETMARQUEE, PBS_MARQUEE,
    MEASUREITEMSTRUCT, ODA_DRAWENTIRE, ODS_SELECTED, ICC_BAR_CLASSES,
    ICC_LINK_CLASS, ICC_LISTVIEW_CLASSES, ICC_PROGRESS_CLASS, ICC_TAB_CLASSES,
    ICC_TREEVIEW_CLASSES, INITCOMMONCONTROLSEX, InitCommonControlsEx, LM_GETIDEALSIZE,
    LVCFMT_CENTER, LVCFMT_LEFT, LVCFMT_RIGHT, LVCF_TEXT, LVCF_WIDTH, LVCF_FMT, LVCOLUMNW,
    LVCF_ORDER, LVIF_STATE, LVIF_TEXT, LVIS_SELECTED, LVITEMW, LVM_DELETEALLITEMS, LVM_DELETECOLUMN, LVM_GETCOLUMN, LVM_GETCOLUMNORDERARRAY, LVM_GETNEXTITEM,
    LVM_INSERTCOLUMNW, LVM_INSERTITEMW, LVM_SETCOLUMN, LVM_SETITEMSTATE, LVM_SETITEMTEXTW,
    LVM_SETEXTENDEDLISTVIEWSTYLE, LVN_ITEMACTIVATE, LVN_ITEMCHANGED, LVNI_SELECTED,
    LVS_EX_CHECKBOXES,
    LVS_EX_DOUBLEBUFFER, LVS_EX_FULLROWSELECT, LVS_EX_HEADERDRAGDROP, LVS_EX_LABELTIP,
    LVS_REPORT, LVS_SHOWSELALWAYS, LVS_SINGLESEL, NMLINK, NM_CLICK, NMHDR, NM_RETURN,
    NMMOUSE, NMLISTVIEW, PBM_GETPOS, PBM_GETRANGE,
    PBM_SETPOS, PBM_SETRANGE32, SBARS_SIZEGRIP, SBARS_TOOLTIPS, SB_SETPARTS, SB_SETTEXT,
    SB_SETTIPTEXTW, TB_AUTOSIZE, TB_ADDBUTTONSW, TB_BUTTONSTRUCTSIZE, TB_DELETEBUTTON,
    TB_ENDTRACK, TB_GETBUTTONSIZE, TB_BUTTONCOUNT, TB_THUMBPOSITION,
    TBSTATE_ENABLED, BTNS_AUTOSIZE, TB_GETIDEALSIZE, BTNS_SHOWTEXT, BTNS_SEP, TBSTYLE_LIST, TBSTYLE_FLAT,
    TBSTYLE_TOOLTIPS, TBSTYLE_WRAPABLE, CCS_NODIVIDER, CCS_NORESIZE, CCS_VERT, TCN_SELCHANGE, TCIF_TEXT, TBBUTTON,
    TCITEMW, TBM_GETRANGEMAX, TBM_GETRANGEMIN, TBM_SETPOS, TBM_SETRANGEMAX, TBM_SETRANGEMIN,
    TBS_TOOLTIPS, TBS_VERT, TCM_ADJUSTRECT, TCM_GETCURSEL, TCM_GETITEMCOUNT,
    TCM_INSERTITEMW, TCM_SETCURSEL, ICC_UPDOWN_CLASS, NMUPDOWN, UDM_SETBUDDY,
    UDN_DELTAPOS,
    // DateEdit/TimeEdit (walk's dateedit.go on
    // SysDateTimePick32): the control's messages, style bits and
    // notification.
    ICC_DATE_CLASSES, DTM_GETSYSTEMTIME, DTM_SETRANGE,
    DTM_SETFORMAT, DTM_SETSYSTEMTIME, DTN_DATETIMECHANGE, DTS_SHOWNONE,
    DTS_SHORTDATEFORMAT, DTS_TIMEFORMAT, DTS_UPDOWN, GDTR_MAX, GDTR_MIN,
    GDT_NONE, GDT_VALID,
    // TreeView (walk's treeview.go): the tree control, its
    // messages and notifications.
    HTREEITEM, NMTREEVIEWW, NM_DBLCLK, TVGN_CARET, TVE_EXPAND, TVI_ROOT, TVINSERTSTRUCTW,
    TVITEMEXW_CHILDREN, TVINSERTSTRUCTW_0, TVM_GETNEXTITEM,
    TVN_ITEMEXPANDEDW,
    TVN_ITEMEXPANDINGW, TVN_SELCHANGEDW, TVS_HASBUTTONS, TVS_LINESATROOT,
    TVS_SHOWSELALWAYS, TVS_TRACKSELECT,
};
use windows::Win32::UI::Shell::{
    DragAcceptFiles, DragFinish, DragQueryFileW, HDROP,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree,
};
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_I4};
use windows::Win32::UI::Accessibility::{
    CLSID_AccPropServices, IAccPropServices, NotifyWinEvent, PROPID_ACC_NAME, PROPID_ACC_ROLE,
    PROPID_ACC_STATE,
};
use windows::Win32::UI::Controls::Dialogs::{
    CommDlgExtendedError, GetOpenFileNameW, GetSaveFileNameW, OFN_ALLOWMULTISELECT,
    OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_NOCHANGEDIR, OPENFILENAMEW,
};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow};
use windows::Win32::UI::Shell::{
    FileOpenDialog, FileOperation, FILEOPERATION_FLAGS, FILEOPENDIALOGOPTIONS, FOF_ALLOWUNDO,
    FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FOFX_RECYCLEONDELETE,
    FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, IFileDialog,
    IFileOperation, IFileOperationProgressSink, IShellItem, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SHCreateItemFromParsingName, ShellExecuteExW, SHELLEXECUTEINFOW, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetFocus, HOT_KEY_MODIFIERS, IsWindowEnabled, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, MOD_WIN, RegisterHotKey, SetFocus, UnregisterHotKey, VK_RETURN,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::UI::WindowsAndMessaging::{WM_DRAWITEM, WM_MEASUREITEM, WM_SETFOCUS};
use windows::core::{BOOL, HRESULT, PCWSTR, PWSTR, w};

use crate::hotkey::Modifiers;
use windows::Win32::System::LibraryLoader::GetProcAddress;
use windows::Win32::UI::Controls::TDN_HYPERLINK_CLICKED;
use windows::Win32::System::Threading::GetCurrentThreadId;

use super::{Measure, lookup};
use crate::accessibility::{AccRole, AccState};
use crate::canvas::{Canvas, PaintMode};
use crate::core::{Core, Kind};
use crate::dialog::{FileDialogKind, FileDialogSpec};
use crate::error::{Error, Result};
use crate::geometry::{
    Alignment2D, HAlign, Margins, Point, Rectangle, Size, Size96, VAlign, int_from_96dpi,
    size_from_96dpi,
};
use crate::layout::Orientation;
use crate::menu::MenuNode;
use crate::Color;

/// `TBM_GETPOS`, which windows-rs does not generate: track bar
/// messages start at `WM_USER`.
const TBM_GETPOS: u32 = 1024;

const MAIN_WINDOW_CLASS: PCWSTR = w!("XUI_MainWindow_Class");

/// The wakeup for text posted from another thread (walk's
/// `TEM_APPENDTEXT`); `lp` is the target control's id. Child
/// controls keep their system window procedure, so it is sent to
/// the parent, whose procedure is ours.
/// The class MDI children are created with — registered through
/// `register_window_class`, so they run our window procedure
/// (whose tail ends at DefMDIChildProc), as walk's
/// mdiChildWindowClass does.
const MDI_CHILD_CLASS: &str = "xui MdiChild Class";

const WM_XUI_POSTED_TEXT: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 1;
// The tray callback (walk's notifyIconMessageId): the shell posts
// it to the owner window with the mouse/NIN code in lParam.
const WM_XUI_TRAY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 2;

/// `SBT_CENTER`/`SBT_RIGHT`, which windows-rs does not generate:
/// the style bits of `SB_SETTEXT` (0x0200/0x0400, or'd with the
/// part index).
const SBT_CENTER: usize = 0x0200;
const SBT_RIGHT: usize = 0x0400;

// The natural height of each status bar, captured right after
// creation (the control sizes itself to its font then; walk lets
// it dock instead of measuring). Thread-local: creation and
// measure both run on the UI thread.
thread_local! {
    static STATUS_NATURAL: RefCell<HashMap<NativeId, i32>> =
        RefCell::new(HashMap::new());
}

// The offscreen bitmaps: the DIB plus the memory DC it is
// selected into (the DC is what `BitmapCanvas` hands out as
// its id). Thread-local: bitmaps live on the UI thread.
thread_local! {
    static BITMAPS: RefCell<HashMap<NativeId, BitmapEntry>> = RefCell::new(HashMap::new());
}

struct BitmapEntry {
    bitmap: HBITMAP,
    dc: HDC,
    previous: HGDIOBJ,
    size: crate::geometry::Size,
}

// Number edits: the wrapper id -> its (edit, up/down) children,
// and each child -> the wrapper (their notifications carry the
// child's unregistered handle, like the tab strip's).
thread_local! {
    static NUMBERS: RefCell<HashMap<NativeId, (NativeId, NativeId)>> = RefCell::new(HashMap::new());
    static NUMBER_CHILD: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());
    /// Table views whose selection is being set programmatically:
    /// the LVN_ITEMCHANGED storm of a multi-row set is swallowed
    /// and the portable side publishes once (SETTING_TEXT
    /// pattern).
    static SETTING_TABLE: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());
}

// Tab widgets: the wrapper id -> the inner SysTabControl32 (walk's
// hWndTab, sys-internal chrome like the group box frame) and the
// reverse for notifications (the inner control's id is 0, so
// NMHDR.hwndFrom identifies it). The strip's natural height,
// captured before set_bounds resizes it.
thread_local! {
    static TABS: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());
    static TAB_OF: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());
    static TAB_NATURAL: RefCell<HashMap<NativeId, i32>> = RefCell::new(HashMap::new());
}

/// A synthetic id for offscreen bitmaps (they have no native
/// handle of their own to use). Ids only index the `BITMAPS` map.
fn next_id() -> NativeId {
    thread_local! {
        static NEXT: Cell<NativeId> = const { Cell::new(1) };
    }
    NEXT.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

/// Wakes the UI thread to drain `queue_posted_text` for `id` —
/// a message to the control's parent, which carries our window
/// procedure (or the control itself if the parent is not ours,
/// which the drain tolerates).
/// The window with this id is gone: close the browser
/// controller keyed by it (REVIEW: removal paths).
pub(crate) fn forget_webview(id: NativeId) {
    #[cfg(feature = "webview")]
    super::webview_windows::shutdown(id);
    #[cfg(not(feature = "webview"))]
    let _ = id;
}

/// Starts the WebView2 engine for the host window (walk has no
/// counterpart — IE was created with the control). Feature-gated
/// with the portable module; the class is registered on demand.
#[cfg(feature = "webview")]
pub(crate) fn webview_create(host: NativeId) -> Result<()> {
    super::webview_windows::start(host)
}

#[cfg(feature = "webview")]
pub(crate) fn webview_navigate(id: NativeId, uri: &str) -> Result<()> {
    super::webview_windows::navigate(id, uri)
}

#[cfg(feature = "webview")]
pub(crate) fn webview_load_html(id: NativeId, html: &str) -> Result<()> {
    super::webview_windows::load_html(id, html)
}

/// The window with this id is gone: drop this backend's maps
/// keyed by it (the portable registries go through
/// `application::forget_window`).
pub(crate) fn forget_native_window(id: NativeId) {
    // try_with: Core::drop runs this, and a drop can arrive while
    // thread locals are already tearing down (the MDI frame's
    // registry dies with them) — the stage-39 crash class.
    let _ = MENU_BARS.try_with(|bars| bars.borrow_mut().remove(&id));
}

pub(crate) fn post_wake(id: NativeId, generation: u32) {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetParent, PostMessageW};
        let hwnd = HWND(id as _);
        let target = GetParent(hwnd).unwrap_or(hwnd);
        // `wp` carries the generation: the receiver drops the
        // wake if the id now belongs to another window.
        if PostMessageW(
            Some(target),
            WM_XUI_POSTED_TEXT,
            WPARAM(generation as usize),
            LPARAM(id),
        )
        .is_err()
        {
            // The control is gone: drop its queue so nothing
            // lingers for an id that will never drain.
            let _ = crate::sys::take_posted_text(id, generation);
        }
    }
}
const COMPOSITE_CLASS: PCWSTR = w!("XUI_Composite_Class");
const WEBVIEW_CLASS: PCWSTR = w!("XUI_WebView_Class");
const CUSTOM_WIDGET_CLASS: PCWSTR = w!("XUI_CustomWidget_Class");

/// Default top-level window size, in 1/96 inch units.
const DEFAULT_WINDOW_SIZE: Size96 = Size96::new(800, 600);

// The form whose dialog keys (Tab, Enter, ...) `IsDialogMessage`
// translates. Walk tracks this with window groups; with the forms of
// this stage a single slot suffices.
thread_local! {
    static ACTIVE_FORM: Cell<NativeId> = const { Cell::new(0) };
}

thread_local! {
    /// Group box container id → its `BS_GROUPBOX` frame, which is
    /// chrome: sys-internal, resized with the container, and the
    /// carrier of its title (walk's hWndGroupBox).
    static FRAMES: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());

    /// Group box container id → its layout inset, the area below the
    /// title (walk's compositePos).
    static INSETS: RefCell<HashMap<NativeId, Margins>> = RefCell::new(HashMap::new());
}

use super::NativeId;

// ---------------------------------------------------------------------------
// Window classes and fonts
// ---------------------------------------------------------------------------

fn ensure_window_classes() -> Result<()> {
    static REGISTERED: OnceLock<()> = OnceLock::new();
    if REGISTERED.get().is_some() {
        return Ok(());
    }

    unsafe {
        // As walk does in initWindowWithCfg: register the common
        // control classes (progress bar, track bar, ...) once.
        let init = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_LINK_CLASS
                | ICC_LISTVIEW_CLASSES
                | ICC_PROGRESS_CLASS
                | ICC_TAB_CLASSES
                | ICC_TREEVIEW_CLASSES
                | ICC_BAR_CLASSES
                | ICC_UPDOWN_CLASS
                | ICC_DATE_CLASSES,
        };
        let _ = InitCommonControlsEx(&init);

        let hinstance = GetModuleHandleW(PCWSTR::null())
            .map_err(|e| Error::Platform(format!("GetModuleHandleW: {e}")))?;

        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wnd_proc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: HINSTANCE(hinstance.0),
            hIcon: Default::default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            // COLOR_WINDOW + 1: ask the system for the default brush.
            hbrBackground: HBRUSH(((COLOR_WINDOW.0 + 1) as usize) as *mut c_void),
            lpszMenuName: PCWSTR::null(),
            lpszClassName: MAIN_WINDOW_CLASS,
        };
        let _ = RegisterClassW(&class);

        let composite = WNDCLASSW {
            lpszClassName: COMPOSITE_CLASS,
            ..class
        };
        let _ = RegisterClassW(&composite);

        // walk's customWidgetWindowClass, with the same wnd_proc:
        // the paint messages are kind-specific in dispatch.
        let custom_widget = WNDCLASSW {
            lpszClassName: CUSTOM_WIDGET_CLASS,
            ..class
        };
        let _ = RegisterClassW(&custom_widget);

        // The browser host class: the same wnd_proc — bounds and
        // focus for a WebView are kind-specific in dispatch.
        let webview = WNDCLASSW {
            lpszClassName: WEBVIEW_CLASS,
            ..class
        };
        let _ = RegisterClassW(&webview);
    }

    let _ = REGISTERED.set(());
    Ok(())
}

fn mul_div(a: i32, b: i32, c: i32) -> i32 {
    ((i64::from(a) * i64::from(b) + i64::from(c) / 2) / i64::from(c)) as i32
}

/// The default control font, "MS Shell Dlg 2" at 8 point, as walk's
/// `defaultFont`. Cached per DPI for the lifetime of the process, like
/// walk's font cache.
fn default_font(dpi: u32) -> HFONT {
    thread_local! {
        static FONTS: RefCell<HashMap<u32, HFONT>> = RefCell::new(HashMap::new());
    }

    FONTS.with(|fonts| {
        if let Some(&font) = fonts.borrow().get(&dpi) {
            return font;
        }

        let mut face = [0u16; 32];
        for (dst, src) in face.iter_mut().zip("MS Shell Dlg 2".encode_utf16()) {
            *dst = src;
        }
        let logfont = LOGFONTW {
            lfHeight: -mul_div(8, dpi as i32, 72),
            lfWeight: 400, // FW_NORMAL
            lfFaceName: face,
            ..Default::default()
        };
        let font = unsafe { CreateFontIndirectW(&logfont) };
        fonts.borrow_mut().insert(dpi, font);
        font
    })
}

/// Gives a newly created control the default font, so that measuring
/// uses the same font the control draws with.
fn apply_default_font(id: NativeId) {
    unsafe {
        let hwnd = HWND(id as _);
        let dpi = GetDpiForWindow(hwnd);
        let dpi = if dpi == 0 { 96 } else { dpi };
        let font = default_font(dpi);
        SendMessageW(
            hwnd,
            WM_SETFONT,
            Some(WPARAM(font.0 as usize)),
            Some(LPARAM(1)), // redraw
        );
    }
}

// ---------------------------------------------------------------------------
// Message dispatch. Native messages are translated into portable
// notifications here; walk does the same in each widget's WndProc.
// ---------------------------------------------------------------------------

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // Notifications from child controls go to the control that sent
    // them, as in walk's ContainerBase.WndProc.
    if msg == WM_COMMAND
        && lp.0 != 0
        && let Some(core) = lookup(lp.0 as NativeId)
            .or_else(|| {
                NUMBER_CHILD
                    .with(|children| children.borrow().get(&lp.0).copied())
                    .and_then(lookup)
            })
    {
        let code = ((wp.0 >> 16) & 0xffff) as u16; // HIWORD
        route_command(&core, code);
        return LRESULT(0);
    }

    // Track bar scrolling goes to the parent with the source
    // control in lParam; walk routes WM_HSCROLL/WM_VSCROLL to the
    // control the same way in ContainerBase.WndProc.
    if (msg == WM_HSCROLL || msg == WM_VSCROLL)
        && lp.0 != 0
        && let Some(core) = lookup(lp.0 as NativeId)
    {
        route_scroll(&core, (wp.0 & 0xffff) as u16); // LOWORD
        return LRESULT(0);
    }

    if let Some(core) = lookup(hwnd.0 as NativeId)
        && let Some(result) = dispatch(&core, msg, wp.0, lp.0)
    {
        return LRESULT(result);
    }

    // MDI routing (walk): the frame's unhandled messages go to
    // DefFrameProc (menu/child/activation behavior — the
    // standard MDI keyboard included), the children's to
    // DefMDIChildProc.
    if let Some(core) = lookup(hwnd.0 as NativeId) {
        // try_with: the OS may still deliver messages while the
        // thread locals are tearing down at process exit.
        let is_frame = MDI_FRAMES
            .try_with(|frames| frames.borrow().contains(&core.id))
            .unwrap_or(false);
        if is_frame {
            let client = MDI_CLIENTS
                .try_with(|clients| clients.borrow().get(&core.id).copied())
                .unwrap_or(None)
                .map(|id| HWND(id as *mut c_void));
            return unsafe { DefFrameProcW(hwnd, client, msg, wp, lp) };
        }
        if core.kind == Kind::MdiChild {
            return unsafe { DefMDIChildProcW(hwnd, msg, wp, lp) };
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Translates a control notification code into a portable event.
fn route_command(core: &Rc<Core>, code: u16) {
    // Win32 notification codes: BN_CLICKED is 0, EN_CHANGE is 768.
    match core.kind {
        Kind::PushButton if code == BN_CLICKED as u16 => core.raise_clicked(),
        Kind::CheckBox if code == BN_CLICKED as u16 => {
            // walk's CheckBox.WndProc publishes the state change
            // before the Button chain raises the click.
            core.raise_checked_changed();
            core.raise_clicked();
        }
        Kind::ListBox if code == LBN_SELCHANGE as u16 => core.raise_current_index_changed(),
        Kind::ListBox if code == LBN_DBLCLK as u16 => core.raise_item_activated(),
        // walk's ComboBox: CBN_SELCHANGE is the selection
        // change (the list-only variant has no other codes
        // worth publishing).
        Kind::ComboBox if code == CBN_SELCHANGE as u16 => core.raise_current_index_changed(),
        Kind::LineEdit if code == EN_CHANGE as u16 => core.raise_text_changed(),
        Kind::NumberEdit if code == EN_CHANGE as u16 => {
            // The number edit's field changed: commit the parsed
            // value — a half-typed "-" does not parse and is
            // ignored, as walk's numberLineEdit refuses it.
            if let Some(value) = number_text(core.id).and_then(|text| text.trim().parse().ok()) {
                crate::widgets::NumberEdit(core.clone()).commit(value);
            }
        }
        Kind::TextEdit | Kind::LogView if code == EN_CHANGE as u16 => {
            // walk's TextEdit.WndProc: the change is announced and
            // a compact edit re-measures — its height follows the
            // wrapped text (LogView is never compact, so for it
            // only the announcement runs).
            core.raise_text_changed();
            if core.compact_height.get() {
                crate::layout::request_layout(core);
            }
        }
        Kind::RadioButton if code == BN_CLICKED as u16 => {
            // The group dance and the click, as walk's
            // RadioButton.WndProc + Button.WndProc do.
            crate::widgets::radio_button_clicked(core);
        }
        _ => {}
    }
}

/// Translates a track bar scroll code into a portable event.
fn route_scroll(core: &Core, code: u16) {
    // walk's Slider.WndProc publishes on TB_THUMBPOSITION and
    // TB_ENDTRACK; TB_THUMBTRACK only while Tracking is set, which
    // is not exposed yet.
    if core.kind == Kind::Slider
        && (code == TB_THUMBPOSITION as u16 || code == TB_ENDTRACK as u16)
    {
        core.raise_value_changed();
    }
}

/// The number edit's field text (walk reads it from its
/// `numberLineEdit`).
fn number_text(wrapper: NativeId) -> Option<String> {
    let (edit, _) = NUMBERS.with(|numbers| numbers.borrow().get(&wrapper).copied())?;
    unsafe {
        let hwnd = HWND(edit as *mut c_void);
        let length = GetWindowTextLengthW(hwnd);
        if length == 0 {
            return Some(String::new());
        }
        let mut buffer = vec![0u16; length as usize + 1];
        let copied = GetWindowTextW(hwnd, &mut buffer);
        Some(String::from_utf16_lossy(&buffer[..copied as usize]))
    }
}

/// A NUL-terminated UTF-16 buffer as a String — the link
/// control's `szID`/`szUrl` fields.
fn utf16_z(buffer: &[u16]) -> String {
    let len = buffer
        .iter()
        .position(|&c| c == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

fn dispatch(core: &Rc<Core>, msg: u32, wp: usize, lp: isize) -> Option<isize> {
    // A posted text arrives from any thread as a message on the
    // parent (child windows keep their system window procedure, so
    // the wake goes where our procedure runs); `lp` carries the
    // control that queued it.
    if msg == WM_XUI_POSTED_TEXT {
        let generation = wp as u32;
        let id = lp as NativeId;
        // Generation check (REVIEW: a destroyed HWND's id can be
        // reused): a poke for the dead window must not drain the
        // new one.
        if crate::sys::lookup(id).is_some_and(|core| core.generation == generation) {
            crate::widgets::drain_posted_text(id, generation);
            crate::progressindicator::drain(id);
            crate::application::drain_synchronized(id);
        }
        return Some(0);
    }
    if msg == WM_XUI_TRAY && core.kind == Kind::MainWindow {
        crate::widgets::notifyicon::tray_callback(core.id, lp as u32);
        return Some(0);
    }
    // Owner-draw for the list (walk's ListBox.WndProc): the
    // system sends these to the PARENT with the list's control
    // id — the styler measures and draws through them.
    if msg == WM_MEASUREITEM {
        let mis = unsafe { &mut *(lp as *mut MEASUREITEMSTRUCT) };
        let core = lookup(mis.CtlID as NativeId)?;
        if core.kind != Kind::ListBox {
            return None;
        }
        let styler = core.item_styler.borrow();
        let styler = styler.as_ref()?;
        let dpi = dpi(core.id);
        let measure = crate::widgets::ListMeasure(core.id);
        mis.itemHeight = styler.default_item_height(dpi, &measure) as u32;
        return Some(1);
    }
    if msg == WM_DRAWITEM {
        let dis = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
        let core = lookup(dis.CtlID as NativeId)?;
        if core.kind != Kind::ListBox {
            return None;
        }
        let styler = core.item_styler.borrow();
        let styler = styler.as_ref()?;
        if dis.itemID == u32::MAX || dis.itemAction.0 & ODA_DRAWENTIRE.0 == 0 {
            return Some(1);
        }
        use crate::widgets::{ListItemStyle, ListMeasure, ListBox};
        let hwnd = HWND(core.id as *mut c_void);
        let focused = unsafe { GetFocus() } == hwnd;
        let selected = dis.itemState.0 & ODS_SELECTED.0 != 0;
        let mut style = ListItemStyle {
            index: dis.itemID as usize,
            text: list_item_text(core.id, dis.itemID as usize),
            bounds: Rectangle::new(
                dis.rcItem.left,
                dis.rcItem.top,
                dis.rcItem.right - dis.rcItem.left,
                dis.rcItem.bottom - dis.rcItem.top,
            ),
            background_color: if selected {
                if focused {
                    sys_color(COLOR_HIGHLIGHT)
                } else {
                    sys_color(COLOR_BTNFACE)
                }
            } else {
                sys_color(COLOR_WINDOW)
            },
            text_color: if selected && focused {
                sys_color(COLOR_HIGHLIGHTTEXT)
            } else {
                sys_color(COLOR_WINDOWTEXT)
            },
            // walk's contrast rule: a black text color means a
            // black line, otherwise white.
            line_color: if sys_color(COLOR_WINDOWTEXT) == Color::BLACK {
                Color::BLACK
            } else {
                Color::WHITE
            },
            canvas: Some(Canvas::from_context(dis.hDC.0 as isize)),
        };
        styler.style_item(&mut style, &ListMeasure(core.id), dpi(core.id));
        let _ = ListBox(core.clone());
        return Some(1);
    }

    // The widget mouse events (walk's MouseDown/Up/Move/DoubleClick
    // on the widget): client coordinates in lParam, and the
    // capture keeps move/up coming while a drag leaves the sash
    // (walk's splitterHandle drag).
    if matches!(
        msg,
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN
            | WM_RBUTTONUP | WM_RBUTTONDBLCLK | WM_MOUSEMOVE
    ) {
        use crate::widgets::MouseButton;
        use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
        let x = (lp as u32 & 0xffff) as i16 as i32;
        let y = ((lp as u32 >> 16) & 0xffff) as i16 as i32;
        let button = if matches!(msg, WM_RBUTTONDOWN | WM_RBUTTONUP | WM_RBUTTONDBLCLK) {
            MouseButton::Right
        } else {
            MouseButton::Left
        };
        let which = match msg {
            WM_LBUTTONDOWN | WM_RBUTTONDOWN => 0,
            WM_LBUTTONUP | WM_RBUTTONUP => 1,
            WM_MOUSEMOVE => 2,
            _ => 3,
        };
        if msg == WM_LBUTTONDOWN || msg == WM_RBUTTONDOWN {
            unsafe {
                let _ = SetCapture(HWND(core.id as *mut c_void));
            }
        }
        if msg == WM_LBUTTONUP || msg == WM_RBUTTONUP {
            unsafe {
                let _ = ReleaseCapture();
            }
        }
        core.raise_mouse(which, x, y, button);
    }
    if msg == WM_SETFOCUS && core.kind == Kind::WebView {
        // The browser child takes keyboard focus through its
        // controller (REVIEW: focus needs the native operation).
        #[cfg(feature = "webview")]
        super::webview_windows::on_focus(core.id);
        return Some(0);
    }

    if msg == WM_GETDLGCODE
        && matches!(core.kind, Kind::TextEdit | Kind::LogView | Kind::TreeView)
    {
        // walk's TextEdit.WndProc: the multiline edit wants Enter
        // (it inserts a newline) plus selection and navigation
        // keys, so IsDialogMessage does not turn Enter into a
        // default-button click.
        return Some(if wp == VK_RETURN.0 as usize {
            DLGC_WANTALLKEYS as isize
        } else {
            (DLGC_HASSETSEL | DLGC_WANTARROWS | DLGC_WANTCHARS) as isize
        });
    }

    if msg == WM_CTLCOLORSTATIC {
        // Static controls ask their parent for colors: draw the text
        // transparently over the parent background, like walk does.
        unsafe {
            let hdc = HDC(wp as *mut c_void);
            SetTextColor(hdc, COLORREF(GetSysColor(COLOR_WINDOWTEXT)));
            SetBkMode(hdc, TRANSPARENT);
        }
        // COLOR_WINDOW + 1: the system brush matching the class
        // background.
        return Some((COLOR_WINDOW.0 + 1) as isize);
    }

    // The self-drawn widgets' messages (walk's CustomWidget
    // WndProc; an ImageView is a CustomWidget subclass there) —
    // and any widget that carries a background, which is painted
    // through the same path (walk fills SetBackground before the
    // callback runs).
    let self_drawn = matches!(core.kind, Kind::CustomWidget | Kind::ImageView);
    let has_background =
        BACKGROUNDS.with(|backgrounds| backgrounds.borrow().contains_key(&core.id));
    if self_drawn || has_background {
        match msg {
            WM_PAINT => {
                paint_custom_widget(core, wp);
                return Some(0);
            }
            WM_ERASEBKGND => {
                // walk: anything but PaintNormal skips the system's
                // erase — the callback owns the background — and a
                // set background is painted by us too (in
                // WM_PAINT), so never let the system erase over
                // it.
                let has_background = BACKGROUNDS
                    .with(|backgrounds| backgrounds.borrow().contains_key(&core.id));
                return if core.paint_mode.get() == PaintMode::Normal && !has_background {
                    None
                } else {
                    Some(1)
                };
            }
            WM_PRINTCLIENT => {
                // walk forwards to WM_PAINT with the caller's HDC.
                paint_custom_widget(core, wp);
                return Some(0);
            }
            WM_WINDOWPOSCHANGED => {
                let pos = unsafe { &*(lp as *const WINDOWPOS) };
                if core.invalidates_on_resize.get() && pos.flags.0 & SWP_NOSIZE.0 == 0 {
                    invalidate(core.id);
                }
                return None;
            }
            _ => {}
        }
    }

    if msg == WM_DROPFILES {
        // walk's OnDropFiles: the HDROP carries the paths; finish
        // the transfer before publishing.
        unsafe {
            let hdrop = HDROP(wp as *mut c_void);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut files: Vec<PathBuf> = Vec::with_capacity(count as usize);
            for index in 0..count {
                let mut buffer = vec![0u16; 32 * 1024];
                let length = DragQueryFileW(hdrop, index, Some(&mut buffer));
                // Exact wide-to-path: no lossy conversion, so
                // non-UTF-8 names survive (Path is the API here).
                files.push(PathBuf::from(OsString::from_wide(
                    &buffer[..length as usize],
                )));
            }
            DragFinish(hdrop);
            core.raise_drop_files(files);
            return Some(0);
        }
    }

    // The form-style messages (WM_NOTIFY, the lp==0 WM_COMMAND
    // path for menus and toolbar buttons, ...) belong to every
    // window of ours — a toolbar or status bar inside a composite
    // gets them there too. The arms that are genuinely form-only
    // gate themselves on MainWindow (see dispatch_form).
    dispatch_form(core, msg, wp, lp)
}

fn dispatch_form(core: &Rc<Core>, msg: u32, wp: usize, lp: isize) -> Option<isize> {
    if msg == WM_DESTROY {
        // One native id leaves with this window: drop the
        // registries keyed by it (REVIEW: removal paths). The
        // generation tag already stops stale wakes; this frees
        // the memory and this backend's menu-bar entry.
        crate::application::forget_window(core.id);
        // Close the browser controller with its host so late
        // callbacks find nothing to touch (REVIEW).
        #[cfg(feature = "webview")]
        if core.kind == Kind::WebView {
            super::webview_windows::shutdown(core.id);
        }
    }
    match msg {
        // An MDI child died: the portable frame drops it from
        // its list and republishes the active child if needed
        // (walk's removeChild via WM_DESTROY).
        WM_DESTROY if core.kind == Kind::MdiChild => {
            if let Some(frame) = MDI_CHILDREN
                .try_with(|children| children.borrow().get(&core.id).copied())
                .unwrap_or(None)
            {
                crate::widgets::mdi::child_destroyed(frame, core.id);
            }
            None
        }
        // WM_MDIACTIVATE goes to both children: lParam is the
        // newly activated one (walk's updateActiveChild).
        WM_MDIACTIVATE if core.kind == Kind::MdiChild => {
            if let Some(frame) = MDI_CHILDREN
                .try_with(|children| children.borrow().get(&core.id).copied())
                .unwrap_or(None)
            {
                crate::widgets::mdi::active_child_changed(frame, lp as NativeId);
            }
            None
        }
        // An MDI frame has no layout: the status bar sits at the
        // bottom and the client fills the rest (walk's
        // layoutBars + layoutMDIClient).
        WM_WINDOWPOSCHANGED
            if MDI_FRAMES
                .try_with(|frames| frames.borrow().contains(&core.id))
                .unwrap_or(false) =>
        {
            mdi_layout(core);
            None
        }
        // A width-dependent styler re-measures every row when
        // the list is resized (walk's WM_WINDOWPOSCHANGED ->
        // ensureVisibleItemsHeightUpToDate).
        WM_WINDOWPOSCHANGED if core.kind == Kind::ListBox => {
            let pos = unsafe { &*(lp as *const WINDOWPOS) };
            if pos.flags.0 & SWP_NOSIZE.0 == 0 && !core.item_styler.borrow().is_none() {
                let width = client_size(core.id).width;
                if width != core.list_last_width.get() {
                    crate::widgets::ListBox(core.clone()).apply_item_heights();
                }
            }
            None
        }
        // Only forms lay themselves out (walk's FormBase.WndProc)
        // — and forms record their frame for the settings save
        // (walk reads its WINDOWPLACEMENT in close(), after our
        // loop has already seen the destroy).
        WM_WINDOWPOSCHANGED if matches!(core.kind, Kind::MainWindow | Kind::Dialog | Kind::Splitter) => {
            if let Some(frame) = window_frame(core.id) {
                core.geometry.borrow_mut().window_frame = frame;
            }
            let pos = unsafe { &*(lp as *const WINDOWPOS) };
            if pos.flags.0 & SWP_SHOWWINDOW.0 != 0 {
                crate::layout::start_layout(core);
            }
            if pos.flags.0 & SWP_NOSIZE.0 == 0 {
                // Growing the window from inside start_layout sends a
                // nested message; the guard makes that a no-op.
                crate::layout::start_layout(core);
            }
            None
        }

        WM_GETMINMAXINFO => {
            // As in walk: without a layout (or while a layout pass is
            // running) the minimum size is left to the defaults.
            if core.in_layout.get() || core.layout.borrow().is_none() {
                return None;
            }
            let client_min = min_client_size(core);
            let track = outer_size_from_client(core.id, client_min);
            let mmi = unsafe { &mut *(lp as *mut MINMAXINFO) };
            mmi.ptMinTrackSize = POINT {
                x: track.width,
                y: track.height,
            };
            Some(0)
        }

        WM_NOTIFY if lp != 0 => {
            let hdr = unsafe { &*(lp as *const NMHDR) };
            // UDN_DELTAPOS is walk's third notification into this
            // dispatch (besides NM_CLICK/NM_RETURN and the tab
            // strip's TCN_SELCHANGE).
            if hdr.code == NM_CLICK
                || hdr.code == NM_RETURN
                || hdr.code == TCN_SELCHANGE
                || hdr.code == UDN_DELTAPOS
                || hdr.code == DTN_DATETIMECHANGE
                || hdr.code == LVN_ITEMCHANGED
                || hdr.code == LVN_ITEMACTIVATE
                || hdr.code == TVN_SELCHANGEDW
                || hdr.code == TVN_ITEMEXPANDINGW
                || hdr.code == TVN_ITEMEXPANDEDW
                || hdr.code == NM_DBLCLK
            {
                // The sending control: its identifier where it has
                // one, else its window (toolbars and the inner tab
                // strip are created without ids), else the wrapper
                // behind an inner tab strip.
                let hwnd = hdr.hwndFrom.0 as NativeId;
                let source = lookup(hdr.idFrom as NativeId)
                    .or_else(|| lookup(hwnd))
                    .or_else(|| {
                        NUMBER_CHILD
                            .with(|children| children.borrow().get(&hwnd).copied())
                            .and_then(lookup)
                    })
                    .or_else(|| {
                        TAB_OF.with(|tabs| tabs.borrow().get(&hwnd).copied())
                            .and_then(lookup)
                    });
                if let Some(target) = source {
                match target.kind {
                    // A status bar item was clicked (walk's
                    // StatusBar.WndProc on NM_CLICK): `NMMOUSE`
                    // overlays the header, with the part index
                    // in `dwItemSpec`.
                    Kind::StatusBar if hdr.code == NM_CLICK => {
                        let mouse = unsafe { &*(lp as *const NMMOUSE) };
                        if let Some(item) = target.status_items.borrow().get(mouse.dwItemSpec) {
                            item.clicked.publish();
                            return Some(0);
                        }
                    }
                    // A link label link was activated (walk's
                    // LinkLabel.WndProc): `NMLINK` overlays the
                    // header, carrying the link's index, id
                    // and URL.
                    Kind::LinkLabel => {
                        let nml = unsafe { &*(lp as *const NMLINK) };
                        target.raise_link_activated(crate::widgets::LinkLabelLink {
                            index: nml.item.iLink.max(0) as usize,
                            id: utf16_z(&nml.item.szID),
                            url: utf16_z(&nml.item.szUrl),
                        });
                        return Some(0);
                    }
                    // The up/down buddy moved (walk's
                    // NumberEdit.WndProc on UDN_DELTAPOS):
                    // increment the value by the step — walk's
                    // `incrementValue(-iDelta * increment)`, which
                    // clamps to the range; the control's own
                    // position change is let through, as walk
                    // does.
                    Kind::NumberEdit if hdr.code == UDN_DELTAPOS => {
                        let down = unsafe { &*(lp as *const NMUPDOWN) };
                        let edit = crate::widgets::NumberEdit(target.clone());
                        let increment = edit.increment();
                        let (min, max) = edit.range();
                        let next = (target.number_value.get()
                            - f64::from(down.iDelta) * increment)
                        .clamp(min, max);
                        if next != target.number_value.get() {
                            let _ = number_set_value(target.id, next);
                            edit.commit(next);
                        }
                        return Some(0);
                    }
                    // The date/time value changed (walk's
                    // DTN_DATETIMECHANGE in DateEdit.WndProc):
                    // read the control and commit through the
                    // portable half — commit's equality check
                    // collapses the echo of a programmatic set.
                    Kind::DateEdit if hdr.code == DTN_DATETIMECHANGE => {
                        if let Ok(date) = date_edit_date(target.id) {
                            crate::widgets::DateEdit(target.clone()).commit(date);
                        }
                        return Some(0);
                    }
                    Kind::TimeEdit if hdr.code == DTN_DATETIMECHANGE => {
                        if let Ok(time) = time_edit_time(target.id) {
                            crate::widgets::TimeEdit(target.clone()).commit(time);
                        }
                        return Some(0);
                    }
                    // The table selection changed (walk's
                    // TableView.WndProc on LVN_ITEMCHANGED): only
                    // state changes that SELECT a row publish — a
                    // move deselects and selects, so this stays
                    // once per new selection (walk publishes on
                    // both, its handler re-reads the same state).
                    Kind::TableView if hdr.code == LVN_ITEMCHANGED => {
                        let setting = SETTING_TABLE
                            .try_with(|setting| setting.borrow().contains(&target.id))
                            .unwrap_or(false);
                        let view = unsafe { &*(lp as *const NMLISTVIEW) };
                        let selected_bit = LVIS_SELECTED.0;
                        if !setting
                            && view.uChanged.contains(LVIF_STATE)
                            && (view.uNewState & selected_bit) != 0
                        {
                            target.raise_table_selection_changed();
                        }
                        return Some(0);
                    }
                    // walk's ItemActivated: LVN_ITEMACTIVATE
                    // arrives for a double-click or Enter on a
                    // row (NMLISTVIEW, like the selection
                    // notification).
                    Kind::TableView if hdr.code == LVN_ITEMACTIVATE => {
                        let view = unsafe { &*(lp as *const NMLISTVIEW) };
                        if view.iItem >= 0 {
                            target.raise_table_item_activated(view.iItem as usize);
                        }
                        return Some(0);
                    }
                    // The selection moved (walk's
                    // TreeView.WndProc on TVN_SELCHANGEDW): the
                    // caret item is the current one — publish
                    // through the portable half.
                    Kind::TreeView if hdr.code == TVN_SELCHANGEDW => {
                        let setting = SETTING_TREE
                            .try_with(|setting| setting.borrow().contains(&target.id))
                            .unwrap_or(false);
                        if !setting {
                            target.raise_tree_current_item_changed();
                        }
                        return Some(0);
                    }
                    // Walk's lazy population: the children are
                    // inserted the first time the item expands
                    // (TVN_ITEMEXPANDING with TVE_EXPAND).
                    Kind::TreeView if hdr.code == TVN_ITEMEXPANDINGW => {
                        let tree = unsafe { &*(lp as *const NMTREEVIEWW) };
                        if tree.action.0 & TVE_EXPAND.0 != 0 {
                            expand_tree_children(target.id, tree.itemNew.hItem);
                        }
                        return Some(0);
                    }
                    // Walk's ExpandedChanged: the item and the
                    // action (expand/collapse) just happened.
                    Kind::TreeView if hdr.code == TVN_ITEMEXPANDEDW => {
                        let tree = unsafe { &*(lp as *const NMTREEVIEWW) };
                        if let Some(item) =
                            tree_item_for_handle(target.id, tree.itemNew.hItem)
                        {

                            crate::treeview::raise_expanded_changed(&target, item);
                        }
                        return Some(0);
                    }
                    // Activation (double click; walk's NM_DBLCLK
                    // arm on the tree).
                    Kind::TreeView if hdr.code == NM_DBLCLK => {
                        target.raise_tree_item_activated();
                        return Some(0);
                    }
                    // The user switched tabs (walk's
                    // TabWidget.WndProc on TCN_SELCHANGE): read the
                    // new selection and flip the pages through the
                    // portable half.
                    Kind::TabWidget if hdr.code == TCN_SELCHANGE => {
                        let current =
                            unsafe { SendMessageW(hdr.hwndFrom, TCM_GETCURSEL, None, None) }.0;
                        if current >= 0 {
                            crate::widgets::apply_current(&target, current as usize);
                        }
                        return Some(0);
                    }
                    _ => {}
                }
                }
            }
            None
        }

        WM_COMMAND => {
            // Menu, accelerator and dialog commands (lParam == 0).
            // Enter (IDOK) presses the focused push button, as in
            // walk's dialogs; walk's PushButton.WndProc does this with
            // a subclass, this achieves the same without one.
            let low = (wp as u32) & 0xffff;
            let high = ((wp as u32) >> 16) & 0xffff;
            if lp == 0 && high == 0 && crate::menu::action_triggered(low as NativeId) {
                return Some(0);
            }
            if lp == 0 && high == 0 && low == IDOK.0 as u32 {
                // walk's Dialog.WndProc: the dialog's default
                // button; without one, the focused push button
                // (what walk's PushButton subclass does for Enter).
                if core.kind == Kind::Dialog
                    && let Some(default) = core.dialog_default.borrow().upgrade()
                {
                    default.raise_clicked();
                    return Some(0);
                }
                let focus = unsafe { GetFocus() };
                if let Some(focused) = lookup(focus.0 as NativeId)
                    && focused.kind == Kind::PushButton
                {
                    focused.raise_clicked();
                    return Some(0);
                }
            }
            if lp == 0
                && high == 0
                && low == IDCANCEL.0 as u32
                && core.kind == Kind::Dialog
                && let Some(cancel) = core.dialog_cancel.borrow().upgrade()
            {
                // Escape / the cancel button (walk's cancelButton).
                cancel.raise_clicked();
                return Some(0);
            }
            None
        }

        // walk's FormBase.close: persist while the window is
        // still alive — this runs before DefWindowProc destroys it
        // (the post-loop backstop covers exits without a close).
        WM_CLOSE if core.kind == Kind::MainWindow => {
            crate::settings::save_window_persistence(core);
            None
        }
        // A dialog's destruction ends its modal wait only — the
        // owner keeps running (walk's Dialog.Run returns).
        WM_DESTROY if core.kind == Kind::Dialog => {
            // Two separate borrows: the condition's temporary
            // would otherwise live into the block and
            // `borrow_mut` would panic inside the window
            // procedure (the loop then never sees `done`).
            let is_modal = MODAL.with(|modal| modal.borrow().running == Some(core.id));
            if is_modal {
                let owner = MODAL.with(|modal| {
                    let mut modal = modal.borrow_mut();
                    modal.done = true;
                    modal.owner
                });
                // The destroy may have run inside GetMessage's
                // synchronous wait (a SendMessage chain), where the
                // loop cannot see `done` until something arrives in
                // the queue — nudge it through the owner, which is
                // alive by construction.
                if let Some(owner) = owner {
                    unsafe {
                        let _ = PostMessageW(
                            Some(HWND(owner as *mut c_void)),
                            WM_NULL,
                            WPARAM(0),
                            LPARAM(0),
                        );
                    }
                }
            }
            None
        }
        // Only a form's destruction ends the loop (walk's
        // FormBase.WndProc); children are destroyed with it.
        WM_DESTROY if core.kind == Kind::MainWindow => {
            post_quit(0);
            None
        }

        // Periodic UI timers (gh-6): wParam is the id we passed
        // to SetTimer. A not-kept id (stale, self-stopped,
        // window gone) kills the native timer as well; the
        // registry — not KillTimer alone — is what keeps a
        // queued tick from reaching user code.
        WM_TIMER => {
            let timer = crate::timer::TimerId::from_raw(wp as u64);
            let keep = crate::timer::fire(core.id, core.generation, timer);
            if !keep {
                stop_timer(core.id, timer);
            }
            Some(0)
        }
        WM_HOTKEY => {
            // The id is the hotkey's; a stale one (window gone,
            // id reused) simply does not match.
            crate::hotkey::fire(core.id, core.generation, wp as u32);
            Some(0)
        }

        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The interface used by the portable layer
// ---------------------------------------------------------------------------

/// The form's minimum client size, for `WM_GETMINMAXINFO`. Port of
/// walk's `FormBase.WndProc` handling of that message; the minimum
/// tracking size is a Win32 concept, so it lives here with the rest
/// of the message handling.
fn min_client_size(form: &Rc<Core>) -> Size {
    let mut ctx = crate::layout::LayoutCtx::new(dpi(form.id));
    let client = client_size(form.id);
    crate::layout::box_min_size_for_size(form, client, &mut ctx)
}

pub(crate) fn create_widget(
    kind: Kind,
    parent: Option<NativeId>,
    title: &str,
    orientation: Orientation,
) -> Result<NativeId> {
    ensure_window_classes()?;
    let hinstance = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|e| Error::Platform(format!("GetModuleHandleW: {e}")))?;

    // Before the title is converted: DateEdit's creation hint
    // (the none option) is a plain string compare.
    let date_none = title == "none";
    let title: Vec<u16> = title.encode_utf16().chain(iter::once(0)).collect();
    let title = PCWSTR(title.as_ptr());

    unsafe {
        // BS_PUSHBUTTON is 0, so the push button style needs no bit.
        let (class, style, exstyle) = match kind {
            Kind::MainWindow => (MAIN_WINDOW_CLASS, WS_OVERLAPPEDWINDOW, WS_EX_CONTROLPARENT),
            // walk's dialogWindowClass: caption, system menu and a
            // thick frame (resizable, as NewDialog asks), with the
            // control-parent extended style for tab navigation.
            Kind::Dialog => (
                MAIN_WINDOW_CLASS,
                WS_CAPTION | WS_SYSMENU | WS_THICKFRAME,
                WS_EX_CONTROLPARENT,
            ),
            Kind::Composite => (COMPOSITE_CLASS, WS_CHILD | WS_VISIBLE, WS_EX_CONTROLPARENT),
            Kind::Label => (w!("STATIC"), WS_CHILD | WS_VISIBLE, Default::default()),
            // walk's TableView: the system list view in report
            // mode (walk registers its own window class around
            // one and uses LVS_OWNERDATA virtualization; v1 adds
            // rows directly — see tableview.rs's module docs).
            Kind::TableView => (
                w!("SysListView32"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | WS_BORDER.0
                        | LVS_REPORT
                        | LVS_SHOWSELALWAYS,
                ),
                WS_EX_CONTROLPARENT,
            ),
            // walk's NewTreeView: the system tree view with
            // buttons, root lines, always-show selection and
            // track select, plus a client edge.
            Kind::TreeView => (
                w!("SysTreeView32"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | WS_BORDER.0
                        | TVS_HASBUTTONS
                        | TVS_LINESATROOT
                        | TVS_SHOWSELALWAYS
                        | TVS_TRACKSELECT,
                ),
                WS_EX_CLIENTEDGE,
            ),
            // walk's LinkLabel: the SysLink common control, whose
            // text carries the link markup.
            Kind::LinkLabel => (
                w!("SysLink"),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0),
                Default::default(),
            ),
            Kind::PushButton => (
                w!("BUTTON"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                Default::default(),
            ),
            Kind::CheckBox => (
                w!("BUTTON"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | BS_AUTOCHECKBOX as u32,
                ),
                Default::default(),
            ),
            Kind::LineEdit => (
                w!("EDIT"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | ES_AUTOHSCROLL as u32,
                ),
                WS_EX_CLIENTEDGE,
            ),
            // walk's TextEdit and its LogView cousin: the
            // multiline edit with Enter wanted by the dialog
            // manager (LogView.WndProc handles WM_GETDLGCODE the
            // same way).
            Kind::TextEdit | Kind::LogView => (
                w!("EDIT"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | ES_MULTILINE as u32
                        | ES_WANTRETURN as u32,
                ),
                WS_EX_CLIENTEDGE,
            ),
            // walk's NewListBoxWithStyle default style.
            Kind::ListBox => (
                w!("LISTBOX"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | WS_BORDER.0 | WS_VSCROLL.0
                        | WS_HSCROLL.0 | LBS_NOTIFY as u32 | LBS_NOINTEGRALHEIGHT as u32,
                ),
                Default::default(),
            ),
            // walk's NewDropDownBox: the list-only combo.
            Kind::ComboBox => (
                w!("COMBOBOX"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | WS_VSCROLL.0
                        | CBS_DROPDOWNLIST as u32,
                ),
                Default::default(),
            ),
            Kind::ProgressBar => (
                w!("msctls_progress32"),
                WS_CHILD | WS_VISIBLE,
                Default::default(),
            ),
            Kind::Slider => (
                w!("msctls_trackbar32"),
                WINDOW_STYLE(
                    WS_CHILD.0 | WS_VISIBLE.0 | WS_TABSTOP.0 | TBS_TOOLTIPS
                        | if orientation == Orientation::Vertical {
                            TBS_VERT
                        } else {
                            0
                        },
                ),
                Default::default(),
            ),
            // walk: no WS_TABSTOP at creation — the group's
            // updateTabStops manages the group's single tab stop.
            Kind::RadioButton => (
                w!("BUTTON"),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_AUTORADIOBUTTON as u32),
                Default::default(),
            ),
            // walk registers its own class for custom widgets; the
            // paint mode decides how WM_ERASEBKGND behaves. An
            // ImageView is walk's CustomWidget subclass — same
            // class, same messages.
            Kind::CustomWidget | Kind::ImageView => (
                CUSTOM_WIDGET_CLASS,
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0),
                Default::default(),
            ),
            // walk's status bar: the common control with its size
            // grip and tooltips.
            Kind::StatusBar => (
                w!("msctls_statusbar32"),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | SBARS_SIZEGRIP | SBARS_TOOLTIPS),
                Default::default(),
            ),
            // walk's TabWidget: a wrapper window (its own class
            // with CONTROLPARENT) hosting an inner tab control —
            // the two-window shape of walk's NewTabWidget.
            Kind::TabWidget => (
                COMPOSITE_CLASS,
                WS_CHILD | WS_VISIBLE,
                WS_EX_CONTROLPARENT,
            ),
            // walk's Spacer: an empty window (walk registers its
            // own spacer class; a static is equivalent here — the
            // layout gives it its size from the portable flags).
            Kind::Spacer => (
                w!("STATIC"),
                WS_CHILD | WS_VISIBLE,
                Default::default(),
            ),
            // walk's NumberEdit: a wrapper hosting the
            // right-aligned number edit and its up/down buddy
            // (walk's numberEditWindowClass).
            Kind::NumberEdit => (
                COMPOSITE_CLASS,
                WS_CHILD | WS_VISIBLE,
                WS_EX_CONTROLPARENT,
            ),
            // walk's DateEdit: the common date picker with its
            // dropdown calendar (DTS_SHORTDATEFORMAT); the
            // creation title carries the none option — the
            // control fixes DTS_SHOWNONE at creation (walk
            // passes it in its style).
            Kind::DateEdit => (
                w!("SysDateTimePick32"),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | WINDOW_STYLE(
                        DTS_SHORTDATEFORMAT
                            | if date_none { DTS_SHOWNONE } else { 0 },
                    ),
                Default::default(),
            ),
            // xui's TimeEdit: the same control in time format
            // with the up/down spinner — walk shows time only
            // inside DateEdit's format string and never exposes
            // the spinner; this is the WinForms DateTimePicker's
            // Format = Time + ShowUpDown = true.
            Kind::TimeEdit => (
                w!("SysDateTimePick32"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(DTS_TIMEFORMAT | DTS_UPDOWN),
                Default::default(),
            ),
            // walk's toolbar: the common control, flat with list
            // style so the button text sits beside its (absent)
            // icon.
            // walk's toolbar styles: vertical bars sit in
            // CCS_VERT|CCS_NORESIZE without the list style
            // (ImageAboveText), horizontal ones wrap with text
            // beside the (absent) icon.
            Kind::ToolBar => (
                w!("ToolbarWindow32"),
                if orientation == Orientation::Vertical {
                    WINDOW_STYLE(
                        WS_CHILD.0
                            | WS_VISIBLE.0
                            | CCS_NODIVIDER as u32
                            | TBSTYLE_FLAT
                            | TBSTYLE_TOOLTIPS
                            | CCS_VERT as u32
                            | CCS_NORESIZE as u32,
                    )
                } else {
                    WINDOW_STYLE(
                        WS_CHILD.0
                            | WS_VISIBLE.0
                            | CCS_NODIVIDER as u32
                            | TBSTYLE_FLAT
                            | TBSTYLE_TOOLTIPS
                            | TBSTYLE_LIST
                            | TBSTYLE_WRAPABLE,
                    )
                },
                Default::default(),
            ),
            // A group box is a container in our own class — so child
            // notifications keep reaching our window procedure —
            // with the BS_GROUPBOX frame created below as chrome,
            // matching walk's two-window design.
            Kind::GroupBox => (
                COMPOSITE_CLASS,
                WS_CHILD | WS_VISIBLE,
                WS_EX_CONTROLPARENT,
            ),
            // The splitter is a plain container that positions
            // its children itself (walk's splitterWindowClass is
            // equally just a container); the sashes are its thin
            // draggable children (walk's splitterHandle).
            Kind::Splitter => (
                COMPOSITE_CLASS,
                WS_CHILD | WS_VISIBLE,
                WS_EX_CONTROLPARENT,
            ),
            Kind::Sash => (
                COMPOSITE_CLASS,
                WS_CHILD | WS_VISIBLE,
                Default::default(),
            ),
            // An external widget brings its own (registered)
            // class — the create path below uses `external_class`
            // instead of the table's class.
            Kind::External => (
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE,
                Default::default(),
            ),
            // MDI children arrive through WM_MDICREATE (never
            // through here); the arm keeps the match total, as
            // walk's child windows are its own class.
            Kind::MdiChild => (
                COMPOSITE_CLASS,
                WS_CHILD | WS_VISIBLE,
                Default::default(),
            ),
            // The browser host: a child of our own class (the
            // controller is created inside it once WebView2
            // initializes). Never reached feature-less —
            // `WebView::new` fails first.
            Kind::WebView => (
                WEBVIEW_CLASS,
                WS_CHILD | WS_VISIBLE | WS_TABSTOP,
                Default::default(),
            ),
        };

        let hwnd = if matches!(kind, Kind::MainWindow | Kind::Dialog) {
            // Position by the system, size at the system DPI; the size
            // is re-applied below so that it is honored even if the
            // position is CW_USEDEFAULT.
            let system_dpi = GetDpiForSystem();
            let size = size_from_96dpi(DEFAULT_WINDOW_SIZE, system_dpi);
            // A dialog's owner is the Win32 owner window (walk's
            // InitWindow passes it); a main window has none.
            let owner = parent.map(|id| HWND(id as *mut c_void));
            let hwnd = CreateWindowExW(
                exstyle,
                class,
                title,
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                size.width,
                size.height,
                owner,
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|e| Error::Platform(format!("CreateWindowExW: {e}")))?;

            let dpi = GetDpiForWindow(hwnd);
            let dpi = if dpi == 0 { system_dpi } else { dpi };
            let size = size_from_96dpi(DEFAULT_WINDOW_SIZE, dpi);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                size.width,
                size.height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            hwnd
        } else {
            let parent = parent
                .map(|id| HWND(id as *mut c_void))
                .ok_or_else(|| Error::Invalid("child widget without parent".into()))?;
            let external = PENDING_CLASS.with(|pending| pending.borrow_mut().take());
            let external_wide: Option<Vec<u16>> = external
                .as_ref()
                .map(|name| name.encode_utf16().chain(std::iter::once(0)).collect());
            let class = external_wide
                .as_ref()
                .map_or(class, |wide| PCWSTR(wide.as_ptr()));
            CreateWindowExW(
                exstyle,
                class,
                title,
                style,
                0,
                0,
                0,
                0,
                Some(parent),
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|e| Error::Platform(format!("CreateWindowExW: {e}")))?
        };

        let id = hwnd.0 as isize;
        apply_default_font(id);

        if kind == Kind::StatusBar {
            // The control sized itself to its font at creation;
            // that is the measure hint the layout needs (walk
            // docks the bar and never measures it).
            let mut rect = RECT::default();
            let _ = GetWindowRect(hwnd, &mut rect);
            STATUS_NATURAL.with(|natural| {
                natural.borrow_mut().insert(id, rect.bottom - rect.top);
            });
        }

        if kind == Kind::NumberEdit {
            // The edit and the up-down buddy (walk creates both in
            // its numberEditWindowClass; the buddy is re-bound on
            // every resize, as walk does).
            let edit = CreateWindowExW(
                WS_EX_CLIENTEDGE,
                w!("EDIT"),
                PCWSTR::null(),
                WINDOW_STYLE(
                    WS_CHILD.0
                        | WS_VISIBLE.0
                        | WS_TABSTOP.0
                        | WS_VSCROLL.0
                        | ES_AUTOHSCROLL as u32
                        | WS_BORDER.0
                        | ES_RIGHT as u32,
                ),
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|error| Error::Platform(format!("number edit: {error}")))?;
            let updown = CreateWindowExW(
                Default::default(),
                w!("msctls_updown32"),
                PCWSTR::null(),
                WS_CHILD | WS_VISIBLE,
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|error| Error::Platform(format!("up-down: {error}")))?;
            let edit_id = edit.0 as isize;
            let updown_id = updown.0 as isize;
            apply_default_font(edit_id);
            let _ = SendMessageW(
                updown,
                UDM_SETBUDDY,
                Some(WPARAM(edit.0 as usize)),
                None,
            );
            NUMBERS.with(|numbers| {
                numbers.borrow_mut().insert(id, (edit_id, updown_id));
            });
            NUMBER_CHILD.with(|children| {
                children.borrow_mut().insert(edit_id, id);
                children.borrow_mut().insert(updown_id, id);
            });
        }

        if kind == Kind::TabWidget {
            // walk's hWndTab: an inner tab control with the default
            // font, sys-internal chrome.
            let tab = CreateWindowExW(
                Default::default(),
                w!("SysTabControl32"),
                PCWSTR::null(),
                WS_CHILD | WS_CLIPSIBLINGS | WS_TABSTOP | WS_VISIBLE,
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|error| Error::Platform(format!("SysTabControl32: {error}")))?;
            let tab_id = tab.0 as isize;
            apply_default_font(tab_id);
            // The strip's natural height, before anything resizes
            // it: font height plus the control's padding.
            let height = {
                let hdc = GetDC(Some(hwnd));
                let font = SendMessageW(
                    tab,
                    WM_GETFONT,
                    None,
                    None,
                )
                .0 as isize;
                let previous = if font != 0 {
                    Some(SelectObject(hdc, HGDIOBJ(font as *mut c_void)))
                } else {
                    None
                };
                let mut metrics = TEXTMETRICW::default();
                let _ = GetTextMetricsW(hdc, &mut metrics);
                if let Some(previous) = previous {
                    let _ = SelectObject(hdc, previous);
                }
                let _ = ReleaseDC(Some(hwnd), hdc);
                metrics.tmHeight + metrics.tmExternalLeading + 8
            };
            TABS.with(|tabs| {
                tabs.borrow_mut().insert(id, tab_id);
            });
            TAB_OF.with(|tabs| {
                tabs.borrow_mut().insert(tab_id, id);
            });
            TAB_NATURAL.with(|natural| {
                natural.borrow_mut().insert(id, height);
            });
        }

        if kind == Kind::GroupBox {
            // The frame is chrome: not part of the widget tree, it
            // always covers the container (resized in set_bounds) and
            // carries the title.
            let frame = CreateWindowExW(
                Default::default(),
                w!("BUTTON"),
                PCWSTR(title.as_ptr()),
                WINDOW_STYLE(WS_CHILD.0 | WS_VISIBLE.0 | BS_GROUPBOX as u32),
                0,
                0,
                80,
                24,
                Some(hwnd),
                None,
                Some(HINSTANCE(hinstance.0)),
                None,
            )
            .map_err(|e| Error::Platform(format!("CreateWindowExW: {e}")))?;
            let frame_id = frame.0 as isize;
            apply_default_font(frame_id);
            FRAMES.with(|frames| {
                frames.borrow_mut().insert(id, frame_id);
            });

            // walk's compositePos: 1/96" padding at the sides, the
            // title height above, four native pixels below.
            let dpi = GetDpiForWindow(hwnd);
            let dpi = if dpi == 0 { 96 } else { dpi };
            let header = text_size(frame_id, "gM").height;
            INSETS.with(|insets| {
                insets.borrow_mut().insert(
                    id,
                    Margins {
                        h_near: int_from_96dpi(1, dpi),
                        v_near: header,
                        h_far: int_from_96dpi(1, dpi),
                        v_far: 4,
                    },
                );
            });
        }
        Ok(id)
    }
}

pub(crate) fn destroy(id: NativeId) {
    // try_with: a Core can drop during thread-local teardown (menu
    // action closures keep widget handles alive until their own
    // thread locals die).
    let _ = FRAMES.try_with(|frames| {
        frames.borrow_mut().remove(&id);
    });
    let _ = INSETS.try_with(|insets| {
        insets.borrow_mut().remove(&id);
    });
    let hwnd = HWND(id as _);
    unsafe {
        if !IsWindow(Some(hwnd)).as_bool() {
            return;
        }
        let _ = DestroyWindow(hwnd);
    }
}

pub(crate) fn show(id: NativeId, visible: bool) {
    let hwnd = HWND(id as _);
    unsafe {
        let _ = ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
    }
    // The controller mirrors visibility (REVIEW: visibility needs
    // the native operation, not just the host HWND).
    #[cfg(feature = "webview")]
    super::webview_windows::set_visible(id, visible);
}

pub(crate) fn set_enabled(id: NativeId, enabled: bool) {
    unsafe {
        let _ = EnableWindow(HWND(id as _), enabled);
    }
}

pub(crate) fn checked(id: NativeId) -> bool {
    unsafe {
        SendMessageW(
            HWND(id as _),
            BM_GETCHECK,
            Some(WPARAM(0)),
            Some(LPARAM(0)),
        )
        .0
            == BST_CHECKED.0 as isize
    }
}

pub(crate) fn set_checked(id: NativeId, value: bool) {
    if checked(id) == value {
        return;
    }
    let state = if value {
        BST_CHECKED.0 as usize
    } else {
        BST_UNCHECKED.0 as usize
    };
    unsafe {
        SendMessageW(
            HWND(id as _),
            BM_SETCHECK,
            Some(WPARAM(state)),
            Some(LPARAM(0)),
        );
    }
    // Win32 does not notify about programmatic checks; walk
    // publishes explicitly from SetChecked, so does the backend.
    if let Some(core) = lookup(id) {
        core.raise_checked_changed();
    }
}

pub(crate) fn set_read_only(id: NativeId, read_only: bool) -> Result<()> {
    let result = unsafe {
        SendMessageW(
            HWND(id as _),
            EM_SETREADONLY,
            Some(WPARAM(read_only as usize)),
            Some(LPARAM(0)),
        )
    };
    if result.0 == 0 {
        Err(Error::Platform("EM_SETREADONLY".into()))
    } else {
        Ok(())
    }
}

pub(crate) fn read_only(id: NativeId) -> bool {
    unsafe { GetWindowLongW(HWND(id as _), GWL_STYLE) as u32 & ES_READONLY as u32 != 0 }
}

/// Masks or reveals a LineEdit's content: `EM_SETPASSWORDCHAR`
/// with `'*'` masks, with 0 clears the mask (walk's
/// `SetPasswordChar`). `EM_GETPASSWORDCHAR` reads the mask back
/// (0 = not masked), so `password` needs no stored state.
pub(crate) fn set_password(id: NativeId, password: bool) -> Result<()> {
    unsafe {
        SendMessageW(
            HWND(id as _),
            EM_SETPASSWORDCHAR,
            Some(WPARAM(if password { '*' as usize } else { 0 })),
            None,
        );
    }
    Ok(())
}

pub(crate) fn password(id: NativeId) -> bool {
    unsafe { SendMessageW(HWND(id as _), EM_GETPASSWORDCHAR, None, None).0 != 0 }
}

/// The CustomWidget paint cycle (walk's WM_PAINT handler): begin
/// paint, wrap the HDC in a canvas, run the callback — double
/// buffered when the mode says so — and end paint.
fn paint_custom_widget(core: &Rc<Core>, wp: usize) {
    unsafe {
        let hwnd = HWND(core.id as _);
        let mut ps = PAINTSTRUCT::default();
        let hdc = if wp != 0 {
            // WM_PRINTCLIENT: the caller supplied the HDC. walk
            // reads the (zeroed) PAINTSTRUCT's rect here, which
            // paints nothing; use the client rect instead.
            HDC(wp as *mut c_void)
        } else {
            BeginPaint(hwnd, &mut ps)
        };
        if hdc.0.is_null() {
            return;
        }

        // The callback gets the full client area on every backend
        // (GTK always passed it; walk's examples read
        // ClientBounds). The DC stays clipped to the invalidated
        // region, so only the damaged pixels actually update.
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let bounds = Rectangle::new(
            client.left,
            client.top,
            client.right - client.left,
            client.bottom - client.top,
        );

        // The background (walk fills it before the callback runs)
        // — stretched from the canonical raster.
        let background = BACKGROUNDS.with(|backgrounds| {
            backgrounds.borrow().get(&core.id).cloned()
        });
        if let Some(background) = &background {
            canvas_draw_image(hdc.0 as isize, background, bounds);
        }


        if core.paint_mode.get() == PaintMode::Buffered {
            buffered_paint(core, hdc, bounds);
        } else {
            core.raise_paint(Canvas::from_context(hdc.0 as isize), bounds);
        }

        if wp == 0 {
            let _ = EndPaint(hwnd, &ps);
        }
    }
}

/// Double-buffered paint (walk's bufferedPaint): draw into a
/// compatible bitmap the size of the update region, then blit it
/// back. The buffer's origin is shifted to the update position so
/// the callback sees the same coordinates as a direct paint.
fn buffered_paint(core: &Rc<Core>, hdc: HDC, bounds: Rectangle) {
    unsafe {
        let w = bounds.width.max(1);
        let h = bounds.height.max(1);
        let buffer = CreateCompatibleDC(Some(hdc));
        let bitmap = CreateCompatibleBitmap(hdc, w, h);
        if buffer.0.is_null() || bitmap.0.is_null() {
            // walk gives up here; painting something beats painting
            // nothing, so fall back to a direct paint.
            core.raise_paint(Canvas::from_context(hdc.0 as isize), bounds);
            return;
        }
        let previous = SelectObject(buffer, HGDIOBJ(bitmap.0));
        let _ = SetViewportOrgEx(buffer, -bounds.x, -bounds.y, None);
        let _ = SetBrushOrgEx(buffer, -bounds.x, -bounds.y, None);
        core.raise_paint(Canvas::from_context(buffer.0 as isize), bounds);
        let _ = BitBlt(
            hdc,
            bounds.x,
            bounds.y,
            w,
            h,
            Some(buffer),
            bounds.x,
            bounds.y,
            SRCCOPY,
        );
        let _ = SelectObject(buffer, previous);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        let _ = DeleteDC(buffer);
    }
}

/// Walk's `Invalidate`: repaint on the next frame.
pub(crate) fn invalidate(id: NativeId) {
    unsafe {
        let _ = InvalidateRect(Some(HWND(id as _)), None, true);
    }
}

fn colorref(color: Color) -> COLORREF {
    COLORREF(((color.b as u32) << 16) | ((color.g as u32) << 8) | color.r as u32)
}

unsafe fn gdi_line(hdc: HDC, from: Point, to: Point) {
    unsafe {
        let _ = MoveToEx(hdc, from.x, from.y, None);
        let _ = LineTo(hdc, to.x, to.y);
    }
}

pub(crate) fn canvas_fill_rect(canvas: NativeId, rect: Rectangle, color: Color) {
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        let brush = CreateSolidBrush(colorref(color));
        let update = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width,
            bottom: rect.y + rect.height,
        };
        let _ = FillRect(hdc, &update, brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// One process-wide GDI+ startup, walk's package-level
/// `GdiplusStartup` (images draw through GDI+ there too).
fn gdiplus_startup() {
    use windows::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| unsafe {
        let mut token: usize = 0;
        // The header's GdiplusStartupInput::Default() sets version
        // 1; a zeroed struct (the derive default) is rejected.
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..GdiplusStartupInput::default()
        };
        let _ = GdiplusStartup(&mut token, &input, std::ptr::null_mut());
    });
}

thread_local! {
    /// The rendered background per widget (walk's background
    /// brush, kept as the canonical raster to stretch at paint).
    static BACKGROUNDS: RefCell<HashMap<NativeId, image::RgbaImage>> =
        RefCell::new(HashMap::new());
}

pub(crate) fn set_background_image(id: NativeId, image: Option<&image::RgbaImage>) {
    BACKGROUNDS.with(|backgrounds| {
        let mut backgrounds = backgrounds.borrow_mut();
        match image {
            Some(image) => {
                backgrounds.insert(id, image.clone());
            }
            None => {
                backgrounds.remove(&id);
            }
        }
    });
}

pub(crate) fn canvas_draw_image(canvas: NativeId, image: &image::RgbaImage, bounds: Rectangle) {
    use windows::Win32::Graphics::GdiPlus::{
        GdipCreateBitmapFromScan0, GdipCreateFromHDC, GdipDeleteGraphics, GdipDisposeImage,
        GdipDrawImageRectI,
    };
    // windows-rs exports the PixelFormat flag pieces but not this
    // composite: 32 bits, straight (non-premultiplied) ARGB —
    // channel layout 10, 32 bpp, GDI + Alpha + Canonical, the
    // 0x0026200A value System.Drawing reports for
    // Format32bppARGB.
    const PIXEL_FORMAT_32BPP_ARGB: i32 = ((10 | (32 << 8)) as u32
        | windows::Win32::Graphics::GdiPlus::PixelFormatGDI
        | windows::Win32::Graphics::GdiPlus::PixelFormatAlpha
        | windows::Win32::Graphics::GdiPlus::PixelFormatCanonical) as i32;
    gdiplus_startup();
    // GDI+ reads 32-bit pixels as BGRA; PixelFormat32bppARGB is
    // straight (not premultiplied) alpha, like our RGBA — only the
    // channel order changes.
    let mut bgra = Vec::with_capacity(image.pixels().len());
    for pixel in image.pixels() {
        bgra.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
    }
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        let mut graphics = std::ptr::null_mut();
        let _ = GdipCreateFromHDC(hdc, &mut graphics);
        if graphics.is_null() {
            return;
        }
        let mut bitmap = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromScan0(
            image.width() as i32,
            image.height() as i32,
            (image.width() * 4) as i32,
            PIXEL_FORMAT_32BPP_ARGB,
            Some(bgra.as_ptr()),
            &mut bitmap,
        );
        if !bitmap.is_null() {
            let _ = GdipDrawImageRectI(
                graphics,
                bitmap as _,
                bounds.x,
                bounds.y,
                bounds.width,
                bounds.height,
            );
            let _ = GdipDisposeImage(bitmap as _);
        }
        let _ = GdipDeleteGraphics(graphics);
    }
}

pub(crate) fn canvas_stroke_rect(canvas: NativeId, rect: Rectangle, color: Color) {
    // Four explicit lines: GDI's Rectangle() overshoots the
    // bottom/right edges (walk applies a sizeCorrection for it).
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        let pen = CreatePen(PS_SOLID, 1, colorref(color));
        let previous = SelectObject(hdc, HGDIOBJ(pen.0));
        let (l, t) = (rect.x, rect.y);
        let (r, b) = (rect.x + rect.width, rect.y + rect.height);
        gdi_line(hdc, Point::new(l, t), Point::new(r, t));
        gdi_line(hdc, Point::new(r, t), Point::new(r, b));
        gdi_line(hdc, Point::new(r, b), Point::new(l, b));
        gdi_line(hdc, Point::new(l, b), Point::new(l, t));
        let _ = SelectObject(hdc, previous);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

pub(crate) fn canvas_draw_line(canvas: NativeId, from: Point, to: Point, color: Color) {
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        let pen = CreatePen(PS_SOLID, 1, colorref(color));
        let previous = SelectObject(hdc, HGDIOBJ(pen.0));
        gdi_line(hdc, from, to);
        let _ = SelectObject(hdc, previous);
        let _ = DeleteObject(HGDIOBJ(pen.0));
    }
}

pub(crate) fn canvas_draw_text(
    canvas: NativeId,
    rect: Rectangle,
    text: &str,
    color: Color,
    alignment: Alignment2D,
) {
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        SetTextColor(hdc, colorref(color));
        SetBkMode(hdc, TRANSPARENT);
        let previous = SelectObject(hdc, HGDIOBJ(default_font(GetDpiForSystem()).0));

        let horizontal = match alignment.h() {
            HAlign::Near => DT_LEFT,
            HAlign::Center => DT_CENTER,
            HAlign::Far => DT_RIGHT,
        };
        let vertical = match alignment.v() {
            VAlign::Near => DT_TOP,
            VAlign::Center => DT_VCENTER,
            VAlign::Far => DT_BOTTOM,
        };
        let flags = DT_SINGLELINE | DT_NOPREFIX | horizontal | vertical;
        let mut update = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width,
            bottom: rect.y + rect.height,
        };
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        let _ = DrawTextW(hdc, &mut utf16, &mut update, flags);

        let _ = SelectObject(hdc, previous);
    }
}

/// Adds a page's tab (walk's TabPage registration): the page
/// window itself was created under the wrapper already.
pub(crate) fn tabwidget_add(tab: NativeId, _page: NativeId, title: &str) -> Result<()> {
    let Some(inner) = TABS.with(|tabs| tabs.borrow().get(&tab).copied()) else {
        return Err(Error::Invalid("tab widget without a strip".into()));
    };
    unsafe {
        let hwnd = HWND(inner as _);
        let index = SendMessageW(hwnd, TCM_GETITEMCOUNT, None, None).0;
        let mut text: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let item = TCITEMW {
            mask: TCIF_TEXT,
            pszText: windows::core::PWSTR(text.as_mut_ptr()),
            ..Default::default()
        };
        let _ = SendMessageW(
            hwnd,
            TCM_INSERTITEMW,
            Some(WPARAM(index as usize)),
            Some(LPARAM(&item as *const TCITEMW as isize)),
        );
    }
    Ok(())
}

/// The native half of a page switch (walk's `SetCurrentIndex`):
/// select the tab (programmatic selection raises no
/// `TCN_SELCHANGE`, so the caller applies the portable state — as
/// walk does with its `onSelChange` workaround) and show the
/// target page (walk's `SetVisible` in `onSelChange`).
pub(crate) fn tabwidget_select(tab: NativeId, index: usize, pages: &[NativeId]) -> Result<()> {
    let Some(inner) = TABS.with(|tabs| tabs.borrow().get(&tab).copied()) else {
        return Err(Error::Invalid("tab widget without a strip".into()));
    };
    unsafe {
        let _ = SendMessageW(
            HWND(inner as _),
            TCM_SETCURSEL,
            Some(WPARAM(index)),
            None,
        );
    }
    let _ = pages;
    Ok(())
}

/// Shows `current` and hides the other pages (walk's page
/// visibility in `onSelChange`).
pub(crate) fn tabwidget_show_pages(pages: &[NativeId], current: usize) {
    for (position, page) in pages.iter().enumerate() {
        unsafe {
            let _ = ShowWindow(
                HWND(*page as _),
                if position == current { SW_SHOW } else { SW_HIDE },
            );
        }
    }
}

/// Rebuilds a toolbar's buttons from menu nodes (walk's
/// `ToolBar.Update` from its action list): action ids as command
/// ids, so clicks arrive as plain `WM_COMMAND` and fire the same
/// action as the menu.
pub(crate) fn toolbar_set_items(id: NativeId, items: &[crate::menu::MenuNode]) -> Result<()> {
    use crate::menu::MenuNode;
    unsafe {
        let hwnd = HWND(id as _);
        // The struct size must be announced before adding buttons.
        let _ = SendMessageW(
            hwnd,
            TB_BUTTONSTRUCTSIZE,
            Some(WPARAM(std::mem::size_of::<TBBUTTON>())),
            None,
        );
        // Drop the old buttons (walk rebuilds from scratch in v1).
        let count = SendMessageW(hwnd, TB_BUTTONCOUNT, None, None).0;
        for index in (0..count).rev() {
            let _ = SendMessageW(hwnd, TB_DELETEBUTTON, Some(WPARAM(index as usize)), None);
        }
        // One wide string per button; the buffers outlive the add.
        let texts: Vec<Vec<u16>> = items
            .iter()
            .map(|node| match node {
                MenuNode::Item { text, .. } => text.encode_utf16().chain(std::iter::once(0)).collect(),
                _ => Vec::new(),
            })
            .collect();
        let buttons: Vec<TBBUTTON> = items
            .iter()
            .zip(texts.iter())
            .map(|(node, text)| match node {
                MenuNode::Item {
                    id: node_id, enabled, ..
                } => TBBUTTON {
                    iBitmap: -1,
                    idCommand: *node_id as i32,
                    fsState: if *enabled { TBSTATE_ENABLED as u8 } else { 0 },
                    // Text beside the (absent) icon — TBSTYLE_LIST
                    // shows it without MIXEDBUTTONS hiding it.
                    fsStyle: (BTNS_SHOWTEXT | BTNS_AUTOSIZE) as u8,
                    iString: text.as_ptr() as isize,
                    ..Default::default()
                },
                MenuNode::Separator => TBBUTTON {
                    fsState: 0,
                    fsStyle: BTNS_SEP as u8,
                    ..Default::default()
                },
                // Submenus are a menu concept; the toolbar skips
                // them in v1 (walk shows a dropdown button).
                _ => TBBUTTON {
                    fsState: 0,
                    fsStyle: BTNS_SEP as u8,
                    ..Default::default()
                },
            })
            .collect();
        if !buttons.is_empty() {
            let _ = SendMessageW(
                hwnd,
                TB_ADDBUTTONSW,
                Some(WPARAM(buttons.len())),
                Some(LPARAM(buttons.as_ptr() as isize)),
            );
        }
        let _ = SendMessageW(hwnd, TB_AUTOSIZE, None, None);
    }
    Ok(())
}

pub(crate) fn table_set_content(id: NativeId, spec: &crate::sys::TableContentSpec) -> Result<()> {
    let hwnd = HWND(id as *mut c_void);
    // Rebuilding rows can raise LVN_ITEMCHANGED for dropped
    // selection; content changes are not selection changes.
    SETTING_TABLE.with(|setting| setting.borrow_mut().insert(id));
    let result = table_set_content_inner(id, hwnd, spec);
    SETTING_TABLE.with(|setting| setting.borrow_mut().remove(&id));
    result
}

fn table_set_content_inner(
    id: NativeId,
    hwnd: HWND,
    spec: &crate::sys::TableContentSpec,
) -> Result<()> {
    use crate::geometry::HAlign;
    unsafe {
        // walk's extended style set (its config reduces to these),
        // plus header reordering and checkboxes from the spec.
        let mut extended = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_LABELTIP;
        if spec.columns_orderable {
            extended |= LVS_EX_HEADERDRAGDROP;
        }
        if spec.check_boxes {
            extended |= LVS_EX_CHECKBOXES;
        }
        let _ = SendMessageW(
            hwnd,
            LVM_SETEXTENDEDLISTVIEWSTYLE,
            Some(WPARAM(0)),
            Some(LPARAM(extended as isize)),
        );

        // Single vs multi selection lives in the window style
        // (walk's MultiSelection config).
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let wanted = if spec.multi_selection {
            style & !LVS_SINGLESEL
        } else {
            style | LVS_SINGLESEL
        };
        if wanted != style {
            SetWindowLongW(hwnd, GWL_STYLE, wanted as i32);
        }

        // Columns from scratch when they changed (walk clears its
        // column list on updates, but a row refresh leaves them —
        // user drags survive); a bounded loop so a control that
        // keeps answering cannot spin.
        if !spec.skip_columns {
            for _ in 0..1024 {
                if SendMessageW(hwnd, LVM_DELETECOLUMN, Some(WPARAM(0)), None).0 == 0 {
                    break;
                }
            }
        }
        let _ = SendMessageW(hwnd, LVM_DELETEALLITEMS, None, None);
        let dpi = dpi(id);
        let columns: Vec<&crate::sys::TableColumnSpec> = if spec.skip_columns {
            Vec::new()
        } else {
            spec.columns.iter().collect()
        };
        for (index, column) in columns.iter().enumerate() {
            let fmt = match column.halign {
                HAlign::Near => LVCFMT_LEFT,
                HAlign::Center => LVCFMT_CENTER,
                HAlign::Far => LVCFMT_RIGHT,
            };
            let mut text: Vec<u16> = column.title.encode_utf16().chain(std::iter::once(0)).collect();
            let column_data = LVCOLUMNW {
                mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
                fmt,
                cx: int_from_96dpi(column.width96, dpi),
                pszText: windows::core::PWSTR(text.as_mut_ptr()),
                iSubItem: index as i32,
                ..Default::default()
            };
            let _ = SendMessageW(
                hwnd,
                LVM_INSERTCOLUMNW,
                Some(WPARAM(index)),
                Some(LPARAM(&column_data as *const LVCOLUMNW as isize)),
            );
        }

        // Rows: one insert per row, one set-text per further cell
        // (walk drives virtual rows through its model callbacks).
        for (row, cells) in spec.rows.iter().enumerate() {
            let first = cells.first().map(String::as_str).unwrap_or_default();
            let mut text: Vec<u16> = first.encode_utf16().chain(std::iter::once(0)).collect();
            let item = LVITEMW {
                mask: LVIF_TEXT,
                iItem: row as i32,
                iSubItem: 0,
                pszText: windows::core::PWSTR(text.as_mut_ptr()),
                ..Default::default()
            };
            let _ = SendMessageW(
                hwnd,
                LVM_INSERTITEMW,
                None,
                Some(LPARAM(&item as *const LVITEMW as isize)),
            );
            for (column, cell) in cells.iter().enumerate().skip(1) {
                let mut text: Vec<u16> = cell.encode_utf16().chain(std::iter::once(0)).collect();
                let item = LVITEMW {
                    mask: LVIF_TEXT,
                    iItem: row as i32,
                    iSubItem: column as i32,
                    pszText: windows::core::PWSTR(text.as_mut_ptr()),
                    ..Default::default()
                };
                let _ = SendMessageW(
                    hwnd,
                    LVM_SETITEMTEXTW,
                    Some(WPARAM(row)),
                    Some(LPARAM(&item as *const LVITEMW as isize)),
                );
            }
        }
    }
    Ok(())
}

pub(crate) fn table_selected(id: NativeId) -> Vec<usize> {
    let hwnd = HWND(id as *mut c_void);
    let mut indexes = Vec::new();
    let mut current = -1isize;
    loop {
        let next = unsafe {
            SendMessageW(
                hwnd,
                LVM_GETNEXTITEM,
                Some(WPARAM(current as usize)),
                Some(LPARAM(LVNI_SELECTED as isize)),
            )
            .0
        };
        if next < 0 {
            break;
        }
        indexes.push(next as usize);
        current = next;
    }
    indexes
}

pub(crate) fn table_set_selection(id: NativeId, indexes: &[usize]) -> Result<()> {
    let hwnd = HWND(id as *mut c_void);
    // The notifications of a programmatic set are swallowed; the
    // portable side publishes once after (walk publishes from each
    // LVN — its handler re-reads the same final state, so the
    // once-per-change contract xui documents is the same result).
    SETTING_TABLE.with(|setting| setting.borrow_mut().insert(id));
    unsafe {
        // Walk's SetSelectedIndexes replaces the selection: clear
        // everything first (-1 addresses all rows), then select
        // the wanted ones. The LVN_ITEMCHANGED notifications that
        // follow publish the portable event, as walk's do.
        let mut item = LVITEMW {
            mask: LVIF_STATE,
            stateMask: LVIS_SELECTED,
            ..Default::default()
        };
        item.state = std::mem::zeroed();
        let _ = SendMessageW(
            hwnd,
            LVM_SETITEMSTATE,
            Some(WPARAM(usize::MAX)),
            Some(LPARAM(&item as *const LVITEMW as isize)),
        );
        item.state = LVIS_SELECTED;
        for index in indexes {
            item.iItem = *index as i32;
            let _ = SendMessageW(
                hwnd,
                LVM_SETITEMSTATE,
                Some(WPARAM(*index)),
                Some(LPARAM(&item as *const LVITEMW as isize)),
            );
        }
    }
    SETTING_TABLE.with(|setting| setting.borrow_mut().remove(&id));
    if let Some(core) = lookup(id) {
        core.raise_table_selection_changed();
    }
    Ok(())
}

/// The live column state in display order: `(insertion index,
/// width in native pixels)` per display position — walk reads its
/// widths, order array and title overrides here for SaveState.
pub(crate) fn table_live_state(id: NativeId, count: usize) -> Vec<(usize, i32)> {
    let hwnd = HWND(id as *mut c_void);
    if count == 0 {
        return Vec::new();
    }
    // Probe: the control answers at all?
    // Display order: which insertion index sits at each position
    // (defaults to the built order if the control refuses).
    let mut order: Vec<u32> = (0..count as u32).collect();
    unsafe {
        let result = SendMessageW(
            hwnd,
            LVM_GETCOLUMNORDERARRAY,
            Some(WPARAM(count)),
            Some(LPARAM(order.as_mut_ptr() as isize)),
        )
        .0;
        if result == 0 {
            order = (0..count as u32).collect();
        }
    }
    let order: Vec<usize> = order.into_iter().map(|slot| slot as usize).collect();
    let mut widths = vec![0i32; count];
    for (index, width) in widths.iter_mut().enumerate() {
        let mut column = LVCOLUMNW {
            mask: LVCF_WIDTH,
            ..Default::default()
        };
        let ok = unsafe {
            SendMessageW(
                hwnd,
                LVM_GETCOLUMN,
                Some(WPARAM(index)),
                Some(LPARAM(&mut column as *mut LVCOLUMNW as isize)),
            )
        }
        .0;
        if ok != 0 {
            *width = column.cx;
        }
    }
    order
        .into_iter()
        .map(|insertion| (insertion, widths.get(insertion).copied().unwrap_or(0)))
        .collect()
}

/// Applies a saved display order (insertion index per display
/// position) — walk's RestoreState setting column orders.
pub(crate) fn table_apply_order(id: NativeId, order: &[usize]) -> Result<()> {
    let hwnd = HWND(id as *mut c_void);
    for (display_position, insertion) in order.iter().enumerate() {
        let mut column = LVCOLUMNW {
            mask: LVCF_ORDER,
            iOrder: display_position as i32,
            ..Default::default()
        };
        unsafe {
            let _ = SendMessageW(
                hwnd,
                LVM_SETCOLUMN,
                Some(WPARAM(*insertion)),
                Some(LPARAM(&mut column as *mut LVCOLUMNW as isize)),
            );
        }
    }
    Ok(())
}

pub(crate) fn set_window_outer_size(id: NativeId, size: Size) {
    unsafe {
        let _ = SetWindowPos(
            HWND(id as *mut _),
            None,
            0,
            0,
            size.width.max(0),
            size.height.max(0),
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

/// The window's outer frame, live: `None` once the window is gone
/// (the core's last-known frame takes over — see
/// `settings::window_state_string`).
pub(crate) fn window_frame(id: NativeId) -> Option<crate::geometry::Rectangle> {
    let mut rect = RECT::default();
    unsafe {
        GetWindowRect(HWND(id as *mut _), &mut rect).ok()?;
    }
    Some(crate::geometry::Rectangle::new(
        rect.left,
        rect.top,
        rect.right - rect.left,
        rect.bottom - rect.top,
    ))
}

pub(crate) fn set_window_position(id: NativeId, point: crate::geometry::Point) {
    unsafe {
        let _ = SetWindowPos(
            HWND(id as *mut _),
            None,
            point.x,
            point.y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOZORDER,
        );
    }
}

/// Formats a value as walk's zero-decimal edit does (integers
/// without a fractional part read as whole numbers).
fn format_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// Writes the value into the child edit (walk's
/// `setTextFromValue`); no EN_CHANGE follows a WM_SETTEXT in a
/// single-line edit, so the portable side publishes itself, as
/// with LineEdit.
pub(crate) fn number_set_value(id: NativeId, value: f64) -> Result<()> {
    let Some((edit, _)) = NUMBERS.with(|numbers| numbers.borrow().get(&id).copied()) else {
        return Err(Error::Invalid("number edit without a field".into()));
    };
    let text = format_number(value);
    set_text(edit as NativeId, &text)
}

/// The range lives portably (walk clamps in its edit too); the
/// up-down's own range is 16 bits for text buddies, so Windows
/// gets no native range — deltas are clamped as they arrive.
pub(crate) fn number_set_range(_id: NativeId, _min: f64, _max: f64) -> Result<()> {
    Ok(())
}

/// The step arrives with each UDN_DELTAPOS (walk's
/// `edit.increment`), so Windows applies it directly — nothing
/// native to configure.
pub(crate) fn number_set_increment(_id: NativeId, _increment: f64) -> Result<()> {
    Ok(())
}

// ---- DateEdit/TimeEdit: walk's DateEdit on SysDateTimePick32 ----

/// The date/time widget's own window (a child id is its hwnd).
fn date_hwnd(id: NativeId) -> HWND {
    HWND(id as _)
}

fn date_to_systemtime(date: jiff::civil::Date) -> SYSTEMTIME {
    SYSTEMTIME {
        wYear: date.year() as u16,
        wMonth: date.month() as u16,
        wDay: date.day() as u16,
        ..Default::default()
    }
}

fn systemtime_to_date(st: &SYSTEMTIME) -> Result<jiff::civil::Date> {
    jiff::civil::Date::new(st.wYear as i16, st.wMonth as i8, st.wDay as i8)
        .map_err(|e| Error::Platform(format!("SYSTEMTIME date: {e}")))
}

/// The control's current date (walk's `systemTime`): `None` when
/// it shows no date (`GDT_NONE`, only with `DTS_SHOWNONE`).
pub(crate) fn date_edit_date(id: NativeId) -> Result<Option<jiff::civil::Date>> {
    let mut st = SYSTEMTIME::default();
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_GETSYSTEMTIME,
            Some(WPARAM(0)),
            Some(LPARAM(&mut st as *mut SYSTEMTIME as isize)),
        )
    };
    if ret.0 as u32 == GDT_VALID.0 {
        Ok(Some(systemtime_to_date(&st)?))
    } else if ret.0 as u32 == GDT_NONE.0 {
        Ok(None)
    } else {
        Err(Error::Platform(format!("DTM_GETSYSTEMTIME: {}", ret.0)))
    }
}

pub(crate) fn date_edit_set_date(id: NativeId, date: jiff::civil::Date) -> Result<()> {
    let st = date_to_systemtime(date);
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_SETSYSTEMTIME,
            Some(WPARAM(GDT_VALID.0 as usize)),
            Some(LPARAM(&st as *const SYSTEMTIME as isize)),
        )
    };
    if ret.0 == 0 {
        return Err(Error::Platform("DTM_SETSYSTEMTIME failed".into()));
    }
    Ok(())
}

pub(crate) fn date_edit_clear(id: NativeId) -> Result<()> {
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_SETSYSTEMTIME,
            Some(WPARAM(GDT_NONE.0 as usize)),
            Some(LPARAM(0)),
        )
    };
    if ret.0 == 0 {
        return Err(Error::Platform("DTM_SETSYSTEMTIME(GDT_NONE) failed".into()));
    }
    Ok(())
}

pub(crate) fn date_edit_set_range(
    id: NativeId,
    min: Option<jiff::civil::Date>,
    max: Option<jiff::civil::Date>,
) -> Result<()> {
    let mut flags = 0u32;
    let mut st = [SYSTEMTIME::default(); 2];
    if let Some(min) = min {
        flags |= GDTR_MIN;
        st[0] = date_to_systemtime(min);
    }
    if let Some(max) = max {
        flags |= GDTR_MAX;
        st[1] = date_to_systemtime(max);
    }
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_SETRANGE,
            Some(WPARAM(flags as usize)),
            Some(LPARAM(st.as_mut_ptr() as isize)),
        )
    };
    if ret.0 == 0 && flags != 0 {
        return Err(Error::Platform("DTM_SETRANGE failed".into()));
    }
    Ok(())
}

/// The time control's current value (for the DTN dispatch and
/// the tests' read-back).
pub(crate) fn time_edit_time(id: NativeId) -> Result<jiff::civil::Time> {
    let mut st = SYSTEMTIME::default();
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_GETSYSTEMTIME,
            Some(WPARAM(0)),
            Some(LPARAM(&mut st as *mut SYSTEMTIME as isize)),
        )
    };
    if ret.0 as u32 != GDT_VALID.0 {
        return Err(Error::Platform(format!("DTM_GETSYSTEMTIME: {}", ret.0)));
    }
    jiff::civil::Time::new(
        st.wHour as i8,
        st.wMinute as i8,
        st.wSecond as i8,
        (st.wMilliseconds as i32) * 1_000_000,
    )
    .map_err(|e| Error::Platform(format!("SYSTEMTIME time: {e}")))
}

pub(crate) fn time_edit_set_time(id: NativeId, time: jiff::civil::Time) -> Result<()> {
    let st = SYSTEMTIME {
        // The control validates the date fields even in time
        // mode (walk's timeToSystemTime fills 1601-01-01 for
        // the same reason): a zero date is refused.
        wYear: 1601,
        wMonth: 1,
        wDay: 1,
        wDayOfWeek: 0,
        wHour: time.hour() as u16,
        wMinute: time.minute() as u16,
        wSecond: time.second() as u16,
        wMilliseconds: (time.subsec_nanosecond() / 1_000_000) as u16,
    };
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_SETSYSTEMTIME,
            Some(WPARAM(GDT_VALID.0 as usize)),
            Some(LPARAM(&st as *const SYSTEMTIME as isize)),
        )
    };
    if ret.0 == 0 {
        return Err(Error::Platform("DTM_SETSYSTEMTIME failed".into()));
    }
    Ok(())
}

/// The fixed display of walk's format string: hours and minutes,
/// plus seconds when asked (walk's `timeOfDayDisplayed` sniffs
/// the format instead).
pub(crate) fn time_edit_set_show_seconds(id: NativeId, show: bool) -> Result<()> {
    let format: Vec<u16> = if show { "HH:mm:ss" } else { "HH:mm" }
        .encode_utf16()
        .chain(iter::once(0))
        .collect();
    let ret = unsafe {
        SendMessageW(
            date_hwnd(id),
            DTM_SETFORMAT,
            Some(WPARAM(0)),
            Some(LPARAM(format.as_ptr() as isize)),
        )
    };
    if ret.0 == 0 {
        return Err(Error::Platform("DTM_SETFORMAT failed".into()));
    }
    Ok(())
}

/// walk's forms accept file drops (the source of `OnDropFiles`).
pub(crate) fn enable_drops(id: NativeId) {
    unsafe {
        DragAcceptFiles(HWND(id as *mut c_void), true);
    }
}

// The icon copy each window holds (WM_SETICON retains the handle
// we pass; the previous one is destroyed only once replaced —
// walk's window does the same bookkeeping around `SetIcon`).
thread_local! {
    static WINDOW_ICONS: RefCell<HashMap<NativeId, HICON>> = RefCell::new(HashMap::new());
}

/// Builds a classic Win32 icon from straight-alpha RGBA pixels:
/// a premultiplied top-down color DIB plus an all-opaque mask
/// (walk's `createAlphaCursorOrIconFromImage` path).
fn create_icon(pixels: &image::RgbaImage) -> Option<HICON> {
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS,
        DeleteObject, HBITMAP, HGDIOBJ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};
    let (width, height) = (pixels.width() as i32, pixels.height() as i32);
    let mut color_bits: *mut c_void = std::ptr::null_mut();
    let color_info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let color = CreateDIBSection(
            None,
            &color_info,
            DIB_RGB_COLORS,
            &mut color_bits,
            None,
            0,
        )
        .ok()?;
        let buffer = std::slice::from_raw_parts_mut(
            color_bits as *mut u8,
            (width * height * 4) as usize,
        );
        for (source, target) in pixels.pixels().zip(buffer.as_chunks_mut::<4>().0) {
            let alpha = u16::from(source[3]);
            target[0] = (u16::from(source[2]) * alpha / 255) as u8;
            target[1] = (u16::from(source[1]) * alpha / 255) as u8;
            target[2] = (u16::from(source[0]) * alpha / 255) as u8;
            target[3] = source[3];
        }
        // A zeroed mask: every pixel opaque (the color bitmap's
        // alpha decides, as on modern Windows).
        let mask_stride = ((width + 31) / 32) * 4;
        let zeros = vec![0u8; (mask_stride * height) as usize];
        let mask = CreateBitmap(width, height, 1, 1, Some(zeros.as_ptr() as *const c_void));
        let info = ICONINFO {
            fIcon: windows::core::BOOL(1),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: HBITMAP(color.0),
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(HGDIOBJ(mask.0));
        let _ = DeleteObject(HGDIOBJ(color.0));
        icon
    }
}

pub(crate) fn window_set_icon(window: NativeId, pixels: &image::RgbaImage) {
    use windows::Win32::UI::WindowsAndMessaging::{ICON_BIG, ICON_SMALL, WM_SETICON};
    let Some(icon) = create_icon(pixels) else {
        return;
    };
    unsafe {
        let hwnd = HWND(window as *mut c_void);
        for which in [ICON_BIG, ICON_SMALL] {
            let _ = SendMessageW(
                hwnd,
                WM_SETICON,
                Some(WPARAM(which as usize)),
                Some(LPARAM(icon.0 as isize)),
            );
        }
    }
    if let Some(previous) = WINDOW_ICONS.with(|icons| icons.borrow_mut().insert(window, icon)) {
        // Only our own previous copy — never the class default the
        // first call returns.
        unsafe {
            let _ = DestroyIcon(previous);
        }
    }
}

/// A GDI+ ARGB color from ours: 0xAARRGGBB, the opposite channel
/// order from GDI's COLORREF.
fn gdiplus_color(color: Color) -> u32 {
    0xFF00_0000 | (u32::from(color.r) << 16) | (u32::from(color.g) << 8) | u32::from(color.b)
}

pub(crate) fn bitmap_create(
    size: crate::geometry::Size,
    pixels: Option<&image::RgbaImage>,
) -> Result<NativeId> {
    unsafe {
        let mut bits: *mut c_void = std::ptr::null_mut();
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size.width,
                // Negative: a top-down DIB, matching the RGBA row
                // order (the blit/pattern paths are ROPs and ignore
                // alpha anyway).
                biHeight: -size.height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)
            .map_err(|error| Error::Platform(format!("CreateDIBSection: {error}")))?;
        if let Some(pixels) = pixels {
            let buffer = std::slice::from_raw_parts_mut(
                bits as *mut u8,
                (size.width * size.height * 4) as usize,
            );
            for (source, target) in pixels.pixels().zip(buffer.as_chunks_mut::<4>().0) {
                target[0] = source[2];
                target[1] = source[1];
                target[2] = source[0];
                target[3] = 0xFF;
            }
        }
        let dc = CreateCompatibleDC(None);
        let previous = SelectObject(dc, HGDIOBJ(bitmap.0));
        let id = next_id();
        BITMAPS.with(|bitmaps| {
            bitmaps.borrow_mut().insert(
                id,
                BitmapEntry {
                    bitmap,
                    dc,
                    previous,
                    size,
                },
            );
        });
        Ok(id)
    }
}

pub(crate) fn bitmap_destroy(id: NativeId) {
    if let Some(entry) = BITMAPS.with(|bitmaps| bitmaps.borrow_mut().remove(&id)) {
        unsafe {
            let _ = SelectObject(entry.dc, entry.previous);
            let _ = DeleteDC(entry.dc);
            let _ = DeleteObject(HGDIOBJ(entry.bitmap.0));
        }
    }
}

pub(crate) fn canvas_from_bitmap(bitmap: NativeId) -> NativeId {
    BITMAPS.with(|bitmaps| bitmaps.borrow().get(&bitmap).map(|entry| entry.dc.0 as isize))
        .unwrap_or(0)
}

pub(crate) fn canvas_draw_bitmap(canvas: NativeId, bitmap: NativeId, at: crate::geometry::Point) {
    BITMAPS.with(|bitmaps| {
        let bitmaps = bitmaps.borrow();
        let Some(entry) = bitmaps.get(&bitmap) else {
            return;
        };
        unsafe {
            let hdc = HDC(canvas as *mut c_void);
            let _ = BitBlt(
                hdc,
                at.x,
                at.y,
                entry.size.width,
                entry.size.height,
                Some(entry.dc),
                0,
                0,
                SRCCOPY,
            );
        }
    });
}

/// walk's `BitmapBrush` through `FillRectangle`: a GDI+ texture
/// over the DIB so PNG transparency survives (walk's brush is GDI's
/// `CreatePatternBrush`, which ignores alpha).
pub(crate) fn canvas_fill_rect_pattern(
    canvas: NativeId,
    bitmap: NativeId,
    rect: crate::geometry::Rectangle,
) {
    use windows::Win32::Graphics::GdiPlus::{
        GdipCreateBitmapFromHBITMAP, GdipCreateFromHDC, GdipCreateTexture, GdipDeleteBrush,
        GdipDeleteGraphics, GdipDisposeImage, GdipFillRectangleI, WrapModeTile,
    };
    let Some(hbitmap) =
        BITMAPS.with(|bitmaps| bitmaps.borrow().get(&bitmap).map(|entry| entry.bitmap))
    else {
        return;
    };
    unsafe {
        gdiplus_startup();
        let hdc = HDC(canvas as *mut c_void);
        let mut graphics = std::ptr::null_mut();
        let _ = GdipCreateFromHDC(hdc, &mut graphics);
        if graphics.is_null() {
            return;
        }
        let mut image = std::ptr::null_mut();
        let _ = GdipCreateBitmapFromHBITMAP(
            hbitmap,
            windows::Win32::Graphics::Gdi::HPALETTE(std::ptr::null_mut()),
            &mut image,
        );
        if !image.is_null() {
            let mut texture = std::ptr::null_mut();
            let _ = GdipCreateTexture(image as *mut _, WrapModeTile, &mut texture);
            if !texture.is_null() {
                let _ = GdipFillRectangleI(
                    graphics,
                    texture as *mut _,
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                );
                let _ = GdipDeleteBrush(texture as *mut _);
            }
            let _ = GdipDisposeImage(image as *mut _);
        }
        let _ = GdipDeleteGraphics(graphics);
    }
}

/// walk's `FillEllipse` with a Brush: GDI's `Ellipse` with either a
/// solid brush or walk's hatch — `NewHatchBrush` uses
/// `CreateBrushIndirect` with `BS_HATCHED`/`HS_CROSS`, whose gaps
/// show what is underneath (no back color exists).
pub(crate) fn canvas_fill_ellipse(
    canvas: NativeId,
    rect: crate::geometry::Rectangle,
    color: Color,
    hatched: bool,
) {
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        let brush = if hatched {
            let log = LOGBRUSH {
                lbStyle: BS_HATCHED,
                lbColor: colorref(color),
                lbHatch: HS_CROSS.0 as usize,
            };
            CreateBrushIndirect(&log)
        } else {
            CreateSolidBrush(colorref(color))
        };
        let previous_brush = SelectObject(hdc, HGDIOBJ(brush.0));
        let previous_pen = SelectObject(hdc, GetStockObject(NULL_PEN));
        let _ = Ellipse(
            hdc,
            rect.x,
            rect.y,
            rect.x + rect.width,
            rect.y + rect.height,
        );
        let _ = SelectObject(hdc, previous_pen);
        let _ = SelectObject(hdc, previous_brush);
        let _ = DeleteObject(HGDIOBJ(brush.0));
    }
}

/// walk's `DrawLine` with a geometric pen: GDI+ gives width and
/// dash in one stroke (GDI's `PS_DASH` only styles one-pixel
/// pens).
pub(crate) fn canvas_draw_line_styled(
    canvas: NativeId,
    from: crate::geometry::Point,
    to: crate::geometry::Point,
    color: Color,
    width: i32,
    dash: crate::LineDash,
) {
    use windows::Win32::Graphics::GdiPlus::{
        GdipCreateFromHDC, GdipCreatePen1, GdipDeleteGraphics, GdipDeletePen, GdipDrawLineI,
        GdipSetPenDashStyle, DashStyleDash, UnitPixel,
    };
    unsafe {
        gdiplus_startup();
        let hdc = HDC(canvas as *mut c_void);
        let mut graphics = std::ptr::null_mut();
        let _ = GdipCreateFromHDC(hdc, &mut graphics);
        if graphics.is_null() {
            return;
        }
        let mut pen = std::ptr::null_mut();
        let _ = GdipCreatePen1(
            gdiplus_color(color),
            width.max(1) as f32,
            UnitPixel,
            &mut pen,
        );
        if !pen.is_null() {
            if matches!(dash, crate::LineDash::Dash) {
                let _ = GdipSetPenDashStyle(pen, DashStyleDash);
            }
            let _ = GdipDrawLineI(graphics, pen, from.x, from.y, to.x, to.y);
            let _ = GdipDeletePen(pen);
        }
        let _ = GdipDeleteGraphics(graphics);
    }
}

/// walk's `DrawPolyline` with the styled pen of its line example.
pub(crate) fn canvas_draw_polyline(
    canvas: NativeId,
    points: &[crate::geometry::Point],
    color: Color,
    width: i32,
    dash: crate::LineDash,
) {
    use windows::Win32::Graphics::GdiPlus::{
        GdipCreateFromHDC, GdipCreatePen1, GdipDeleteGraphics, GdipDeletePen, GdipDrawLinesI,
        GdipSetPenDashStyle, DashStyleDash, UnitPixel,
    };
    unsafe {
        gdiplus_startup();
        let hdc = HDC(canvas as *mut c_void);
        let mut graphics = std::ptr::null_mut();
        let _ = GdipCreateFromHDC(hdc, &mut graphics);
        if graphics.is_null() {
            return;
        }
        let mut pen = std::ptr::null_mut();
        let _ = GdipCreatePen1(
            gdiplus_color(color),
            width.max(1) as f32,
            UnitPixel,
            &mut pen,
        );
        if !pen.is_null() {
            if matches!(dash, crate::LineDash::Dash) {
                let _ = GdipSetPenDashStyle(pen, DashStyleDash);
            }
            let vertices: Vec<windows::Win32::Graphics::GdiPlus::Point> = points
                .iter()
                .map(|point| windows::Win32::Graphics::GdiPlus::Point {
                    X: point.x,
                    Y: point.y,
                })
                .collect();
            let _ = GdipDrawLinesI(graphics, pen, vertices.as_ptr(), vertices.len() as i32);
            let _ = GdipDeletePen(pen);
        }
        let _ = GdipDeleteGraphics(graphics);
    }
}

/// A `HFONT` for a canvas [`Font`](crate::Font) — walk's `NewFont`
/// goes through `CreateFont`; the size is points, so the height is
/// the DPI-scaled em height (negative = character height).
unsafe fn canvas_font(font: &crate::Font, dpi: u32) -> HFONT {
    let mut log = LOGFONTW {
        lfHeight: -mul_div(font.point_size, dpi as i32, 72),
        // FW_BOLD / FW_NORMAL.
        lfWeight: if font.bold { 700 } else { 400 },
        lfItalic: u8::from(font.italic),
        ..Default::default()
    };
    let family: Vec<u16> = font.family.encode_utf16().collect();
    let len = family.len().min(log.lfFaceName.len() - 1);
    log.lfFaceName[..len].copy_from_slice(&family[..len]);
    unsafe { CreateFontIndirectW(&log) }
}

/// walk's `Canvas.DrawText(text, font, color, bounds, format)`:
/// DrawTextW with the optional font and `DT_WORDBREAK` for the
/// word-break flag (vertical alignment only applies to single-line
/// text — `DT_VCENTER` requires `DT_SINGLELINE`).
pub(crate) fn canvas_draw_text_styled(
    canvas: NativeId,
    rect: crate::geometry::Rectangle,
    text: &str,
    font: Option<&crate::Font>,
    color: Color,
    alignment: Alignment2D,
    word_break: bool,
) {
    unsafe {
        let hdc = HDC(canvas as *mut c_void);
        SetTextColor(hdc, colorref(color));
        SetBkMode(hdc, TRANSPARENT);
        let custom = font.map(|font| canvas_font(font, GetDpiForSystem()));
        let selected = match custom {
            Some(font) => HGDIOBJ(font.0),
            None => HGDIOBJ(default_font(GetDpiForSystem()).0),
        };
        let previous = SelectObject(hdc, selected);
        let horizontal = match alignment.h() {
            HAlign::Near => DT_LEFT,
            HAlign::Center => DT_CENTER,
            HAlign::Far => DT_RIGHT,
        };
        let vertical = match alignment.v() {
            VAlign::Near => DT_TOP,
            VAlign::Center => DT_VCENTER,
            VAlign::Far => DT_BOTTOM,
        };
        let flags = DT_NOPREFIX
            | horizontal
            | if word_break {
                DT_WORDBREAK | DT_TOP
            } else {
                DT_SINGLELINE | vertical
            };
        let mut update = RECT {
            left: rect.x,
            top: rect.y,
            right: rect.x + rect.width,
            bottom: rect.y + rect.height,
        };
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        let _ = DrawTextW(hdc, &mut utf16, &mut update, flags);
        let _ = SelectObject(hdc, previous);
        if let Some(font) = custom {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
    }
}

/// walk's `textEditLayoutItem.HeightForWidth`: the outer height
/// the text needs when wrapped at `width` pixels — the wrapped
/// text (measured with `DT_CALCRECT | DT_WORDBREAK` on the edit's
/// own font), plus the edit's chrome, floored at walk's non-compact
/// minimum.
pub(crate) fn height_for_width(id: NativeId, width: i32) -> i32 {
    unsafe {
        let hwnd = HWND(id as _);
        let mut outer = RECT::default();
        let _ = GetWindowRect(hwnd, &mut outer);
        let mut client = RECT::default();
        let _ = GetClientRect(hwnd, &mut client);
        let chrome = Size::new(
            (outer.right - outer.left) - (client.right - client.left),
            (outer.bottom - outer.top) - (client.bottom - client.top),
        );

        let hdc = GetDC(Some(hwnd));
        let old = SelectObject(hdc, control_font(hwnd));
        let text = get_text(id);
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: (width - chrome.width).max(1),
            bottom: 0,
        };
        let flags = DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX | DT_EDITCONTROL;
        DrawTextW(hdc, &mut utf16, &mut rect, flags);
        SelectObject(hdc, old);
        ReleaseDC(Some(hwnd), hdc);

        let text_height = rect.bottom - rect.top;
        (text_height + chrome.height).max(dialog_base_units_to_pixels(id, Size::new(20, 12)).height)
    }
}

thread_local! {
    /// Window id → its menu bar handle, so a rebuild can destroy
    /// the old bar first.
    static MENU_BARS: RefCell<HashMap<NativeId, HMENU>> = RefCell::new(HashMap::new());
}

/// Builds (or rebuilds) the window's native menu bar from the
/// portable description. Rebuilding is v1's update mechanism: an
/// action change re-enters here with fresh state (walk updates
/// items in place).
/// The parts, texts, tooltips and widths of a status bar — walk's
/// `StatusBar.updateParts` + `updateText` + `updateToolTipText`
/// through `SB_SETPARTS`/`SB_SETTEXT`/`SB_SETTIPTEXT`.
pub(crate) fn statusbar_set_items(
    id: NativeId,
    items: &[crate::sys::StatusItemSpec],
) -> Result<()> {
    if items.is_empty() {
        // The portable layer hides an empty bar instead.
        return Ok(());
    }
    unsafe {
        let hwnd = HWND(id as _);
        let dpi = dpi(id);
        // walk: cumulative right edges in DPI-scaled units; a
        // single part stretches over the whole bar (-1).
        let mut edges: Vec<usize> = Vec::with_capacity(items.len());
        let mut right = 0i32;
        for item in items {
            right += int_from_96dpi(item.width96, dpi);
            edges.push(right as usize);
        }
        if edges.len() == 1 {
            edges[0] = usize::MAX; // -1 as the message's pointer-width arg
        }
        let _ = SendMessageW(
            hwnd,
            SB_SETPARTS,
            Some(WPARAM(edges.len())),
            Some(LPARAM(edges.as_ptr() as isize)),
        );
        for (index, item) in items.iter().enumerate() {
            let style = match item.halign {
                crate::geometry::HAlign::Near => 0,
                crate::geometry::HAlign::Center => SBT_CENTER,
                crate::geometry::HAlign::Far => SBT_RIGHT,
            };
            let text: Vec<u16> = item.text.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = SendMessageW(
                hwnd,
                SB_SETTEXT,
                Some(WPARAM(style | index)),
                Some(LPARAM(text.as_ptr() as isize)),
            );
            let tip: Vec<u16> = item
                .tool_tip
                .encode_utf16()
                .chain(std::iter::once(0))
                .collect();
            let _ = SendMessageW(
                hwnd,
                SB_SETTIPTEXTW,
                Some(WPARAM(index)),
                Some(LPARAM(tip.as_ptr() as isize)),
            );
        }
        Ok(())
    }
}

pub(crate) fn set_menu(id: NativeId, nodes: &[MenuNode]) -> Result<()> {
    unsafe {
        let hwnd = HWND(id as _);
        if let Some(old) = MENU_BARS.with(|bars| bars.borrow().get(&id).copied()) {
            let _ = DestroyMenu(old);
        }
        let bar = CreateMenu().map_err(|e| Error::Platform(format!("CreateMenu: {e}")))?;
        build_menu(bar, nodes)?;
        SetMenu(hwnd, Some(bar)).map_err(|e| Error::Platform(format!("SetMenu: {e}")))?;
        let _ = DrawMenuBar(hwnd);
        MENU_BARS.with(|bars| bars.borrow_mut().insert(id, bar));
        Ok(())
    }
}

// Edition 2024 would want an unsafe block around every call in
// this leaf helper; the whole body is menu API calls.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn build_menu(menu: HMENU, nodes: &[MenuNode]) -> Result<()> {
    for node in nodes {
        match node {
            MenuNode::Item {
                id,
                text,
                enabled,
                checked,
                visible,
                ..
            } => {
                // Hidden items are simply not inserted; the rebuild
                // brings them back when they become visible.
                if !*visible {
                    continue;
                }
                let mut flags = MF_STRING;
                if !*enabled {
                    flags |= MF_GRAYED | MF_DISABLED;
                }
                if *checked {
                    flags |= MF_CHECKED;
                }
                let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
                AppendMenuW(menu, flags, *id as usize, PCWSTR(wide.as_ptr()))
                    .map_err(|e| Error::Platform(format!("AppendMenu: {e}")))?;
            }
            MenuNode::Submenu { title, children } => {
                let sub = CreatePopupMenu().map_err(|e| Error::Platform(format!("CreatePopupMenu: {e}")))?;
                build_menu(sub, children)?;
                let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
                AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(wide.as_ptr()))
                    .map_err(|e| Error::Platform(format!("AppendMenu: {e}")))?;
            }
            MenuNode::Separator => {
                AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null())
                    .map_err(|e| Error::Platform(format!("AppendMenu: {e}")))?;
            }
        }
    }
    Ok(())
}

/// Walk's `MsgBox`: a modal message box with its own message
/// loop; returns the pressed button's id.
/// The window's periodic UI timers (gh-6): `SetTimer` with no
/// callback proc — `WM_TIMER` carries the id back through the
/// existing dispatch. The generation travels with the id and is
/// validated portably in `timer::fire`.
pub(crate) fn start_timer(
    window: NativeId,
    _generation: u32,
    timer: crate::timer::TimerId,
    milliseconds: u32,
) -> Result<()> {
    let timer_id = usize::try_from(timer.raw()).map_err(|_| {
        Error::Platform(format!("timer id {} does not fit this platform", timer.raw()))
    })?;
    let created = unsafe { SetTimer(Some(HWND(window as _)), timer_id, milliseconds, None) };
    if created == 0 {
        return Err(Error::Platform(format!("SetTimer failed for timer {timer_id}")));
    }
    Ok(())
}

pub(crate) fn stop_timer(window: NativeId, timer: crate::timer::TimerId) {
    // An already-destroyed window or an already-killed timer
    // just fails; the registry removal is what stops user code.
    let Ok(timer_id) = usize::try_from(timer.raw()) else {
        return;
    };
    let _ = unsafe { KillTimer(Some(HWND(window as _)), timer_id) };
}

pub(crate) fn msg_box(
    owner: Option<NativeId>,
    title: &str,
    message: &str,
    style: u32,
) -> Result<i32> {
    unsafe {
        let text: Vec<u16> = message.encode_utf16().chain(std::iter::once(0)).collect();
        let caption: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
        let result = MessageBoxW(
            owner.map(|id| HWND(id as _)),
            PCWSTR(text.as_ptr()),
            PCWSTR(caption.as_ptr()),
            MESSAGEBOX_STYLE(style),
        );
        Ok(result.0)
    }
}

/// Walk's `FileDialog.show`: the common open/save dialogs (and the
/// folder picker), returning the chosen paths — empty when
/// cancelled.
pub(crate) fn show_file_dialog(
    owner: Option<NativeId>,
    kind: FileDialogKind,
    spec: &FileDialogSpec<'_>,
) -> Result<(Vec<PathBuf>, i32)> {
    match kind {
        FileDialogKind::BrowseFolder => browse_folder(owner, spec),
        _ => open_or_save(owner, spec, kind),
    }
}

fn open_or_save(
    owner: Option<NativeId>,
    spec: &FileDialogSpec<'_>,
    kind: FileDialogKind,
) -> Result<(Vec<PathBuf>, i32)> {
    unsafe {
        let multiple = kind == FileDialogKind::OpenMultiple;
        let mut buffer = vec![0u16; if multiple { 65536 } else { 1024 }];
        if !multiple && !spec.file_path.as_os_str().is_empty() {
            for (slot, unit) in buffer
                .iter_mut()
                .zip(spec.file_path.as_os_str().encode_wide())
            {
                *slot = unit;
            }
        }

        // walk replaces '|' with the NULs the filter expects.
        let filter: Vec<u16> = spec
            .filter
            .encode_utf16()
            .map(|unit| if unit == '|' as u16 { 0 } else { unit })
            .chain(std::iter::once(0))
            .collect();
        let title: Vec<u16> = spec.title.encode_utf16().chain(std::iter::once(0)).collect();
        let dir: Vec<u16> = spec
            .initial_dir_path
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect();

        // walk's DefaultExtension: the dialog appends it when
        // the typed name has none — without the leading dot,
        // for saves only, and null when unset (so an unset
        // extension behaves exactly as before).
        let default_extension_units: Vec<u16> = spec
            .default_extension
            .trim_start_matches('.')
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let default_extension = if spec.default_extension.is_empty()
            || kind != FileDialogKind::Save
        {
            PCWSTR::null()
        } else {
            PCWSTR(default_extension_units.as_ptr())
        };

        let mut flags = OFN_FILEMUSTEXIST | OFN_HIDEREADONLY | OFN_NOCHANGEDIR;
        if multiple {
            flags |= OFN_ALLOWMULTISELECT | OFN_EXPLORER;
        }
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            // walk passes the owner Form; the `_in` methods
            // supply it (None = the ownerless dialog before).
            hwndOwner: owner
                .map(|id| HWND(id as *mut _))
                .unwrap_or(HWND(std::ptr::null_mut())),
            lpstrFilter: PCWSTR(filter.as_ptr()),
            nFilterIndex: spec.filter_index as u32,
            lpstrFile: PWSTR(buffer.as_mut_ptr()),
            nMaxFile: buffer.len() as u32,
            lpstrInitialDir: if dir.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(dir.as_ptr())
            },
            lpstrDefExt: default_extension,
            lpstrTitle: if title.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(title.as_ptr())
            },
            Flags: flags,
            ..Default::default()
        };

        let accepted = if kind == FileDialogKind::Save {
            GetSaveFileNameW(&mut ofn)
        } else {
            GetOpenFileNameW(&mut ofn)
        }
        .as_bool();

        if !accepted {
            let error = CommDlgExtendedError();
            return if error.0 == 0 {
                // The user cancelled (no extended error).
                Ok((Vec::new(), spec.filter_index))
            } else {
                Err(Error::Platform(format!("file dialog failed ({})", error.0)))
            };
        }

        let filter_index = ofn.nFilterIndex as i32;
        let paths = if multiple {
            // Multiple selection: dir\0name\0name\0 — everything
            // after the first part is joined onto it (walk's parse).
            // OsString end to end: no lossy conversion, so
            // non-UTF-8 names survive.
            let parts: Vec<OsString> = buffer
                .split(|&unit| unit == 0)
                .take_while(|part| !part.is_empty())
                .map(OsString::from_wide)
                .collect();
            if parts.len() <= 1 {
                parts.into_iter().map(PathBuf::from).collect()
            } else {
                let dir = std::path::Path::new(&parts[0]);
                parts[1..].iter().map(|name| dir.join(name)).collect()
            }
        } else {
            let len = buffer
                .iter()
                .position(|&unit| unit == 0)
                .unwrap_or(buffer.len());
            if len == 0 {
                Vec::new()
            } else {
                vec![PathBuf::from(OsString::from_wide(&buffer[..len]))]
            }
        };
        Ok((paths, filter_index))
    }
}

/// walk's `TaskDialogIndirectAvailable`: whether the export
/// exists — the dialog itself also needs common controls v6,
/// which the program's manifest asks for.
pub(crate) fn task_dialog_available() -> bool {
    unsafe {
        let Ok(module) = GetModuleHandleW(w!("comctl32.dll")) else {
            return false;
        };
        GetProcAddress(module, windows::core::PCSTR(c"TaskDialogIndirect".as_ptr().cast())).is_some()
    }
}

thread_local! {
    /// The dialogs with a hyperlink callback, keyed by the
    /// `lpCallbackData` the callback receives — walk's
    /// `taskDialogs` map. The raw pointer is the `&TaskDialog`
    /// of the show that registered it: `TaskDialogIndirect` is
    /// synchronous, so it outlives every callback.
    static HYPERLINKS: RefCell<HashMap<isize, *const crate::taskdialog::TaskDialog>> =
        RefCell::new(HashMap::new());
    static NEXT_HYPERLINK_ID: Cell<isize> = const { Cell::new(0) };
}

unsafe extern "system" fn task_dialog_callback(
    _hwnd: HWND,
    msg: u32,
    _wparam: WPARAM,
    lparam: LPARAM,
    ref_data: isize,
) -> HRESULT {
    if msg == TDN_HYPERLINK_CLICKED.0 as u32 {
        let target = HYPERLINKS.with(|links| links.borrow().get(&ref_data).copied());
        if let Some(dialog) = target {
            // Safety: the pointer names the TaskDialog of the
            // still-running TaskDialogIndirect call (above).
            let dialog = unsafe { &*dialog };
            if let Some(on_clicked) = &dialog.on_hyperlink_clicked {
                let href = PCWSTR(lparam.0 as *const u16);
                // Safety: the callback runs on the UI thread
                // during TaskDialogIndirect, which owns the
                // string lparam points at.
                let text = unsafe {
                    if href.is_null() {
                        String::new()
                    } else {
                        let mut len = 0;
                        while *href.0.add(len) != 0 {
                            len += 1;
                        }
                        String::from_utf16_lossy(std::slice::from_raw_parts(href.0, len))
                    }
                };
                on_clicked(text);
            }
        }
    }
    HRESULT(0)
}

/// The `utf16Ptr` of walk's taskdialog.go: empty means null,
/// and a NUL in the text becomes the ␀ symbol (as MsgBox
/// shows it).
fn task_dialog_units(text: &str) -> Vec<u16> {
    if text.is_empty() {
        return Vec::new();
    }
    text.replace('\0', "\u{2420}")
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect()
}

fn task_dialog_str(units: &[u16]) -> PCWSTR {
    if units.is_empty() {
        PCWSTR::null()
    } else {
        PCWSTR(units.as_ptr())
    }
}

pub(crate) fn task_dialog(
    owner: Option<NativeId>,
    dialog: &crate::taskdialog::TaskDialog,
) -> Result<crate::taskdialog::TaskDialogResult> {
    use crate::taskdialog::{TaskDialogIcon, TaskDialogResult};
    use windows::Win32::UI::Controls::{
        TASKDIALOGCONFIG, TASKDIALOGCONFIG_0, TASKDIALOG_BUTTON,
        TASKDIALOG_COMMON_BUTTON_FLAGS, TASKDIALOG_FLAGS, TD_ERROR_ICON, TD_INFORMATION_ICON,
        TD_SHIELD_ICON, TD_WARNING_ICON, TDF_ALLOW_DIALOG_CANCELLATION, TDF_ENABLE_HYPERLINKS,
        TDF_EXPANDED_BY_DEFAULT, TDF_NO_DEFAULT_RADIO_BUTTON, TDF_POSITION_RELATIVE_TO_WINDOW,
        TDF_USE_COMMAND_LINKS, TDF_VERIFICATION_FLAG_CHECKED, TaskDialogIndirect,
    };

    // Every string's units live until TaskDialogIndirect
    // returns; the config points into them.
    let title = task_dialog_units(&dialog.title);
    let instruction = task_dialog_units(&dialog.main_instruction);
    let content = task_dialog_units(&dialog.content);
    let footer = task_dialog_units(&dialog.footer);
    let verification = task_dialog_units(&dialog.verification_text);
    let expanded = task_dialog_units(&dialog.expanded_information);
    let expanded_control = task_dialog_units(&dialog.expanded_control_text);
    let collapsed_control = task_dialog_units(&dialog.collapsed_control_text);
    let button_units: Vec<Vec<u16>> = dialog.buttons.iter().map(|b| task_dialog_units(&b.text)).collect();
    let buttons: Vec<TASKDIALOG_BUTTON> = dialog
        .buttons
        .iter()
        .zip(&button_units)
        .map(|(button, units)| TASKDIALOG_BUTTON {
            nButtonID: button.id,
            pszButtonText: task_dialog_str(units),
        })
        .collect();
    let radio_units: Vec<Vec<u16>> = dialog
        .radio_buttons
        .iter()
        .map(|button| task_dialog_units(&button.text))
        .collect();
    let radio_buttons: Vec<TASKDIALOG_BUTTON> = dialog
        .radio_buttons
        .iter()
        .zip(&radio_units)
        .map(|(button, units)| TASKDIALOG_BUTTON {
            nButtonID: button.id,
            pszButtonText: task_dialog_str(units),
        })
        .collect();

    // TASKDIALOG_FLAGS is i32 in windows-rs.
    let mut flags = 0i32;
    if dialog.command_links {
        flags |= TDF_USE_COMMAND_LINKS.0;
    }
    if dialog.no_default_radio_button {
        flags |= TDF_NO_DEFAULT_RADIO_BUTTON.0;
    }
    if dialog.verification_checked {
        flags |= TDF_VERIFICATION_FLAG_CHECKED.0;
    }
    if dialog.expanded_by_default {
        flags |= TDF_EXPANDED_BY_DEFAULT.0;
    }
    if dialog.allow_cancel {
        flags |= TDF_ALLOW_DIALOG_CANCELLATION.0;
    }
    if owner.is_some() {
        flags |= TDF_POSITION_RELATIVE_TO_WINDOW.0;
    }
    let mut hyperlink_id = 0isize;
    if dialog.on_hyperlink_clicked.is_some() {
        flags |= TDF_ENABLE_HYPERLINKS.0;
        hyperlink_id = NEXT_HYPERLINK_ID.with(|next| {
            let id = next.get() + 1;
            next.set(id);
            id
        });
        HYPERLINKS.with(|links| links.borrow_mut().insert(hyperlink_id, dialog));
    }

    let main_icon = match dialog.icon {
        TaskDialogIcon::NoIcon => windows::core::PCWSTR::null(),
        TaskDialogIcon::Information => TD_INFORMATION_ICON,
        TaskDialogIcon::Warning => TD_WARNING_ICON,
        TaskDialogIcon::Error => TD_ERROR_ICON,
        TaskDialogIcon::Shield => TD_SHIELD_ICON,
    };

    let mut config: TASKDIALOGCONFIG = unsafe { std::mem::zeroed() };
    config.cbSize = std::mem::size_of::<TASKDIALOGCONFIG>() as u32;
    config.hwndParent = owner
        .map(|id| HWND(id as *mut _))
        .unwrap_or(HWND(std::ptr::null_mut()));
    config.dwFlags = TASKDIALOG_FLAGS(flags);
    config.dwCommonButtons = TASKDIALOG_COMMON_BUTTON_FLAGS(
        dialog.common_buttons.0 as i32,
    );
    config.pszWindowTitle = task_dialog_str(&title);
    config.Anonymous1 = TASKDIALOGCONFIG_0 {
        pszMainIcon: main_icon,
    };
    config.pszMainInstruction = task_dialog_str(&instruction);
    config.pszContent = task_dialog_str(&content);
    config.cButtons = buttons.len() as u32;
    config.pButtons = if buttons.is_empty() {
        std::ptr::null()
    } else {
        buttons.as_ptr()
    };
    config.nDefaultButton = dialog.default_button;
    config.cRadioButtons = radio_buttons.len() as u32;
    config.pRadioButtons = if radio_buttons.is_empty() {
        std::ptr::null()
    } else {
        radio_buttons.as_ptr()
    };
    config.nDefaultRadioButton = dialog.default_radio_button;
    config.pszVerificationText = task_dialog_str(&verification);
    config.pszExpandedInformation = task_dialog_str(&expanded);
    config.pszExpandedControlText = task_dialog_str(&expanded_control);
    config.pszCollapsedControlText = task_dialog_str(&collapsed_control);
    config.pszFooter = task_dialog_str(&footer);
    if dialog.on_hyperlink_clicked.is_some() {
        config.pfCallback = Some(task_dialog_callback);
        config.lpCallbackData = hyperlink_id;
    }

    let mut button = 0i32;
    let mut radio = 0i32;
    let mut verification_checked = BOOL(0);
    let result = unsafe {
        TaskDialogIndirect(
            &config,
            Some(std::ptr::from_mut(&mut button)),
            Some(std::ptr::from_mut(&mut radio)),
            Some(std::ptr::from_mut(&mut verification_checked)),
        )
    };
    if dialog.on_hyperlink_clicked.is_some() {
        HYPERLINKS.with(|links| links.borrow_mut().remove(&hyperlink_id));
    }
    result.map_err(|error| Error::Platform(format!("TaskDialogIndirect: {error}")))?;
    Ok(TaskDialogResult {
        button,
        radio_button: radio,
        verification_checked: verification_checked.as_bool(),
    })
}

pub(crate) fn register_hotkey(
    window: NativeId,
    id: u32,
    modifiers: u8,
    key: u16,
    repeat: bool,
) -> Result<()> {
    unsafe {
        // walk: registration must happen on the owner window's
        // thread — Windows posts WM_HOTKEY to the thread that
        // registered the hotkey.
        let owner_thread = GetWindowThreadProcessId(HWND(window as *mut _), None);
        if owner_thread != GetCurrentThreadId() {
            return Err(Error::Invalid(
                "GlobalHotkey must be registered on the owner window's thread".into(),
            ));
        }
        let mut flags = 0u32;
        if modifiers & Modifiers::ALT.0 != 0 {
            flags |= MOD_ALT.0;
        }
        if modifiers & Modifiers::CONTROL.0 != 0 {
            flags |= MOD_CONTROL.0;
        }
        if modifiers & Modifiers::SHIFT.0 != 0 {
            flags |= MOD_SHIFT.0;
        }
        if modifiers & Modifiers::WIN.0 != 0 {
            flags |= MOD_WIN.0;
        }
        if !repeat {
            flags |= MOD_NOREPEAT.0;
        }
        RegisterHotKey(
            Some(HWND(window as *mut _)),
            id as i32,
            HOT_KEY_MODIFIERS(flags),
            key as u32,
        )
        .map_err(|error| {
            // HRESULT_FROM_WIN32(ERROR_HOTKEY_ALREADY_REGISTERED).
            if error.code() == HRESULT(0x8007_0581u32 as i32) {
                Error::Platform(
                    "the key combination is already registered, by this or another program"
                        .into(),
                )
            } else {
                Error::Platform(format!("RegisterHotKey: {error}"))
            }
        })?;
    }
    Ok(())
}

pub(crate) fn unregister_hotkey(window: NativeId, id: u32) {
    unsafe {
        let _ = UnregisterHotKey(Some(HWND(window as *mut _)), id as i32);
    }
}

pub(crate) fn set_owner(id: NativeId, owner: Option<NativeId>) -> Result<()> {
    unsafe {
        // walk's FormBase::SetOwner: GWL_HWNDPARENT is the
        // owner link of an owned top-level window; None clears
        // it (walk passes a null HWND).
        let _ = SetWindowLongPtrW(
            HWND(id as *mut _),
            GWL_HWNDPARENT,
            owner.unwrap_or(0),
        );
    }
    Ok(())
}

pub(crate) fn shell_open(owner: Option<NativeId>, target: &std::ffi::OsStr) -> Result<()> {
    let units: Vec<u16> = target.encode_wide().chain(std::iter::once(0)).collect();
    unsafe {
        // walk wraps the call in withCOM.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<SHELLEXECUTEINFOW>() as u32;
        // SEE_MASK_NOASYNC: finish before returning — the
        // thread may not outlive the call (walk's note).
        // SEE_MASK_FLAG_NO_UI: errors come back to the caller
        // instead of a message box (walk's note).
        info.fMask = SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
        info.hwnd = owner
            .map(|id| HWND(id as *mut _))
            .unwrap_or(HWND(std::ptr::null_mut()));
        info.lpFile = PCWSTR(units.as_ptr());
        info.nShow = SW_SHOWNORMAL.0;
        ShellExecuteExW(&mut info)
            .map_err(|e| Error::Platform(format!("ShellExecuteEx({target:?}): {e}")))?;
    }
    Ok(())
}

pub(crate) fn move_to_recycle_bin(
    owner: Option<NativeId>,
    paths: &[std::path::PathBuf],
) -> Result<()> {
    if paths.is_empty() {
        return Ok(());
    }
    unsafe {
        // walk wraps the call in withCOM.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let operation: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| Error::Platform(format!("CoCreateInstance(FileOperation): {e}")))?;
        // walk's flags: recycle with no confirmation, progress
        // or error UI — only the nuke warning for items that
        // cannot be recycled stays.
        operation
            .SetOperationFlags(FILEOPERATION_FLAGS(
                FOF_ALLOWUNDO.0
                    | FOFX_RECYCLEONDELETE.0
                    | FOF_NOCONFIRMATION.0
                    | FOF_WANTNUKEWARNING.0
                    | FOF_NOERRORUI.0
                    | FOF_SILENT.0,
            ))
            .map_err(|e| Error::Platform(format!("IFileOperation::SetOperationFlags: {e}")))?;
        if let Some(id) = owner {
            operation
                .SetOwnerWindow(HWND(id as *mut _))
                .map_err(|e| Error::Platform(format!("IFileOperation::SetOwnerWindow: {e}")))?;
        }
        for path in paths {
            let units: Vec<u16> = path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let item: IShellItem = SHCreateItemFromParsingName(PCWSTR(units.as_ptr()), None)
                .map_err(|e| {
                    Error::Platform(format!("SHCreateItemFromParsingName({path:?}): {e}"))
                })?;
            operation
                .DeleteItem(&item, None::<&IFileOperationProgressSink>)
                .map_err(|e| Error::Platform(format!("IFileOperation::DeleteItem: {e}")))?;
        }
        operation
            .PerformOperations()
            .map_err(|e| Error::Platform(format!("IFileOperation::PerformOperations: {e}")))?;
        let aborted = operation.GetAnyOperationsAborted().map_err(|e| {
            Error::Platform(format!("IFileOperation::GetAnyOperationsAborted: {e}"))
        })?;
        if aborted.as_bool() {
            return Err(Error::Platform("moving to the Recycle Bin was aborted".into()));
        }
    }
    Ok(())
}

fn browse_folder(owner: Option<NativeId>, spec: &FileDialogSpec<'_>) -> Result<(Vec<PathBuf>, i32)> {
    unsafe {
        // walk's ShowBrowseFolder: the modern IFileDialog with
        // FOS_PICKFOLDERS — the file-open dialog with a "Select
        // Folder" button — not the classic SHBrowseForFolder
        // tree picker (which xui used early on and which shows
        // the title only as instruction text, with no owner and
        // no initial directory).
        //
        // COM must be initialized on this thread (walk calls
        // OleInitialize at startup); an existing apartment —
        // S_FALSE or another mode — is fine for this in-process
        // server, so the result is ignored, as in
        // `acc_prop_services`.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| Error::Platform(format!("CoCreateInstance(FileOpenDialog): {e}")))?;

        let options = dialog
            .GetOptions()
            .map_err(|e| Error::Platform(format!("IFileDialog::GetOptions: {e}")))?;
        let options = FILEOPENDIALOGOPTIONS(
            options.0
                | FOS_PICKFOLDERS.0
                | FOS_FORCEFILESYSTEM.0
                | FOS_PATHMUSTEXIST.0
                | FOS_NOCHANGEDIR.0,
        );
        dialog
            .SetOptions(options)
            .map_err(|e| Error::Platform(format!("IFileDialog::SetOptions: {e}")))?;

        if !spec.title.is_empty() {
            let title: Vec<u16> = spec.title.encode_utf16().chain(std::iter::once(0)).collect();
            dialog
                .SetTitle(PCWSTR(title.as_ptr()))
                .map_err(|e| Error::Platform(format!("IFileDialog::SetTitle: {e}")))?;
        }

        if !spec.initial_dir_path.as_os_str().is_empty() {
            // A folder that does not exist is ignored; the
            // dialog then starts in its default folder (walk's
            // note on InitialDirPath).
            let dir: Vec<u16> = spec
                .initial_dir_path
                .as_os_str()
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            if let Ok(item) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(dir.as_ptr()), None)
            {
                let _ = dialog.SetFolder(&item);
            }
        }

        let owner_hwnd = owner.map(|id| HWND(id as *mut _));
        match dialog.Show(owner_hwnd) {
            Ok(()) => {}
            // The user cancelled: not an error — walk returns
            // accepted=false and no path.
            Err(error) if error.code() == HRESULT(0x8007_04C7u32 as i32) => {
                return Ok((Vec::new(), spec.filter_index));
            }
            Err(error) => return Err(Error::Platform(format!("IFileDialog::Show: {error}"))),
        }

        let item: IShellItem = dialog
            .GetResult()
            .map_err(|e| Error::Platform(format!("IFileDialog::GetResult: {e}")))?;
        let path = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|e| Error::Platform(format!("IShellItem::GetDisplayName: {e}")))?;
        let paths = if path.0.is_null() {
            Vec::new()
        } else {
            let mut len = 0;
            while *path.0.add(len) != 0 {
                len += 1;
            }
            if len == 0 {
                Vec::new()
            } else {
                let units = std::slice::from_raw_parts(path.0, len);
                vec![PathBuf::from(OsString::from_wide(units))]
            }
        };
        CoTaskMemFree(Some(path.0 as *const _));
        Ok((paths, spec.filter_index))
    }
}

thread_local! {
    /// The cached MSAA Dynamic Annotation services object; walk
    /// keeps one per group for the same reason (a COM object per
    /// process would do, but this keeps creation fallible and
    /// local).
    static ACC_PROP: RefCell<Option<IAccPropServices>> = const { RefCell::new(None) };
}

fn acc_prop_services() -> Result<IAccPropServices> {
    ACC_PROP.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(services) = slot.as_ref() {
            return Ok(services.clone());
        }
        let services: IAccPropServices = unsafe {
            // COM must be initialized on this thread; walk relies on
            // OleInitialize at startup. An already-initialized
            // apartment (S_FALSE) or a different mode is fine for
            // this in-process server, so the result is ignored —
            // one init lives until the thread ends, which is the
            // process anyway.
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            CoCreateInstance(&CLSID_AccPropServices, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| Error::Platform(format!("CoCreateInstance(AccPropServices): {e}")))?
        };
        *slot = Some(services.clone());
        Ok(services)
    })
}

fn variant_i32(value: i32) -> VARIANT {
    // Built from the inner structs by value: assigning through the
    // ManuallyDrop union fields trips rustc's DerefMut-on-union
    // lint, and only `vt` + `lVal` are meaningful to the receiver
    // anyway (the rest of the union stays as VARIANT::default
    // would leave it — never read for VT_I4).
    VARIANT {
        Anonymous: VARIANT_0 {
            Anonymous: core::mem::ManuallyDrop::new(VARIANT_0_0 {
                vt: VT_I4,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: VARIANT_0_0_0 { lVal: value },
            }),
        },
    }
}

/// walk's `Accessibility.SetName`: Dynamic Annotation of the
/// accessible name, plus the name-change event.
pub(crate) fn set_accessible_name(id: NativeId, name: &str) -> Result<()> {
    let services = acc_prop_services()?;
    let hwnd = HWND(id as _);
    let wide: Vec<u16> = name.encode_utf16().chain(iter::once(0)).collect();
    unsafe {
        services
            .SetHwndPropStr(
                hwnd,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_NAME,
                PCWSTR(wide.as_ptr()),
            )
            .map_err(|e| Error::Platform(format!("SetHwndPropStr(name): {e}")))?;
        NotifyWinEvent(EVENT_OBJECT_NAMECHANGE, hwnd, OBJID_CLIENT.0, CHILDID_SELF as i32);
    }
    Ok(())
}

/// walk's `Accessibility.SetRole`: Dynamic Annotation of the
/// role — no notification event, the role belongs to creation.
pub(crate) fn set_accessible_role(id: NativeId, role: AccRole) -> Result<()> {
    let services = acc_prop_services()?;
    let hwnd = HWND(id as _);
    let variant = variant_i32(role.0);
    unsafe {
        services
            .SetHwndProp(
                hwnd,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_ROLE,
                &variant,
            )
            .map_err(|e| Error::Platform(format!("SetHwndProp(role): {e}")))?;
    }
    Ok(())
}

/// walk's `Accessibility.SetState`: Dynamic Annotation of the
/// state, plus the state-change event.
pub(crate) fn set_accessible_state(id: NativeId, state: AccState) -> Result<()> {
    let services = acc_prop_services()?;
    let hwnd = HWND(id as _);
    let variant = variant_i32(state.0);
    unsafe {
        services
            .SetHwndProp(
                hwnd,
                OBJID_CLIENT.0 as u32,
                CHILDID_SELF,
                PROPID_ACC_STATE,
                &variant,
            )
            .map_err(|e| Error::Platform(format!("SetHwndProp(state): {e}")))?;
        NotifyWinEvent(EVENT_OBJECT_STATECHANGE, hwnd, OBJID_CLIENT.0, CHILDID_SELF as i32);
    }
    Ok(())
}

/// walk's ListBox model operations: the items live in the native
/// control; rebuilding resets the selection (walk does the same
/// through its model notifications).
pub(crate) fn list_set_items(id: NativeId, items: &[String]) {
    let _ = send_msg(id, LB_RESETCONTENT, 0, 0);
    for item in items {
        let wide: Vec<u16> = item.encode_utf16().chain(iter::once(0)).collect();
        let _ = send_msg(id, LB_ADDSTRING, 0, wide.as_ptr() as isize);
    }
}

pub(crate) fn list_items(id: NativeId) -> Vec<String> {
    let count = send_msg(id, LB_GETCOUNT, 0, 0);
    if count < 0 {
        return Vec::new();
    }
    (0..count as usize)
        .map(|index| {
            let len = send_msg(id, LB_GETTEXTLEN, index, 0);
            let mut buffer = vec![0u16; len.max(0) as usize + 1];
            let copied = send_msg(id, LB_GETTEXT, index, buffer.as_mut_ptr() as isize);
            String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
        })
        .collect()
}

pub(crate) fn list_current_index(id: NativeId) -> i32 {
    send_msg(id, LB_GETCURSEL, 0, 0) as i32
}

pub(crate) fn list_set_current_index(id: NativeId, index: i32) {
    // walk's SetCurrentIndex: LB_SETCURSEL does not notify, so the
    // portable side publishes the change itself.
    let _ = send_msg(id, LB_SETCURSEL, index as usize, 0);
}

/// The combo's items and selection — walk's `NewDropDownBox`
/// through the CB_* messages (the same shape as the list box's
/// LB_* seams).
pub(crate) fn combo_set_items(id: NativeId, items: &[String]) {
    let _ = send_msg(id, CB_RESETCONTENT, 0, 0);
    for item in items {
        let wide: Vec<u16> = item.encode_utf16().chain(iter::once(0)).collect();
        let _ = send_msg(id, CB_ADDSTRING, 0, wide.as_ptr() as isize);
    }
}

pub(crate) fn combo_items(id: NativeId) -> Vec<String> {
    (0..combo_item_count(id))
        .map(|index| combo_item_text(id, index))
        .collect()
}

pub(crate) fn combo_item_count(id: NativeId) -> usize {
    send_msg(id, CB_GETCOUNT, 0, 0).max(0) as usize
}

pub(crate) fn combo_item_text(id: NativeId, index: usize) -> String {
    let len = send_msg(id, CB_GETLBTEXTLEN, index, 0);
    let mut buffer = vec![0u16; len.max(0) as usize + 1];
    let copied = send_msg(id, CB_GETLBTEXT, index, buffer.as_mut_ptr() as isize);
    String::from_utf16_lossy(&buffer[..copied.max(0) as usize])
}

pub(crate) fn combo_current_index(id: NativeId) -> i32 {
    send_msg(id, CB_GETCURSEL, 0, 0) as i32
}

pub(crate) fn combo_set_current_index(id: NativeId, index: i32) {
    // walk's SetCurrentIndex: CB_SETCURSEL does not notify, so
    // the portable side publishes the change itself.
    let _ = send_msg(id, CB_SETCURSEL, index as usize, 0);
}

pub(crate) fn radio_group(id: NativeId, previous: Option<NativeId>) {
    // The first button of a group carries WS_GROUP, which delimits
    // the group range for the BUTTON control (walk's
    // NewRadioButton).
    if previous.is_none() {
        unsafe {
            let hwnd = HWND(id as _);
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            let _ = SetWindowLongW(hwnd, GWL_STYLE, style | WS_GROUP.0 as i32);
        }
    }
}

pub(crate) fn set_tab_stop(id: NativeId, enabled: bool) {
    // walk's RadioButtonGroup.updateTabStops: one tab stop per
    // group, on the checked button (or the first one).
    unsafe {
        let hwnd = HWND(id as _);
        let style = GetWindowLongW(hwnd, GWL_STYLE);
        let new_style = if enabled {
            style | WS_TABSTOP.0 as i32
        } else {
            style & !WS_TABSTOP.0 as i32
        };
        if new_style != style {
            let _ = SetWindowLongW(hwnd, GWL_STYLE, new_style);
        }
    }
}

fn send_msg(id: NativeId, msg: u32, wp: usize, lp: isize) -> isize {
    unsafe { SendMessageW(HWND(id as _), msg, Some(WPARAM(wp)), Some(LPARAM(lp))).0 }
}

/// The kind of a range widget, from the registry.
fn kind_of(id: NativeId) -> Option<Kind> {
    lookup(id).map(|core| core.kind)
}

/// Walk's indeterminate mode: `PBS_MARQUEE` turns the control
/// into a self-animating marquee (`PBM_SETMARQUEE` starts and
/// stops the animation). The style bit is the state, so
/// `indeterminate` reads the control back — no stored flag.
pub(crate) fn set_indeterminate(id: NativeId, indeterminate: bool) -> Result<()> {
    unsafe {
        let hwnd = HWND(id as _);
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let style = if indeterminate {
            style | PBS_MARQUEE
        } else {
            style & !PBS_MARQUEE
        };
        let _ = SetWindowLongW(hwnd, GWL_STYLE, style as i32);
        let _ = SendMessageW(
            hwnd,
            PBM_SETMARQUEE,
            Some(WPARAM(indeterminate as usize)),
            None,
        );
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
    Ok(())
}

pub(crate) fn indeterminate(id: NativeId) -> bool {
    unsafe { GetWindowLongW(HWND(id as _), GWL_STYLE) as u32 & PBS_MARQUEE != 0 }
}

pub(crate) fn set_range(id: NativeId, min: i32, max: i32) {
    match kind_of(id) {
        Some(Kind::ProgressBar) => {
            send_msg(id, PBM_SETRANGE32, min as usize, max as isize);
        }
        Some(Kind::Slider) => {
            // As walk: no redraw for the minimum, redraw for the
            // maximum.
            send_msg(id, TBM_SETRANGEMIN, 0, min as isize);
            send_msg(id, TBM_SETRANGEMAX, 1, max as isize);
        }
        _ => {}
    }
}

pub(crate) fn range(id: NativeId) -> (i32, i32) {
    match kind_of(id) {
        Some(Kind::ProgressBar) => (
            send_msg(id, PBM_GETRANGE, 1, 0) as i32,
            send_msg(id, PBM_GETRANGE, 0, 0) as i32,
        ),
        Some(Kind::Slider) => (
            send_msg(id, TBM_GETRANGEMIN, 0, 0) as i32,
            send_msg(id, TBM_GETRANGEMAX, 0, 0) as i32,
        ),
        _ => (0, 0),
    }
}

pub(crate) fn set_value(id: NativeId, value: i32) {
    match kind_of(id) {
        Some(Kind::ProgressBar) => {
            send_msg(id, PBM_SETPOS, value as usize, 0);
        }
        Some(Kind::Slider) => {
            send_msg(id, TBM_SETPOS, 1, value as isize);
        }
        _ => {}
    }
}

pub(crate) fn value(id: NativeId) -> i32 {
    match kind_of(id) {
        Some(Kind::ProgressBar) => send_msg(id, PBM_GETPOS, 0, 0) as i32,
        Some(Kind::Slider) => send_msg(id, TBM_GETPOS, 0, 0) as i32,
        _ => 0,
    }
}

pub(crate) fn set_text(id: NativeId, text: &str) -> Result<()> {
    set_window_text(id, text)
}

pub(crate) fn set_title(id: NativeId, title: &str) -> Result<()> {
    // A group box's title lives on its frame.
    if lookup(id).is_some_and(|core| core.kind == Kind::GroupBox)
        && let Some(frame) = FRAMES.with(|frames| frames.borrow().get(&id).copied())
    {
        return set_window_text(frame, title);
    }
    set_window_text(id, title)
}

fn set_window_text(id: NativeId, text: &str) -> Result<()> {
    let hwnd = HWND(id as _);
    let text: Vec<u16> = text.encode_utf16().chain(iter::once(0)).collect();
    unsafe { SetWindowTextW(hwnd, PCWSTR(text.as_ptr())) }
        .map_err(|e| Error::Platform(format!("SetWindowTextW: {e}")))
}

pub(crate) fn get_text(id: NativeId) -> String {
    // A group box's title lives on its frame.
    if lookup(id).is_some_and(|core| core.kind == Kind::GroupBox)
        && let Some(frame) = FRAMES.with(|frames| frames.borrow().get(&id).copied())
    {
        return get_text(frame);
    }
    let hwnd = HWND(id as _);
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

pub(crate) fn set_bounds(id: NativeId, bounds: Rectangle) {
    let hwnd = HWND(id as _);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            bounds.x,
            bounds.y,
            bounds.width,
            bounds.height,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        );
    }
    // The controller follows the host's client area (REVIEW:
    // controller bounds, not merely the host HWND).
    #[cfg(feature = "webview")]
    super::webview_windows::sync_bounds(id);
    // A group box's frame is chrome: it always covers the widget.
    if let Some(frame) = FRAMES.with(|frames| frames.borrow().get(&id).copied()) {
        unsafe {
            let _ = SetWindowPos(
                HWND(frame as _),
                None,
                0,
                0,
                bounds.width,
                bounds.height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
        }
    }

    // A number edit: the edit fills the client minus the
    // up-down's width, the buddy sits at the right — walk's
    // WM_WINDOWPOSCHANGED (including the re-bind).
    if let Some((edit, updown)) = NUMBERS.with(|numbers| numbers.borrow().get(&id).copied()) {
        unsafe {
            let mut updown_rect = RECT::default();
            let _ = GetWindowRect(HWND(updown as _), &mut updown_rect);
            let updown_width = (updown_rect.right - updown_rect.left).max(0);
            let edit_width = (bounds.width - updown_width).max(0);
            let _ = MoveWindow(HWND(edit as _), 0, 0, edit_width, bounds.height, true);
            let _ = MoveWindow(
                HWND(updown as _),
                edit_width,
                0,
                updown_width,
                bounds.height,
                true,
            );
            let _ = SendMessageW(
                HWND(updown as _),
                UDM_SETBUDDY,
                Some(WPARAM(edit as usize)),
                None,
            );
        }
    }

    // A tab widget: the inner strip fills the wrapper, and every
    // page is positioned at the strip's display area — walk's
    // onResize/resizePages/pageBounds (GetWindowRect of the strip,
    // ScreenToClient, TCM_ADJUSTRECT, plus walk's 2px horizontal
    // adjustment).
    if let Some(tab) = TABS.with(|tabs| tabs.borrow().get(&id).copied()) {
        unsafe {
            let tab_hwnd = HWND(tab as _);
            let _ = MoveWindow(tab_hwnd, 0, 0, bounds.width, bounds.height, true);

            let mut rect = RECT::default();
            if GetWindowRect(tab_hwnd, &mut rect).is_ok() {
                let mut origin = POINT {
                    x: rect.left,
                    y: rect.top,
                };
                if ScreenToClient(HWND(id as _), &mut origin).as_bool() {
                    let mut page = RECT {
                        left: origin.x,
                        top: origin.y,
                        right: rect.right - rect.left + origin.x,
                        bottom: rect.bottom - rect.top + origin.y,
                    };
                    let _ = SendMessageW(
                        tab_hwnd,
                        TCM_ADJUSTRECT,
                        None,
                        Some(LPARAM(&mut page as *mut RECT as isize)),
                    );
                    let adjustment = 2;
                    let page_bounds = Rectangle::new(
                        page.left - adjustment,
                        page.top,
                        page.right - page.left + adjustment,
                        page.bottom - page.top,
                    );
                    if let Some(core) = lookup(id) {
                        for child in core.children.borrow().iter() {
                            let _ = MoveWindow(
                                HWND(child.id as _),
                                page_bounds.x,
                                page_bounds.y,
                                page_bounds.width,
                                page_bounds.height,
                                true,
                            );
                        }
                    }
                }
            }
        }
    }
}

/// The layout inset of a group box (walk's `compositePos`): the
/// area below the title that children are laid out in. Zero for
/// every other widget.
pub(crate) fn layout_inset(id: NativeId) -> Margins {
    INSETS.with(|insets| insets.borrow().get(&id).copied())
        .unwrap_or_default()
}

pub(crate) fn set_size_pixels(id: NativeId, size: Size) {
    let hwnd = HWND(id as _);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            size.width,
            size.height,
            SWP_NOMOVE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_NOZORDER,
        );
    }
    #[cfg(feature = "webview")]
    super::webview_windows::sync_bounds(id);
}

pub(crate) fn client_size(id: NativeId) -> Size {
    let hwnd = HWND(id as _);
    unsafe {
        let mut rect = RECT::default();
        if GetClientRect(hwnd, &mut rect).is_err() {
            return Size::default();
        }
        Size::new(rect.right - rect.left, rect.bottom - rect.top)
    }
}

pub(crate) fn dpi(id: NativeId) -> u32 {
    let dpi = unsafe { GetDpiForWindow(HWND(id as _)) };
    if dpi == 0 {
        96
    } else {
        dpi
    }
}

/// The outer size that gives the widget the requested client size.
pub(crate) fn outer_size_from_client(id: NativeId, client: Size) -> Size {
    let hwnd = HWND(id as _);
    unsafe {
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let exstyle = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: client.width,
            bottom: client.height,
        };
        let dpi = GetDpiForWindow(hwnd);
        let dpi = if dpi == 0 { 96 } else { dpi };
        if AdjustWindowRectExForDpi(&mut rect, style, false, exstyle, dpi).is_err() {
            return client;
        }
        Size::new(rect.right - rect.left, rect.bottom - rect.top)
    }
}

/// Size hints of a leaf widget, in native pixels. Walk computes these
/// in each widget's `CreateLayoutItem`; here they are computed on
/// demand from the native control.
pub(crate) fn measure(core: &Core) -> Measure {
    match core.kind {
        // walk's numberEditLayoutItem: dialog-unit sizes, flags
        // zero (in layout.rs).
        Kind::NumberEdit => Measure {
            min: unsafe { dialog_base_units_to_pixels(core.id, Size::new(20, 12)) },
            ideal: unsafe { dialog_base_units_to_pixels(core.id, Size::new(50, 12)) },
        },
        // walk's dateEditLayoutItem: the dialog-unit size 80x12
        // with min = ideal (the GrowableHorz comes from
        // layout.rs).
        Kind::DateEdit | Kind::TimeEdit => {
            let size = unsafe { dialog_base_units_to_pixels(core.id, Size::new(80, 12)) };
            Measure { min: size, ideal: size }
        }
        // walk sizes a tab widget to its pages plus the strip
        // chrome; v1: the strip's natural height (captured at
        // creation) — the greedy flags in layout.rs take the
        // remaining space, which is what pages want.
        Kind::TabWidget => {
            let height = TAB_NATURAL
                .with(|natural| natural.borrow().get(&core.id).copied())
                .unwrap_or_else(|| unsafe {
                    let hdc = GetDC(None);
                    let previous = SelectObject(hdc, HGDIOBJ(default_font(GetDpiForSystem()).0));
                    let mut metrics = TEXTMETRICW::default();
                    let _ = GetTextMetricsW(hdc, &mut metrics);
                    let _ = SelectObject(hdc, previous);
                    let _ = ReleaseDC(None, hdc);
                    metrics.tmHeight + metrics.tmExternalLeading + 8
                });
            Measure {
                min: Size::new(0, height),
                ideal: Size::new(0, height),
            }
        }
        // walk's toolbar layout item: one button's size from
        // TB_GETBUTTONSIZE (ideal width = one button, height the
        // row); vertical bars ask TB_GETIDEALSIZE for the stack
        // (walk passes TRUE there), and flags are set per
        // orientation in layout.rs.
        Kind::ToolBar => {
            let hwnd = HWND(core.id as _);
            let (width, height) = if core.orientation.get() == Orientation::Vertical {
                let mut size = SIZE::default();
                let ok = unsafe {
                    SendMessageW(
                        hwnd,
                        TB_GETIDEALSIZE,
                        Some(WPARAM(1)),
                        Some(LPARAM(&mut size as *mut SIZE as isize)),
                    )
                }
                .0 != 0;
                if ok && size.cy > 0 {
                    // walk's defaultButtonWidth for vertical bars.
                    (size.cx.max(100), size.cy)
                } else {
                    (100, 24)
                }
            } else {
                let packed = unsafe { SendMessageW(hwnd, TB_GETBUTTONSIZE, None, None) }.0 as u32;
                let width = (packed & 0xffff) as i32;
                let height = ((packed >> 16) & 0xffff) as i32;
                if height > 0 { (width, height) } else { (0, 24) }
            };
            Measure {
                min: Size::new(0, height),
                ideal: Size::new(width, height),
            }
        }
        // walk's linkLabelLayoutItem: LM_GETIDEALSIZE with the
        // widget's maximum width (0 = no limit) — the ideal is
        // also the minimum; flags are zero (in layout.rs).
        Kind::LinkLabel => {
            let hwnd = HWND(core.id as _);
            let max_width = core.geometry.borrow().max_size.width;
            let mut size = SIZE::default();
            unsafe {
                let _ = SendMessageW(
                    hwnd,
                    LM_GETIDEALSIZE,
                    Some(WPARAM(max_width.max(0) as usize)),
                    Some(LPARAM(&mut size as *mut SIZE as isize)),
                );
            }
            let ideal = Size::new(size.cx, size.cy);
            Measure { min: ideal, ideal }
        }
        Kind::Label => {
            let text = get_text(core.id);
            let ideal = unsafe { text_size(core.id, &text) };
            Measure { min: ideal, ideal }
        }
        Kind::PushButton | Kind::CheckBox | Kind::RadioButton => button_measure(core.id),
        // gh-11: the combo is sized like the line edit — its
        // height follows the font, and without an arm it fell
        // through to Measure::default (0x0, no size hint at all).
        Kind::LineEdit | Kind::ComboBox => line_edit_measure(core.id),
        Kind::ProgressBar => {
            let ideal = unsafe { dialog_base_units_to_pixels(core.id, Size::new(50, 14)) };
            let min = unsafe { dialog_base_units_to_pixels(core.id, Size::new(10, 14)) };
            Measure { min, ideal }
        }
        Kind::Slider => {
            let size = unsafe { dialog_base_units_to_pixels(core.id, Size::new(15, 15)) };
            Measure { min: size, ideal: size }
        }
        Kind::TextEdit => {
            let dpi = dpi(core.id);
            if core.compact_height.get() {
                // walk: min and ideal are the height of the text
                // wrapped at 100 1/96" units wide.
                let width = int_from_96dpi(100, dpi);
                let size = Size::new(width, height_for_width(core.id, width));
                Measure { min: size, ideal: size }
            } else {
                Measure {
                    min: unsafe { dialog_base_units_to_pixels(core.id, Size::new(20, 12)) },
                    ideal: size_from_96dpi(Size96::new(100, 100), dpi),
                }
            }
        }
        // walk's greedyLayoutItem: min 50x50, ideal 100x100 in
        // 1/96" units — the custom widget's box, and walk's
        // `NewGreedyLayoutItem` for its LogView and TableView
        // (walk returns that item straight from tableview.go).
        Kind::CustomWidget | Kind::LogView | Kind::TableView | Kind::TreeView
            | Kind::Splitter | Kind::Sash | Kind::External | Kind::MdiChild => {
            let dpi = dpi(core.id) as i32;
            Measure {
                min: Size::new(mul_div(50, dpi, 96), mul_div(50, dpi, 96)),
                ideal: Size::new(mul_div(100, dpi, 96), mul_div(100, dpi, 96)),
            }
        }
        // walk's ImageView.CreateLayoutItem: mode-dependent (the
        // image's size or a greedy box, see the helper).
        Kind::ImageView => crate::widgets::imageview_measure(core, dpi(core.id)),
        // walk's statusBarLayoutItem: no size hints of its own;
        // xui sizes the bar as a box child with the natural height
        // captured at creation (full width comes from the box
        // alignment, as in walk's docked layout).
        Kind::StatusBar => {
            let height = STATUS_NATURAL
                .with(|natural| natural.borrow().get(&core.id).copied())
                .unwrap_or(0);
            Measure {
                min: Size::new(0, height),
                ideal: Size::new(0, height),
            }
        }
        _ => Measure::default(),
    }
}

/// walk's `buttonLayoutItem`: the ideal size from the button's own
/// ideal-size message, floored at 50x14 dialog units.
fn button_measure(id: NativeId) -> Measure {
    let text = get_text(id);
    let min = unsafe { dialog_base_units_to_pixels(id, Size::new(50, 14)) };
    let ideal = if text.is_empty() {
        min
    } else {
        let hwnd = HWND(id as _);
        let mut size = SIZE::default();
        unsafe {
            let _ = SendMessageW(
                hwnd,
                BCM_GETIDEALSIZE,
                Some(WPARAM(0)),
                Some(LPARAM(&mut size as *mut SIZE as isize)),
            );
        }
        let ideal = Size::new(size.cx, size.cy);
        Size::new(ideal.width.max(min.width), ideal.height.max(min.height))
    };
    Measure { min: ideal, ideal }
}

/// walk's `lineEditLayoutItem` through `sizeHintForLimit`: the
/// height from 50x12 dialog units, the width from the character
/// count — one character minimum, `lineEditGreedyLimit` (29) ideal.
fn line_edit_measure(id: NativeId) -> Measure {
    let char_width = char_width(id);
    let dlg = unsafe { dialog_base_units_to_pixels(id, Size::new(50, 12)) };
    Measure {
        min: Size::new(char_width * 2, dlg.height),
        ideal: Size::new(char_width * 30, dlg.height),
    }
}

/// The width of one character ("M") in the control's font, walk's
/// `initCharWidth`.
fn char_width(id: NativeId) -> i32 {
    unsafe {
        let hwnd = HWND(id as _);
        let hdc = GetDC(Some(hwnd));
        let old = SelectObject(hdc, control_font(hwnd));
        let m: Vec<u16> = "M".encode_utf16().collect();
        let mut extent = SIZE::default();
        let width = if GetTextExtentPoint32W(hdc, &m, &mut extent).as_bool() {
            extent.cx
        } else {
            8
        };
        SelectObject(hdc, old);
        ReleaseDC(Some(hwnd), hdc);
        width
    }
}

/// The font a control draws with, or the default GUI font.
fn control_font(hwnd: HWND) -> HGDIOBJ {
    unsafe {
        let font = SendMessageW(hwnd, WM_GETFONT, Some(WPARAM(0)), Some(LPARAM(0))).0
            as *mut c_void;
        if font.is_null() {
            GetStockObject(DEFAULT_GUI_FONT)
        } else {
            HGDIOBJ(font)
        }
    }
}

/// Text size in native pixels, port of walk's `calculateTextSize`:
/// per line, the widest extent; the heights summed.
unsafe fn text_size(id: NativeId, text: &str) -> Size {
    unsafe {
        let hwnd = HWND(id as _);
        let hdc = GetDC(Some(hwnd));
        let old = SelectObject(hdc, control_font(hwnd));

        let mut size = Size::default();
        for line in text.split('\n') {
            let line = line.trim_end_matches(['\r', ' ']);
            let utf16: Vec<u16> = line.encode_utf16().collect();
            let mut extent = SIZE::default();
            if GetTextExtentPoint32W(hdc, &utf16, &mut extent).as_bool() {
                size.width = size.width.max(extent.cx);
                size.height += extent.cy;
            }
        }

        SelectObject(hdc, old);
        ReleaseDC(Some(hwnd), hdc);
        size
    }
}

/// Dialog base units to pixels, port of walk's
/// `dialogBaseUnitsToPixels`.
unsafe fn dialog_base_units_to_pixels(id: NativeId, dlus: Size) -> Size {
    unsafe {
        let hwnd = HWND(id as _);
        let hdc = GetDC(Some(hwnd));
        let old = SelectObject(hdc, control_font(hwnd));

        // The base units are derived from the extent of 52 characters,
        // as in walk (and as GetDialogBaseUnits does internally).
        const SAMPLE: &str = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
        let utf16: Vec<u16> = SAMPLE.encode_utf16().collect();
        let mut extent = SIZE::default();
        let mut metrics = TEXTMETRICW::default();
        let base = if GetTextExtentPoint32W(hdc, &utf16, &mut extent).as_bool()
            && GetTextMetricsW(hdc, &mut metrics).as_bool()
        {
            Size::new((extent.cx / 26 + 1) / 2, metrics.tmHeight)
        } else {
            Size::new(7, 13)
        };

        SelectObject(hdc, old);
        ReleaseDC(Some(hwnd), hdc);

        Size::new(
            mul_div(dlus.width, base.width, 4),
            mul_div(dlus.height, base.height, 8),
        )
    }
}

pub(crate) fn run_message_loop() -> Result<i32> {
    unsafe {
        loop {
            let mut msg = MSG::default();
            let result = GetMessageW(&mut msg, None, 0, 0);
            if result.0 == 0 {
                return Ok(msg.wParam.0 as i32);
            }
            if result.0 < 0 {
                return Err(Error::Platform("GetMessageW".into()));
            }

            let active = ACTIVE_FORM.with(|form| form.get());
            // Browser keys (arrows, edit shortcuts, Tab inside the
            // page) must reach WebView2: while focus sits in a
            // browser host, skip the dialog-key translation
            // (REVIEW: keyboard routing vs IsDialogMessage).
            #[cfg(feature = "webview")]
            let in_browser = super::webview_windows::focus_is_inside();
            #[cfg(not(feature = "webview"))]
            let in_browser = false;
            if active != 0 && !in_browser && IsDialogMessageW(HWND(active as _), &msg).as_bool() {
                continue;
            }

            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub(crate) fn set_active_form(id: NativeId) {
    ACTIVE_FORM.with(|form| form.set(id));
}

/// Ends the message loop with the given exit code, as walk's
/// `Application.Exit` (`PostQuitMessage`).
/// One drain of the message queue (walk has no counterpart —
/// Win32 messages are processed synchronously; this is the
/// no-loop pump the portable API promises).
/// The logical drives, as walk's `DriveNames` returns them
/// (`C:\`, `D:\`, ...).
pub(crate) fn drive_names() -> Vec<String> {
    use windows::Win32::Storage::FileSystem::GetLogicalDriveStringsW;
    let mut buffer = vec![0u16; 256];
    let len = unsafe { GetLogicalDriveStringsW(Some(&mut buffer)) };
    if len == 0 || len as usize >= buffer.len() {
        return Vec::new();
    }
    buffer[..len as usize]
        .split(|&unit| unit == 0)
        .filter(|slice| !slice.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}

pub(crate) fn pump_events() {
    unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, PeekMessageW, PM_REMOVE, WM_QUIT,
        };
        loop {
            let mut msg = MSG::default();
            if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                break;
            }
            if msg.message == WM_QUIT {
                // Not ours to swallow: put it back for the loop.
                PostQuitMessage(msg.wParam.0 as i32);
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

pub(crate) fn post_quit(exit_code: i32) {
    unsafe { PostQuitMessage(exit_code) };
}

/// Focuses the first focusable descendant of a window, as walk's
/// `focusFirstCandidateDescendant` does after a layout pass.
pub(crate) fn focus_first_tabstop(id: NativeId) {
    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            if !IsWindowVisible(hwnd).as_bool() || !IsWindowEnabled(hwnd).as_bool() {
                return BOOL(1);
            }
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            if style & WS_TABSTOP.0 != 0 {
                *(lparam.0 as *mut HWND) = hwnd;
                return BOOL(0);
            }
            BOOL(1)
        }
    }

    let mut found = HWND::default();
    unsafe {
        let _ = EnumChildWindows(
            Some(HWND(id as _)),
            Some(callback),
            LPARAM(&mut found as *mut HWND as isize),
        );
        if !found.0.is_null() {
            let _ = SetFocus(Some(found));
        }
    }
}

// ---------------------------------------------------------------------------
// NotifyIcon (walk's notifyicon.go): the shell's notification area.
// ---------------------------------------------------------------------------

thread_local! {
    /// The HICON each window's tray icon currently holds — its own
    /// copy, destroyed on replace or delete (like WINDOW_ICONS).
    static TRAY_ICONS: RefCell<HashMap<NativeId, HICON>> = RefCell::new(HashMap::new());
}

/// The NOTIFYICONDATA walk builds: the v3 layout (cbSize stops
/// before guidItem/hBalloonIcon) with `NOTIFYICON_VERSION`, so the
/// callback carries the mouse message directly in lParam.
fn tray_data(window: NativeId) -> windows::Win32::UI::Shell::NOTIFYICONDATAW {
    use windows::Win32::UI::Shell::NOTIFYICONDATAW;
    let mut nid = NOTIFYICONDATAW {
        hWnd: HWND(window as *mut c_void),
        uID: 0,
        ..Default::default()
    };
    // The current struct size: the shell accepts it for every
    // NOTIFYICON_VERSION and reads only what the version defines.
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid
}

fn tray_modify(nid: &mut windows::Win32::UI::Shell::NOTIFYICONDATAW) -> Result<()> {
    use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIM_MODIFY};
    let ok = unsafe { Shell_NotifyIconW(NIM_MODIFY, nid) };
    if ok.as_bool() {
        Ok(())
    } else {
        Err(crate::error::Error::Invalid(
            "Shell_NotifyIcon (modify) failed".into(),
        ))
    }
}

pub(crate) fn tray_add(window: NativeId) -> Result<()> {
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_MESSAGE, NIF_STATE, NIM_ADD, NIM_SETVERSION, NIS_HIDDEN,
        NOTIFYICON_VERSION,
    };
    let mut nid = tray_data(window);
    nid.uFlags = NIF_MESSAGE | NIF_STATE;
    nid.dwState = NIS_HIDDEN;
    nid.dwStateMask = NIS_HIDDEN;
    nid.uCallbackMessage = WM_XUI_TRAY;
    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) };
    if !added.as_bool() {
        let last = unsafe { windows::Win32::Foundation::GetLastError() };
        return Err(crate::error::Error::Invalid(format!(
            "Shell_NotifyIcon (add) failed: {last:?} ({:#x})",
            last.0
        )));
    }
    // XP-compatible message behavior (walk's version choice):
    // lParam carries the mouse/NIN code directly.
    nid.Anonymous.uVersion = NOTIFYICON_VERSION;
    let _ = unsafe { Shell_NotifyIconW(NIM_SETVERSION, &nid) };
    Ok(())
}

pub(crate) fn tray_set_icon(window: NativeId, icon: Option<&crate::icon::Icon>) -> Result<()> {
    use windows::Win32::UI::Shell::NIF_ICON;
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;

    let mut nid = tray_data(window);
    nid.uFlags = NIF_ICON;
    let previous = TRAY_ICONS.with(|icons| icons.borrow_mut().remove(&window));
    match icon {
        Some(icon) => {
            let Some(hicon) = create_icon(&icon.pixels) else {
                return Err(crate::error::Error::Invalid(
                    "cannot create the tray icon".into(),
                ));
            };
            nid.hIcon = hicon;
            TRAY_ICONS.with(|icons| icons.borrow_mut().insert(window, hicon));
        }
        None => {
            nid.hIcon = HICON::default();
        }
    }
    if let Err(error) = tray_modify(&mut nid) {
        // Put the old handle back: the modify failed, so the
        // shell still shows the previous icon.
        if let Some(previous) = previous {
            TRAY_ICONS.with(|icons| icons.borrow_mut().insert(window, previous));
        }
        return Err(error);
    }
    if let Some(previous) = previous {
        unsafe {
            let _ = DestroyIcon(previous);
        }
    }
    Ok(())
}

pub(crate) fn tray_set_tool_tip(window: NativeId, tool_tip: &str) -> Result<()> {
    use windows::Win32::UI::Shell::NIF_TIP;
    let mut nid = tray_data(window);
    nid.uFlags = NIF_TIP;
    // v3's szTip holds 128 units including the terminator.
    let mut tip: Vec<u16> = tool_tip.encode_utf16().collect();
    tip.truncate(127);
    tip.push(0);
    for (slot, unit) in nid.szTip.iter_mut().zip(tip) {
        *slot = unit;
    }
    tray_modify(&mut nid)
}

pub(crate) fn tray_set_visible(window: NativeId, visible: bool) -> Result<()> {
    use windows::Win32::UI::Shell::{NIF_STATE, NIS_HIDDEN};
    let mut nid = tray_data(window);
    nid.uFlags = NIF_STATE;
    nid.dwStateMask = NIS_HIDDEN;
    if !visible {
        nid.dwState = NIS_HIDDEN;
    }
    tray_modify(&mut nid)
}

pub(crate) fn tray_show_message(
    window: NativeId,
    title: &str,
    info: &str,
    kind: crate::widgets::BalloonKind,
    icon: Option<&crate::icon::Icon>,
) -> Result<()> {
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_INFO, NIIF_ERROR, NIIF_INFO, NIIF_NONE, NIIF_USER, NIIF_WARNING,
    };
    let mut nid = tray_data(window);
    nid.uFlags = NIF_INFO;
    nid.dwInfoFlags = match kind {
        crate::widgets::BalloonKind::None => NIIF_NONE,
        crate::widgets::BalloonKind::Info => NIIF_INFO,
        crate::widgets::BalloonKind::Warning => NIIF_WARNING,
        crate::widgets::BalloonKind::Error => NIIF_ERROR,
        crate::widgets::BalloonKind::Custom => NIIF_USER,
    };
    if kind == crate::widgets::BalloonKind::Custom
        && let Some(icon) = icon
    {
        let Some(hicon) = create_icon(&icon.pixels) else {
            return Err(crate::error::Error::Invalid(
                "cannot create the balloon icon".into(),
            ));
        };
        nid.hIcon = hicon;
        nid.uFlags |= NIF_ICON;
    }
    let mut title16: Vec<u16> = title.encode_utf16().collect();
    title16.truncate(63);
    title16.push(0);
    for (slot, unit) in nid.szInfoTitle.iter_mut().zip(title16) {
        *slot = unit;
    }
    let mut info16: Vec<u16> = info.encode_utf16().collect();
    info16.truncate(255);
    info16.push(0);
    for (slot, unit) in nid.szInfo.iter_mut().zip(info16) {
        *slot = unit;
    }
    tray_modify(&mut nid)
}

pub(crate) fn tray_delete(window: NativeId) -> Result<()> {
    use windows::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE};
    use windows::Win32::UI::WindowsAndMessaging::DestroyIcon;
    let nid = tray_data(window);
    let removed = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    if let Some(icon) = TRAY_ICONS.with(|icons| icons.borrow_mut().remove(&window)) {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
    if removed.as_bool() {
        Ok(())
    } else {
        Err(crate::error::Error::Invalid(
            "Shell_NotifyIcon (delete) failed".into(),
        ))
    }
}

pub(crate) fn tray_show_context_menu(window: NativeId, nodes: &[MenuNode]) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        TrackPopupMenuEx, TPM_NOANIMATION, TPM_RIGHTBUTTON, WM_NULL,
    };
    let hwnd = HWND(window as *mut c_void);
    let (x, y) = cursor_position();
    unsafe {
        let menu = CreatePopupMenu().map_err(|e| Error::Platform(format!("CreatePopupMenu: {e}")))?;
        build_menu(menu, nodes)?;
        // The foreground call and the WM_NULL follow are the
        // TrackPopupMenu contract (walk does the same) so the
        // menu dismisses cleanly when focus moves away.
        let _ = SetForegroundWindow(hwnd);
        // No TPM_RETURNCMD: the items arrive as WM_COMMAND on the
        // owner window, exactly like the menu bar, and the normal
        // dispatch raises the actions (walk's own wndproc routes
        // them itself, which is why it asks for the id instead).
        let _ = TrackPopupMenuEx(
            menu,
            (TPM_NOANIMATION | TPM_RIGHTBUTTON).0,
            x,
            y,
            hwnd,
            None,
        );
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
    }
    Ok(())
}

pub(crate) fn cursor_position() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
    let mut point = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut point);
    }
    (point.x, point.y)
}

// ---------------------------------------------------------------------------
// Dialog (walk's Dialog.Run): a modal wait over the same message
// pump — the owner is disabled, tab navigation follows the dialog,
// and the loop ends when the dialog is destroyed.
// ---------------------------------------------------------------------------

thread_local! {
    static MODAL: RefCell<ModalState> = const { RefCell::new(ModalState {
        running: None,
        done: false,
        owner: None,
    }) };
}

#[derive(Default)]
struct ModalState {
    running: Option<NativeId>,
    done: bool,
    /// The owner window — the wake target: the destroy can run
    /// inside GetMessage's synchronous wait, so a WM_NULL posted
    /// to the (still alive) owner makes the loop notice `done`.
    owner: Option<NativeId>,
}

pub(crate) fn run_modal_loop(dialog: NativeId, owner: Option<NativeId>) -> Result<i32> {
    use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows::Win32::UI::WindowsAndMessaging::IsDialogMessageW;

    MODAL.with(|modal| {
        let mut modal = modal.borrow_mut();
        modal.running = Some(dialog);
        modal.done = false;
        modal.owner = owner.filter(|id| *id != 0);
    });
    let owner_hwnd = owner.filter(|id| *id != 0).map(|id| HWND(id as *mut c_void));
    if let Some(owner) = owner_hwnd {
        unsafe {
            let _ = EnableWindow(owner, false);
        }
    }

    let code = unsafe {
        let mut code = 0i32;
        loop {
            let mut msg = MSG::default();
            let result = GetMessageW(&mut msg, None, 0, 0);
            if result.0 == 0 {
                // WM_QUIT: hand it back out so the owner's loop
                // sees the exit too (walk's loop would return it).
                PostQuitMessage(msg.wParam.0 as i32);
                code = msg.wParam.0 as i32;
                break;
            }
            if result.0 < 0 {
                code = -1;
                break;
            }
            if MODAL.with(|modal| modal.borrow().done) {
                break;
            }
            let handled = IsDialogMessageW(HWND(dialog as *mut c_void), &msg).as_bool();
            if handled {
                continue;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
            if MODAL.with(|modal| modal.borrow().done) {
                break;
            }
        }
        code
    };

    if let Some(owner) = owner_hwnd {
        unsafe {
            let _ = EnableWindow(owner, true);
        }
        unsafe {
            let _ = SetForegroundWindow(owner);
        }
    }
    MODAL.with(|modal| {
        let mut modal = modal.borrow_mut();
        modal.running = None;
        modal.done = false;
        modal.owner = None;
    });
    if code < 0 {
        Err(Error::Platform("GetMessageW".into()))
    } else {
        Ok(code)
    }
}

/// The default-button style (walk's `setAndClearStyleBits` on
/// BS_DEFPUSHBUTTON): Enter presses it while the dialog is up.
pub(crate) fn set_button_default(id: NativeId, default: bool) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{BS_DEFPUSHBUTTON, GWL_STYLE};
    let hwnd = HWND(id as *mut c_void);
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let def = BS_DEFPUSHBUTTON as u32;
        let wanted = if default {
            style | def
        } else {
            style & !def
        };
        if wanted != style {
            SetWindowLongW(hwnd, GWL_STYLE, wanted as i32);
        }
    }
    Ok(())
}

/// Windows reads the cancel button from the dialog's core in the
/// command dispatch; nothing to stage here.
pub(crate) fn dialog_set_cancel(_dialog: NativeId, _button: Option<NativeId>) {}

// ---------------------------------------------------------------------------
// ProgressIndicator (walk's progressindicator.go): the taskbar's
// ITaskbarList3, one apartment — every call stays on the window
// thread (the portable drain and the direct setters both run
// there; handles marshal through the wake).
// ---------------------------------------------------------------------------

thread_local! {
    static TASKBARS: RefCell<HashMap<NativeId, windows::Win32::UI::Shell::ITaskbarList3>> =
        RefCell::new(HashMap::new());
    static OVERLAY_ICONS: RefCell<HashMap<NativeId, HICON>> = RefCell::new(HashMap::new());
}

pub(crate) fn progress_attach(window: NativeId) -> Result<()> {
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{ITaskbarList3, TaskbarList};

    if TASKBARS.with(|bars| bars.borrow().contains_key(&window)) {
        return Ok(());
    }
    // walk does not initialize COM explicitly (its runtime has it
    // in the process); initialize on demand and tolerate an
    // apartment that was already chosen.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let taskbar: ITaskbarList3 = unsafe { CoCreateInstance(&TaskbarList, None, CLSCTX_ALL) }
        .map_err(|error| {
            Error::Invalid(format!("CoCreateInstance(ITaskbarList3): {error}"))
        })?;
    // The documentation requires HrInit before any other method.
    unsafe { taskbar.HrInit() }
        .map_err(|error| Error::Invalid(format!("ITaskbarList3.HrInit: {error}")))?;
    TASKBARS.with(|bars| bars.borrow_mut().insert(window, taskbar));
    Ok(())
}

pub(crate) fn progress_release(window: NativeId) {
    // Dropping the interface releases it (windows-rs is RAII);
    // the overlay icon is ours to destroy.
    TASKBARS.with(|bars| bars.borrow_mut().remove(&window));
    if let Some(icon) = OVERLAY_ICONS.with(|icons| icons.borrow_mut().remove(&window)) {
        unsafe {
            let _ = DestroyIcon(icon);
        }
    }
}

fn taskbar(window: NativeId) -> Result<windows::Win32::UI::Shell::ITaskbarList3> {
    TASKBARS
        .with(|bars| bars.borrow().get(&window).cloned())
        .ok_or_else(|| Error::Invalid("no progress indicator on this window".into()))
}

pub(crate) fn progress_set_state(
    window: NativeId,
    state: crate::progressindicator::ProgressState,
) -> Result<()> {
    use windows::Win32::UI::Shell::{
        TBPF_ERROR, TBPF_INDETERMINATE, TBPF_NOPROGRESS, TBPF_NORMAL, TBPF_PAUSED,
    };
    let flags = match state {
        crate::progressindicator::ProgressState::NoProgress => TBPF_NOPROGRESS,
        crate::progressindicator::ProgressState::Indeterminate => TBPF_INDETERMINATE,
        crate::progressindicator::ProgressState::Normal => TBPF_NORMAL,
        crate::progressindicator::ProgressState::Error => TBPF_ERROR,
        crate::progressindicator::ProgressState::Paused => TBPF_PAUSED,
    };
    let hwnd = HWND(window as *mut c_void);
    unsafe { taskbar(window)?.SetProgressState(hwnd, flags) }
        .map_err(|error| Error::Invalid(format!("ITaskbarList3.SetProgressState: {error}")))
}

pub(crate) fn progress_set_value(window: NativeId, completed: u64, total: u64) -> Result<()> {
    let hwnd = HWND(window as *mut c_void);
    unsafe { taskbar(window)?.SetProgressValue(hwnd, completed, total) }
        .map_err(|error| Error::Invalid(format!("ITaskbarList3.SetProgressValue: {error}")))
}

pub(crate) fn progress_set_overlay(
    window: NativeId,
    icon: Option<&crate::icon::Icon>,
    description: &str,
) -> Result<()> {
    use windows::core::PCWSTR;
    let hwnd = HWND(window as *mut c_void);
    let taskbar = taskbar(window)?;
    let previous = OVERLAY_ICONS.with(|icons| icons.borrow_mut().remove(&window));
    let mut hicon = HICON::default();
    if let Some(icon) = icon {
        let Some(created) = create_icon(&icon.pixels) else {
            return Err(Error::Invalid("cannot create the overlay icon".into()));
        };
        hicon = created;
        OVERLAY_ICONS.with(|icons| icons.borrow_mut().insert(window, created));
    }
    let mut description: Vec<u16> = description.encode_utf16().chain(std::iter::once(0)).collect();
    let result = unsafe { taskbar.SetOverlayIcon(hwnd, hicon, PCWSTR(description.as_mut_ptr())) };
    if let Err(error) = result {
        if let Some(previous) = previous {
            OVERLAY_ICONS.with(|icons| icons.borrow_mut().insert(window, previous));
        }
        return Err(Error::Invalid(format!(
            "ITaskbarList3.SetOverlayIcon: {error}"
        )));
    }
    if let Some(previous) = previous {
        unsafe {
            let _ = DestroyIcon(previous);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// TreeView (walk's treeview.go): SysTreeView32 with lazy
// children — the model is queried through the trait object, the
// handle maps mirror walk's HTREEITEM bookkeeping.
// ---------------------------------------------------------------------------

/// view -> (handle as usize -> item)
type TreeItemMap = HashMap<usize, Rc<dyn crate::treeview::TreeItem>>;

thread_local! {
    /// The class name staged for the next `Kind::External`
    /// create (the seam carries a `Kind`, so the name travels
    /// beside it; the create is synchronous, one at a time).
    static PENDING_CLASS: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Registers a window class that uses our window procedure —
/// walk's `MustRegisterWindowClass` (an already-registered
/// class is fine, as walk's `registeredWindowClasses` map
/// allows).
pub(crate) fn register_window_class(name: &str) -> Result<()> {
    use windows::Win32::Foundation::ERROR_CLASS_ALREADY_EXISTS;
    use windows::Win32::UI::WindowsAndMessaging::{RegisterClassExW, CS_HREDRAW, CS_VREDRAW, WNDCLASSEXW};
    ensure_window_classes()?;
    let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let class = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wnd_proc),
        hInstance: HINSTANCE(
            unsafe { GetModuleHandleW(PCWSTR::null()) }
                .map_err(|e| Error::Platform(format!("GetModuleHandleW: {e}")))?
                .0 as isize as *mut c_void,
        ),
        lpszClassName: PCWSTR(wide.as_ptr()),
        ..Default::default()
    };
    let atom = unsafe { RegisterClassExW(&class) };
    if atom == 0 {
        let last = unsafe { windows::Win32::Foundation::GetLastError() };
        if last != ERROR_CLASS_ALREADY_EXISTS {
            return Err(Error::Platform(format!("RegisterClassExW: {last:?}")));
        }
    }
    Ok(())
}

/// Creates a child window with an arbitrary (registered) class —
/// walk's `InitWindow` for external widgets. The class is
/// staged for the create because the seam carries a `Kind`.
pub(crate) fn create_with_class(kind: Kind, parent: NativeId, class: &str) -> Result<NativeId> {
    PENDING_CLASS.with(|pending| *pending.borrow_mut() = Some(class.to_string()));
    let created = create_widget(kind, Some(parent), "", Orientation::Horizontal);
    PENDING_CLASS.with(|pending| *pending.borrow_mut() = None);
    created
}

thread_local! {
    static TREE_MODELS: RefCell<HashMap<NativeId, Rc<dyn crate::treeview::TreeModel>>> =
        RefCell::new(HashMap::new());
    /// view -> (item pointer -> handle)
    static TREE_HANDLES: RefCell<HashMap<NativeId, HashMap<usize, HTREEITEM>>> =
        RefCell::new(HashMap::new());
    static TREE_ITEMS: RefCell<HashMap<NativeId, TreeItemMap>> =
        RefCell::new(HashMap::new());
    /// Selection changes we are making ourselves — TVN_SELCHANGED
    /// would fire per native mutation; the portable side
    /// publishes once (the SETTING_TABLE pattern).
    static SETTING_TREE: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());
}

fn tree_insert(
    view: NativeId,
    parent: HTREEITEM,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Option<HTREEITEM> {
    use windows::Win32::UI::Controls::{TVIF_CHILDREN, TVIF_TEXT, TVITEMW, TVM_INSERTITEMW, TVI_LAST};
    let hwnd = HWND(view as *mut c_void);
    let mut text: Vec<u16> = item.text().encode_utf16().chain(std::iter::once(0)).collect();
    let data = TVITEMW {
        mask: TVIF_TEXT | TVIF_CHILDREN,
        pszText: PWSTR(text.as_mut_ptr()),
        cChildren: TVITEMEXW_CHILDREN(if item.has_child() { 1 } else { 0 }),
        ..Default::default()
    };
    let insert = TVINSERTSTRUCTW {
        hParent: parent,
        hInsertAfter: TVI_LAST,
        Anonymous: TVINSERTSTRUCTW_0 { item: data },
    };
    let handle = unsafe {
        SendMessageW(
            hwnd,
            TVM_INSERTITEMW,
            None,
            Some(LPARAM(&insert as *const TVINSERTSTRUCTW as isize)),
        )
    }
    .0;
    if handle == 0 {
        return None;
    }
    let handle = HTREEITEM(handle);
    TREE_HANDLES.with(|map| {
        map.borrow_mut()
            .entry(view)
            .or_default()
            .insert(Rc::as_ptr(item) as *const () as usize, handle);
    });
    TREE_ITEMS.with(|map| {
        map.borrow_mut()
            .entry(view)
            .or_default()
            .insert(handle.0 as usize, item.clone());
    });
    Some(handle)
}

fn tree_handle(view: NativeId, item: &Rc<dyn crate::treeview::TreeItem>) -> Option<HTREEITEM> {
    TREE_HANDLES.with(|map| {
        map.borrow()
            .get(&view)
            .and_then(|handles| handles.get(&(Rc::as_ptr(item) as *const () as usize)).copied())
    })
}

fn tree_item_for_handle(
    view: NativeId,
    handle: HTREEITEM,
) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    TREE_ITEMS.with(|map| {
        map.borrow()
            .get(&view)
            .and_then(|items| items.get(&(handle.0 as usize)).cloned())
    })
}

fn tree_item_for(view: NativeId, what: u32) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    let hwnd = HWND(view as *mut c_void);
    let found = unsafe {
        SendMessageW(
            hwnd,
            TVM_GETNEXTITEM,
            Some(WPARAM(what as usize)),
            None,
        )
    }
    .0;
    if found == 0 {
        return None;
    }
    tree_item_for_handle(view, HTREEITEM(found))
}

/// Walk's `ensureItemAndAncestorsInserted`: insert the item's
/// ancestor chain (as far as it is missing) and the item itself,
/// returning its handle.
fn tree_ensure_inserted(
    view: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Option<HTREEITEM> {
    if let Some(handle) = tree_handle(view, item) {
        return Some(handle);
    }
    // The chain from the root down: parents first.
    let mut chain = vec![item.clone()];
    let mut current = item.parent().and_then(|weak| weak.upgrade());
    while let Some(parent) = current {
        if tree_handle(view, &parent).is_some() {
            break;
        }
        chain.push(parent.clone());
        current = parent.parent().and_then(|weak| weak.upgrade());
    }
    chain.reverse();
    let mut parent = HTREEITEM(0); // TVI_ROOT is a pseudo handle below
    let mut handle = None;
    for node in &chain {
        let at = if handle.is_none() { TVI_ROOT } else { parent };
        handle = tree_insert(view, at, node);
        handle?;
        parent = handle.unwrap();
    }
    handle
}

/// The children of one item, inserted on first expansion (walk's
/// `insertChildren`).
fn expand_tree_children(view: NativeId, handle: HTREEITEM) {
    let Some(item) = tree_item_for_handle(view, handle) else {
        return;
    };
    // Already populated? The control asks only once per expand
    // for a collapsed-then-collapsed item; a cheap guard: if the
    // item has no child handles yet, insert them.
    let already = TREE_ITEMS.with(|map| {
        map.borrow()
            .get(&view)
            .map(|items| {
                // Any handle whose parent is this one? The map is
                // flat; count inserts below by checking a marker
                // instead: skip when child_count is 0.
                items.is_empty()
            })
            .unwrap_or(true)
    });
    let _ = already;
    let count = item.child_count();
    let hwnd = HWND(view as *mut c_void);
    for index in 0..count {
        if let Some(child) = item.child_at(index) {
            tree_insert(view, handle, &child);
        }
    }
    if count == 0 {
        // No children after all: clear the expander (walk's
        // updateItem with cChildren = 0).
        use windows::Win32::UI::Controls::{TVIF_CHILDREN, TVITEMW, TVM_SETITEMW};
        let hwnd = HWND(view as *mut c_void);
        let data = TVITEMW {
            mask: TVIF_CHILDREN,
            hItem: handle,
            cChildren: TVITEMEXW_CHILDREN(0),
            ..Default::default()
        };
        unsafe {
            SendMessageW(
                hwnd,
                TVM_SETITEMW,
                None,
                Some(LPARAM(&data as *const TVITEMW as isize)),
            );
        }
    }
    let _ = hwnd;
}

pub(crate) fn tree_set_model(
    id: NativeId,
    model: Option<&Rc<dyn crate::treeview::TreeModel>>,
) -> Result<()> {
    use windows::Win32::UI::Controls::{TVM_DELETEITEM, TVI_ROOT};
    let hwnd = HWND(id as *mut c_void);
    SETTING_TREE.with(|setting| setting.borrow_mut().insert(id));
    // Clear everything (walk's clearItems).
    unsafe {
        SendMessageW(hwnd, TVM_DELETEITEM, Some(WPARAM(TVI_ROOT.0 as usize)), None);
    }
    TREE_HANDLES.with(|map| map.borrow_mut().remove(&id));
    TREE_ITEMS.with(|map| map.borrow_mut().remove(&id));
    match model {
        Some(model) => {
            TREE_MODELS.with(|map| map.borrow_mut().insert(id, model.clone()));
            for index in 0..model.root_count() {
                if let Some(root) = model.root_at(index) {
                    tree_insert(id, TVI_ROOT, &root);
                }
            }
        }
        None => {
            TREE_MODELS.with(|map| map.borrow_mut().remove(&id));
        }
    }
    SETTING_TREE.with(|setting| setting.borrow_mut().remove(&id));
    Ok(())
}

pub(crate) fn tree_current_item(id: NativeId) -> Option<Rc<dyn crate::treeview::TreeItem>> {
    tree_item_for(id, TVGN_CARET)
}

pub(crate) fn tree_select_item(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Result<()> {
    use windows::Win32::UI::Controls::{TVM_SELECTITEM, TVGN_CARET};
    let Some(handle) = tree_ensure_inserted(id, item) else {
        return Err(Error::Invalid("item is not in the model".into()));
    };
    let hwnd = HWND(id as *mut c_void);
    SETTING_TREE.with(|setting| setting.borrow_mut().insert(id));
    unsafe {
        SendMessageW(
            hwnd,
            TVM_SELECTITEM,
            Some(WPARAM(TVGN_CARET as usize)),
            Some(LPARAM(handle.0)),
        );
    }
    SETTING_TREE.with(|setting| setting.borrow_mut().remove(&id));
    // One publish per programmatic selection (walk's
    // TVN_SELCHANGED behavior — suppressed above to keep the
    // native churn out).
    if let Some(core) = lookup(id) {
        core.raise_tree_current_item_changed();
    }
    Ok(())
}

pub(crate) fn tree_ensure_visible(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
) -> Result<()> {
    use windows::Win32::UI::Controls::TVM_ENSUREVISIBLE;
    let Some(handle) = tree_ensure_inserted(id, item) else {
        return Err(Error::Invalid("item is not in the model".into()));
    };
    let hwnd = HWND(id as *mut c_void);
    unsafe {
        SendMessageW(
            hwnd,
            TVM_ENSUREVISIBLE,
            None,
            Some(LPARAM(handle.0)),
        );
    }
    Ok(())
}

pub(crate) fn tree_expanded(id: NativeId, item: &Rc<dyn crate::treeview::TreeItem>) -> bool {
    use windows::Win32::UI::Controls::{TVM_GETITEMSTATE, TVIS_EXPANDED};
    let Some(handle) = tree_handle(id, item) else {
        return false;
    };
    let hwnd = HWND(id as *mut c_void);
    let state = unsafe {
        SendMessageW(
            hwnd,
            TVM_GETITEMSTATE,
            Some(WPARAM(handle.0 as usize)),
            Some(LPARAM(TVIS_EXPANDED.0 as isize)),
        )
    }
    .0;
    state & TVIS_EXPANDED.0 as isize != 0
}

pub(crate) fn tree_set_expanded(
    id: NativeId,
    item: &Rc<dyn crate::treeview::TreeItem>,
    expanded: bool,
) -> Result<()> {
    use windows::Win32::UI::Controls::{TVE_COLLAPSE, TVE_EXPAND, TVM_EXPAND};
    let Some(handle) = tree_ensure_inserted(id, item) else {
        return Err(Error::Invalid("item is not in the model".into()));
    };
    let hwnd = HWND(id as *mut c_void);
    let action = if expanded { TVE_EXPAND } else { TVE_COLLAPSE };
    unsafe {
        SendMessageW(
            hwnd,
            TVM_EXPAND,
            Some(WPARAM(action.0 as usize)),
            Some(LPARAM(handle.0)),
        );
    }
    Ok(())
}


// ---------------------------------------------------------------------------
// ListBox owner drawing (walk's listbox.go): the styler drives
// heights and per-item drawing through WM_MEASUREITEM /
// WM_DRAWITEM, which the system sends to the PARENT — routed
// here by the list's control id.
// ---------------------------------------------------------------------------

/// Measures `text` with the widget's font inside `max_width`
/// pixels (walk's `Canvas.MeasureTextPixels` — the same
/// DT_CALRECT walk uses, without a canvas to own).
/// A system color (COLORREF 0x00BBGGRR) as an [`Color`].
fn sys_color(index: windows::Win32::Graphics::Gdi::SYS_COLOR_INDEX) -> Color {
    let value = unsafe { GetSysColor(index) };
    Color::rgb((value & 0xff) as u8, ((value >> 8) & 0xff) as u8, ((value >> 16) & 0xff) as u8)
}

pub(crate) fn measure_text(core: &Core, text: &str, max_width: i32, word_break: bool) -> Size {
    use windows::Win32::Graphics::Gdi::{
        DrawTextW, DT_CALCRECT, DT_END_ELLIPSIS, DT_NOPREFIX, DT_WORDBREAK,
    };
    unsafe {
        let hwnd = HWND(core.id as _);
        let hdc = GetDC(Some(hwnd));
        if hdc.0.is_null() {
            return Size::default();
        }
        let old = SelectObject(hdc, control_font(hwnd));
        let mut flags = DT_CALCRECT | DT_NOPREFIX;
        if word_break {
            flags |= DT_WORDBREAK;
        }
        let _ = DT_END_ELLIPSIS; // v1: ellipsis is not ported (walk's TextEndEllipsis)
        let mut utf16: Vec<u16> = text.encode_utf16().collect();
        utf16.push(0);
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: max_width.max(1),
            bottom: i32::MAX,
        };
        let _ = DrawTextW(hdc, &mut utf16, &mut rect, flags);
        SelectObject(hdc, old);
        ReleaseDC(Some(hwnd), hdc);
        Size::new((rect.right - rect.left).max(0), (rect.bottom - rect.top).max(0))
    }
}

pub(crate) fn list_item_count(id: NativeId) -> usize {
    use windows::Win32::UI::WindowsAndMessaging::LB_GETCOUNT;
    let hwnd = HWND(id as *mut c_void);
    let count = unsafe { SendMessageW(hwnd, LB_GETCOUNT, None, None) }.0;
    if count < 0 {
        0
    } else {
        count as usize
    }
}

pub(crate) fn list_item_text(id: NativeId, index: usize) -> String {
    use windows::Win32::UI::WindowsAndMessaging::{LB_GETTEXT, LB_GETTEXTLEN};
    let hwnd = HWND(id as *mut c_void);
    let len = unsafe { SendMessageW(hwnd, LB_GETTEXTLEN, Some(WPARAM(index)), None) }.0;
    if len < 0 {
        return String::new();
    }
    let mut buffer = vec![0u16; len as usize + 1];
    let copied = unsafe {
        SendMessageW(
            hwnd,
            LB_GETTEXT,
            Some(WPARAM(index)),
            Some(LPARAM(buffer.as_mut_ptr() as isize)),
        )
    }
    .0;
    if copied < 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buffer[..copied as usize])
}

pub(crate) fn list_append_item(id: NativeId, text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::LB_ADDSTRING;
    let hwnd = HWND(id as *mut c_void);
    let mut utf16: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        SendMessageW(
            hwnd,
            LB_ADDSTRING,
            None,
            Some(LPARAM(utf16.as_mut_ptr() as isize)),
        );
    }
}

pub(crate) fn list_item_visible(id: NativeId, index: usize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{LB_GETITEMRECT, LB_GETTOPINDEX};
    let hwnd = HWND(id as *mut c_void);
    let top = unsafe { SendMessageW(hwnd, LB_GETTOPINDEX, None, None) }.0;
    if (top < 0) || (index as isize) < top {
        return (index as isize) >= top && top >= 0;
    }
    let mut rect = RECT::default();
    let ok = unsafe {
        SendMessageW(
            hwnd,
            LB_GETITEMRECT,
            Some(WPARAM(index)),
            Some(LPARAM(&mut rect as *mut RECT as isize)),
        )
    }
    .0;
    if ok == 0 {
        return false;
    }
    let client = client_size(id);
    rect.top < client.height
}

pub(crate) fn list_ensure_visible(id: NativeId, index: usize) {
    use windows::Win32::UI::WindowsAndMessaging::LB_SETTOPINDEX;
    let hwnd = HWND(id as *mut c_void);
    unsafe {
        SendMessageW(hwnd, LB_SETTOPINDEX, Some(WPARAM(index)), None);
    }
}

pub(crate) fn list_set_owner_draw(id: NativeId, on: bool) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{GWL_STYLE, LBS_OWNERDRAWVARIABLE};
    let hwnd = HWND(id as *mut c_void);
    unsafe {
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let wanted = if on {
            style | LBS_OWNERDRAWVARIABLE as u32
        } else {
            style & !(LBS_OWNERDRAWVARIABLE as u32)
        };
        if wanted != style {
            SetWindowLongW(hwnd, GWL_STYLE, wanted as i32);
            let _ = InvalidateRect(Some(hwnd), None, true);
        }
    }
    Ok(())
}

pub(crate) fn list_set_item_height(id: NativeId, index: usize, height: i32) {
    use windows::Win32::UI::WindowsAndMessaging::LB_SETITEMHEIGHT;
    let hwnd = HWND(id as *mut c_void);
    unsafe {
        SendMessageW(
            hwnd,
            LB_SETITEMHEIGHT,
            Some(WPARAM(index)),
            Some(LPARAM(height as isize)),
        );
    }
}


// ---------------------------------------------------------------------------
// MDI (walk's mdi.go): the system MDICLIENT in a frame window,
// documents as real MDI child windows. Unsupported elsewhere —
// see the seam's other backends.
// ---------------------------------------------------------------------------

thread_local! {
    /// Frames hosting an MDICLIENT (their unhandled messages go
    /// to DefFrameProc).
    static MDI_FRAMES: RefCell<HashSet<NativeId>> = RefCell::new(HashSet::new());
    /// frame -> client child.
    static MDI_CLIENTS: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());
    /// Live MDI children (their messages go to DefMDIChildProc)
    /// — child -> frame, so WM_DESTROY can find the portable
    /// frame for the bookkeeping.
    static MDI_CHILDREN: RefCell<HashMap<NativeId, NativeId>> = RefCell::new(HashMap::new());
}

/// MDI exists here.
pub(crate) fn mdi_supported() -> bool {
    true
}

/// Creates the system MDICLIENT inside the frame (walk's
/// `NewMdiMainWindowWithCfg`): `CLIENTCREATESTRUCT` with walk's
/// first-child id, the styles walk uses (MDIS_ALLCHILDSTYLES so
/// children choose their own visibility).
pub(crate) fn mdi_create_client(frame: NativeId) -> Result<NativeId> {
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, CLIENTCREATESTRUCT, MDIS_ALLCHILDSTYLES, WS_CHILD, WS_CLIPCHILDREN,
        WS_EX_CLIENTEDGE, WS_HSCROLL, WS_VSCROLL, WS_VISIBLE,
    };
    let frame_hwnd = HWND(frame as *mut c_void);
    let ccs = CLIENTCREATESTRUCT {
        hWindowMenu: windows::Win32::Foundation::HANDLE::default(),
        idFirstChild: 0xFF00, // walk's mdiFirstChildID
    };
    let client = unsafe {
        CreateWindowExW(
            WS_EX_CLIENTEDGE,
            w!("MDICLIENT"),
            PCWSTR::null(),
            WINDOW_STYLE(
                (WS_CHILD | WS_CLIPCHILDREN | WS_VSCROLL | WS_HSCROLL | WS_VISIBLE).0
                    | MDIS_ALLCHILDSTYLES,
            ),
            0,
            0,
            0,
            0,
            Some(frame_hwnd),
            None,
            Some(HINSTANCE(hinstance_handle()?)),
            Some(&ccs as *const CLIENTCREATESTRUCT as *const c_void),
        )
    }
    .map_err(|e| Error::Platform(format!("CreateWindowEx(MDICLIENT): {e}")))?;
    let client_id = client.0 as isize;
    MDI_FRAMES.with(|frames| frames.borrow_mut().insert(frame));
    MDI_CLIENTS.with(|clients| clients.borrow_mut().insert(frame, client_id));
    Ok(client_id)
}

fn hinstance_handle() -> Result<*mut c_void> {
    let module = unsafe { GetModuleHandleW(PCWSTR::null()) }
        .map_err(|e| Error::Platform(format!("GetModuleHandleW: {e}")))?;
    Ok(module.0 as isize as *mut c_void)
}

/// The window menu (walk's `SetWindowMenu`): a submenu built
/// from `nodes`, handed to the client with WM_MDISETMENU so
/// Windows appends the child list to it, then the frame's menu
/// bar is redrawn.
pub(crate) fn mdi_set_window_menu(
    frame: NativeId,
    client: NativeId,
    nodes: &[MenuNode],
) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{DrawMenuBar, WM_MDISETMENU};
    let frame_hwnd = HWND(frame as *mut c_void);
    let bar = MENU_BARS
        .with(|bars| bars.borrow().get(&frame).copied())
        .ok_or_else(|| Error::Invalid("the frame has no menu bar".into()))?;
    let submenu = unsafe { CreatePopupMenu() }
        .map_err(|e| Error::Platform(format!("CreatePopupMenu: {e}")))?;
    unsafe {
        build_menu(submenu, nodes)?;
    }
    let client_hwnd = HWND(client as *mut c_void);
    unsafe {
        SendMessageW(
            client_hwnd,
            WM_MDISETMENU,
            Some(WPARAM(bar.0 as usize)),
            Some(LPARAM(submenu.0 as isize)),
        );
        let _ = DrawMenuBar(frame_hwnd);
    }
    Ok(())
}

/// One of the four arrange commands (walk's Cascade /
/// TileHorizontally / TileVertically / ArrangeIcons): 0 cascade,
/// 1 tile horizontally, 2 tile vertically, 3 arrange icons.
pub(crate) fn mdi_arrange(client: NativeId, command: u8) -> Result<()> {
    use windows::Win32::UI::WindowsAndMessaging::{
        WM_MDICASCADE, WM_MDIICONARRANGE, WM_MDITILE, MDITILE_HORIZONTAL, MDITILE_VERTICAL,
    };
    let hwnd = HWND(client as *mut c_void);
    let (message, wparam) = match command {
        0 => (WM_MDICASCADE, WPARAM(0)),
        1 => (WM_MDITILE, WPARAM(MDITILE_HORIZONTAL.0 as usize)),
        2 => (WM_MDITILE, WPARAM(MDITILE_VERTICAL.0 as usize)),
        _ => (WM_MDIICONARRANGE, WPARAM(0)),
    };
    unsafe {
        SendMessageW(hwnd, message, Some(wparam), None);
    }
    Ok(())
}

/// Creates a document window inside the client (walk's
/// `NewMdiChildWindow`): WM_MDICREATE with our registered child
/// class (so it runs our window procedure, which ends at
/// DefMDIChildProc) and walk's style (no WS_VISIBLE — the
/// client would activate it before we are ready).
pub(crate) fn mdi_create_child(frame: NativeId, title: &str) -> Result<NativeId> {
    use windows::Win32::UI::WindowsAndMessaging::{
        MDICREATESTRUCTW, WS_CHILD, WS_CLIPSIBLINGS, WS_CLIPCHILDREN, WM_MDICREATE,
        WS_OVERLAPPEDWINDOW,
    };
    let Some(client) = MDI_CLIENTS
        .with(|clients| clients.borrow().get(&frame).copied())
    else {
        return Err(Error::Invalid("the frame has no MDI client".into()));
    };
    register_window_class(MDI_CHILD_CLASS)?;
    let wide_title: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let wide_class: Vec<u16> = MDI_CHILD_CLASS
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mcs = MDICREATESTRUCTW {
        szClass: PCWSTR(wide_class.as_ptr()),
        szTitle: PCWSTR(wide_title.as_ptr()),
        hOwner: windows::Win32::Foundation::HANDLE(hinstance_handle()?),
        x: windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
        y: windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
        cx: windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
        cy: windows::Win32::UI::WindowsAndMessaging::CW_USEDEFAULT,
        style: WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | WS_OVERLAPPEDWINDOW,
        ..Default::default()
    };
    let client_hwnd = HWND(client as *mut c_void);
    let child = unsafe {
        SendMessageW(
            client_hwnd,
            WM_MDICREATE,
            None,
            Some(LPARAM(&mcs as *const MDICREATESTRUCTW as isize)),
        )
    }
    .0;
    if child == 0 {
        return Err(Error::Platform("WM_MDICREATE".into()));
    }
    mdi_child_added(frame, child as NativeId);
    Ok(child as NativeId)
}

/// Records a child for its frame (walk's `frame.children`
/// append) — also used by the portable `new_child`.
pub(crate) fn mdi_child_added(frame: NativeId, child: NativeId) {
    MDI_CHILDREN.with(|children| {
        children.borrow_mut().insert(child, frame);
    });
}

/// Destroys a document through the client (WM_MDIDESTROY), so
/// the client activates the next one and updates the window
/// menu (walk's `MdiChildWindow.Dispose`).
pub(crate) fn mdi_destroy_child(client: NativeId, child: NativeId) {
    use windows::Win32::UI::WindowsAndMessaging::WM_MDIDESTROY;
    MDI_CHILDREN.with(|children| {
        children.borrow_mut().remove(&child);
    });
    let hwnd = HWND(client as *mut c_void);
    unsafe {
        SendMessageW(
            hwnd,
            WM_MDIDESTROY,
            Some(WPARAM(child as usize)),
            None,
        );
    }
}

/// A child's title: SetWindowText, and for the active child the
/// frame's title and the window-menu item follow, as walk's
/// DefMDIChildProc does (our child class runs our window
/// procedure instead).
pub(crate) fn mdi_set_child_title(
    frame: NativeId,
    client: NativeId,
    child: NativeId,
    title: &str,
) -> Result<()> {
    set_title(child, title)?;
    if mdi_active_child(client) == child {
        set_title(frame, title)?;
        use windows::Win32::UI::WindowsAndMessaging::{DrawMenuBar, WM_MDIREFRESHMENU};
        let client_hwnd = HWND(client as *mut c_void);
        unsafe {
            SendMessageW(client_hwnd, WM_MDIREFRESHMENU, None, None);
            let _ = DrawMenuBar(HWND(frame as *mut c_void));
        }
    }
    Ok(())
}

pub(crate) fn mdi_activate_child(client: NativeId, child: NativeId) {
    use windows::Win32::UI::WindowsAndMessaging::WM_MDIACTIVATE;
    let hwnd = HWND(client as *mut c_void);
    unsafe {
        SendMessageW(
            hwnd,
            WM_MDIACTIVATE,
            Some(WPARAM(child as usize)),
            None,
        );
    }
}

/// Positions the frame's status bar (bottom strip) and the MDI
/// client (the rest) — walk's layoutBars + layoutMDIClient.
fn mdi_layout(frame: &Rc<Core>) {
    let Some(client) = MDI_CLIENTS
        .try_with(|clients| clients.borrow().get(&frame.id).copied())
        .unwrap_or(None)
    else {
        return;
    };
    let client_size = client_size(frame.id);
    let status = frame
        .children
        .borrow()
        .iter()
        .find(|child| child.kind == Kind::StatusBar)
        .cloned();
    let status_height = status
        .as_ref()
        .map(|status| measure(status).ideal.height.max(1))
        .unwrap_or(0);
    let client_hwnd = HWND(client as *mut c_void);
    unsafe {
        let _ = SetWindowPos(
            client_hwnd,
            None,
            0,
            0,
            client_size.width,
            (client_size.height - status_height).max(1),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    if let Some(status) = status {
        let bounds = Rectangle::new(
            0,
            (client_size.height - status_height).max(0),
            client_size.width,
            status_height,
        );
        set_bounds(status.id, bounds);
    }
}

pub(crate) fn mdi_active_child(client: NativeId) -> NativeId {
    use windows::Win32::UI::WindowsAndMessaging::WM_MDIGETACTIVE;
    let hwnd = HWND(client as *mut c_void);
    let active = unsafe { SendMessageW(hwnd, WM_MDIGETACTIVE, None, None) }.0;
    if active == 0 {
        0
    } else {
        active as NativeId
    }
}

/// Activates the next (or previous, with `previous`) child —
/// walk's ActivateNext/PreviousMdiChild (the Ctrl+F6 family is
/// Windows' own through DefFrameProc; this is the programmatic
/// path).
pub(crate) fn mdi_activate_sibling(client: NativeId, previous: bool) {
    use windows::Win32::UI::WindowsAndMessaging::WM_MDINEXT;
    let hwnd = HWND(client as *mut c_void);
    unsafe {
        SendMessageW(
            hwnd,
            WM_MDINEXT,
            None,
            Some(LPARAM(previous as isize)),
        );
    }
}

pub(crate) fn mdi_maximize(client: NativeId, child: NativeId) {
    use windows::Win32::UI::WindowsAndMessaging::WM_MDIMAXIMIZE;
    let hwnd = HWND(client as *mut c_void);
    unsafe {
        SendMessageW(hwnd, WM_MDIMAXIMIZE, Some(WPARAM(child as usize)), None);
    }
}

pub(crate) fn mdi_restore(client: NativeId, child: NativeId) {
    use windows::Win32::UI::WindowsAndMessaging::WM_MDIRESTORE;
    let hwnd = HWND(client as *mut c_void);
    unsafe {
        SendMessageW(hwnd, WM_MDIRESTORE, Some(WPARAM(child as usize)), None);
    }
}

pub(crate) fn mdi_minimize(child: NativeId) {
    use windows::Win32::UI::WindowsAndMessaging::{SC_MINIMIZE, WM_SYSCOMMAND};
    let hwnd = HWND(child as *mut c_void);
    unsafe {
        SendMessageW(
            hwnd,
            WM_SYSCOMMAND,
            Some(WPARAM(SC_MINIMIZE as usize)),
            None,
        );
    }
}

pub(crate) fn mdi_is_maximized(child: NativeId) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsZoomed;
    unsafe { IsZoomed(HWND(child as *mut c_void)) }.as_bool()
}

pub(crate) fn mdi_is_minimized(child: NativeId) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsIconic;
    unsafe { IsIconic(HWND(child as *mut c_void)) }.as_bool()
}
