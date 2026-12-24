# xui-toolkit

A cross-platform UI toolkit for Rust — a port of
[walk](https://github.com/lpintes/walk), the "Windows Application
Library Kit" for Go.

xui follows walk's multi-platform approach: one public API with
a separate implementation per operating system (`windows`,
`linux` and `macos` modules behind a `cfg`-selected platform
layer), native controls, and walk's own layout engine so that
forms look and behave the same everywhere.

## Status

Three backends work end to end on CI (Windows, Linux, macOS):

- **Widgets**: `MainWindow`, `Composite`, `Label`, `PushButton`,
  `LineEdit`, `TextEdit` (multiline, with compact height-for-width
  sizing), `LogView` (walk's read-only log pane, with a
  thread-safe output handle for filling it from other threads),
  `LinkLabel` (walk's link markup, activation events), `Icon`
  (from images or files, applied with `MainWindow::set_icon` —
  Windows renders it; GTK4/macOS have no per-window icon API),
  `NumberEdit` (value, range,
  increment), `DateEdit`/`TimeEdit` (walk's `DateEdit` split
  into date and time — the native calendar and spinner
  editors), `GridLayout` (cells, spans, walk's flow) with a
  `Form` row helper (`form.row("Name", &edit)` places a label
  and its control in one call),
  `HSpacer`/`VSpacer`, `TableView` (columns, rows, checkboxes,
  multi-selection through a `TableModel`), `CheckBox`,
  `RadioButton` (with walk's group
  semantics), `ProgressBar`, `Slider` (horizontal and vertical),
  `ListBox` (string items, selection and activation), `ComboBox`
  (string items, non-editable selection), `ImageView`
  (six modes, decoded images, background color), `StatusBar` (items,
  tooltips, clicks), `TabWidget`/`TabPage` (pages, switching),
  `ToolBar` (buttons sharing the menu's actions, horizontal and
  vertical), file drops on the main window (`on_drop_files`),
  `GroupBox` — see the [support matrix](#support-matrix) for
  properties, events and the macOS gate.
- **Canvas drawing**: fills and strokes, ellipses (solid and
  cross-hatched), lines plain and styled with width and dash,
  polylines, images, offscreen `Bitmap`s (blit and tile pattern),
  and text with an optional `Font` and word wrap — the drawing
  example exercises all of it.
- **Layout**: walk's box layout engine ported line by line
  (margins, spacing, stretch factors, alignment, height-for-width
  branches ready for `TextEdit`), unit tested against both
  hand-derived expectations and walk's own output
  (`tests/data/walk_golden.rs`).
- **Win32**: message loop with dialog keys (Tab/Enter), per-monitor
  DPI, default font, `WM_COMMAND`/scroll routing, an application
  manifest embedded as a real `RT_MANIFEST` **for xui's own
  binaries** (hosts embed theirs too — see below), `PrintWindow`
  screenshots that work while the window is hidden.
- **GTK 4**: `GtkFixed` placement under walk's own layout engine,
  GTK measurement, resize tracking through a tick callback, signal
  wiring — tested end to end on CI under Xvfb, with a guard that
  fails the run on any `Gtk-CRITICAL`.
- **macOS (objc2)**: the basic four widgets, AppKit frames with
  walk's top-left coordinate flip, a stopped-and-woken
  `NSApplication` run loop, window delegate for resize/close.
  Widgets beyond the basic four return `Err(Unsupported)` until
  they are ported there.
- **Events**: portable publishers with attach/detach
  (`Subscription`), snapshotting, and panics contained at the
  native callback boundary; each backend translates its native
  notification so every change is announced exactly once.
- **Declarative layer** (`xui::declarative`): declare the tree,
  build it once, look handles up by name with typed, checked
  accessors (walk's `AssignTo` replacement), attach events after
  build. The `d!` macro is sugar over the same builders —
  `xui::d!(Label("s", "hi"))` with `key: value` properties and a
  `children: vec![...]` — and `.build()` stays outside it so
  fallibility remains visible; a test asserts the macro and
  builder spellings produce the same tree. `examples/declarative.rs`
  shows the style; walk's reflection, string properties and
  binding system are deliberately not ported (see the module
  docs).
- **Menus and actions** (`xui::Action`, `Menu`, `MenuBar`):
  reusable commands with a `triggered` event, checkable state,
  and live updates (v1 rebuilds the bar where walk edits items in
  place). Windows drives native `WM_COMMAND`; GTK uses `GMenu`
  models behind `MenuButton` popovers (GTK4 has no classic menu
  bar); `set_menu` is gated on macOS.
- **Dialogs** (`xui::msg_box`, `FileDialog`): modal message boxes
  (walk's `MsgBoxStyle` bits) and open/multiple/save/folder
  pickers (walk's `FileDialog`, with its pipe-separated filter).
  Win32 uses `MessageBoxW` and the common dialogs; GTK spins the
  main context around `AlertDialog`/`FileDialog`; both are gated
  on macOS.
- **WebView** (`xui::WebView`, behind the `webview` feature —
  off by default so non-browser users pay neither the Rust nor
  the system dependency): navigate, navigate to a local `file:`
  URI (properly escaped, for local PDFs and pages), or load
  HTML; a lifecycle phase (`Initializing`/`Ready`/`Failed`)
  with queued requests before readiness, plus
  completion/failure events that carry the engine's `uri()` and
  `title()`. Windows hosts WebView2 (asynchronous — the
  WebView2 Runtime must already be installed; the library never
  installs it), Linux hosts WebKitGTK 6 (an extra system
  package beyond GTK4; PDF display depends on the
  distribution's WebKit build shipping PDF.js), and macOS
  reports `Unsupported` with a WKWebView slot reserved. The
  profile directory defaults under the user's data directory,
  never beside the executable; `examples/webview.rs` is the
  ported example (Go button instead of Enter — xui has no key
  events yet — and no `Bind`, so the address bar follows the
  navigation events).
- **Windows-native extension** (`xui::platform::windows`): a
  borrowed, non-zero HWND accessor for widgets — `NonZeroIsize`,
  so no `windows-rs` type or generation crosses into xui's API.
  This is the deliberate escape route for advanced Win32
  integration that native-windows-gui users want; a scoped
  raw-message/subclass hook is the designed next step (kept out
  of the portable `Widget` trait), and NWG-style style flags
  stay behind this module, never in the common API.
- **`raw-window-handle` interop** (the `raw-window-handle`
  feature): `HasWindowHandle`/`HasDisplayHandle` for top-level
  windows — the real HWND on Windows for `wgpu`-style
  consumers, real `wl_surface`/`wl_display` on a Linux Wayland
  session (the feature pulls in `gdk4-wayland`), and
  `HandleError::Unavailable` on X11 (`gdk4-x11` is not pulled
  in) and on macOS. Child widgets deliberately have no portable
  raw handle,
  and the window handle is valid while the window lives — not
  after `close` destroys the native window.
- **Typed bindings** (`xui::Property`, `Computed`, `Binding`,
  `DataBinder`): a small model layer for forms — observable
  typed values, two-way and one-way bindings through plain
  closures (text, checked, number, visibility, enabled and
  action state are ready-made pairs; widgets never learn about
  bindings and no `sys` code changes), and a group binder with
  explicit reset/submit, dirty tracking, per-binding validators
  and `changed`/`submitted`/`reset` events — `Binding::two_way`
  writes through live, `Binding::staged` holds edits in the
  widget until submit (walk's Accept/Cancel shape). Deliberately *not*
  walk's reflection or expression engine: no `Bind("...")`
  strings, no derive macro, no serde — a computed value is a
  closure over explicitly listed sources. A binding owns its
  subscriptions and detaches both on drop; the module docs have
  the full shape.
- **Accelerator text**: `&` marks a mnemonic (and `&&` a literal
  `&`) everywhere — Windows renders that natively, GTK stores
  mnemonics as `_` in labels, buttons, check boxes and menus
  (stripped in entries and text views), and macOS strips the marks
  (it has none). Unit tests pin the conversions.
- **Accessibility** (`AccRole`, `AccState`, `AccLiveSetting` with
  the MSAA values; `set_accessible_name`/`role`/`state` on every
  widget): Windows pushes them through MSAA Dynamic Annotation
  (`IAccPropServices` + `NotifyWinEvent`, as walk does), GTK maps
  the name and role to its accessible properties, and macOS is
  gated. The values are stored portably, so the getters round-trip
  everywhere.

### The application manifest: hosts embed their own

`winresource`'s link arguments are package-scoped — a library
build script cannot inject a resource into a dependent crate's
executable. This repository's `build.rs` therefore themes **its
own** binaries (examples, tests); a host application gets the
Win95 look (classic buttons, tabs and progress bars) unless it
embeds the same manifest itself. Add `winresource` to the host's
build-dependencies:

```toml
[build-dependencies]
winresource = "0.1"
```

and copy xui's `embed_manifest` into the host's `build.rs` —
the manifest xui uses, verbatim:

```rust
fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_manifest(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
    <assemblyIdentity version="0.1.3.0" processorArchitecture="*" name="xui" type="win32"/>
    <dependency>
        <dependentAssembly>
            <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
        </dependentAssembly>
    </dependency>
    <application xmlns="urn:schemas-microsoft-com:asm.v3">
        <windowsSettings>
            <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2, PerMonitor</dpiAwareness>
            <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">True</dpiAware>
        </windowsSettings>
    </application>
</assembly>"#);
        res.compile().expect("failed to embed application manifest");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
```

`assemblyIdentity`'s `name` is the host's own assembly name —
keep the rest verbatim.

## Example

```rust
use xui::{BoxLayout, Container, Label, MainWindow, PushButton, Size};

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("Hello")?;
    mw.set_size(Size::new(480, 240));
    mw.set_layout(BoxLayout::vertical());

    let label = Label::new(&mw)?;
    label.set_text("Hello, xui!")?;

    let button = PushButton::new(&mw)?;
    button.set_text("Click me")?;
    let label = label.clone();
    button.on_clicked(move || {
        let _ = label.set_text("Clicked!");
    });

    mw.run()?;
    Ok(())
}
```

## Support matrix

Common properties on every widget: `visible`/`set_visible`,
`enabled`/`set_enabled`, `bounds`/`set_bounds`, `request_layout`.
Containers add `set_layout` (`BoxLayout` with margins, spacing,
alignment) and stretch factors.

<!-- generated by `cargo run --example apidump`; CI runs --check so this table cannot drift from the API. -->
<!-- apidump:start -->
| Widget | Properties | Events | Other | Windows | Linux | macOS |
| --- | --- | --- | --- | --- | --- | --- |
| `ProgressIndicator` | completed, overlay_icon, state, total | — | handle | ✓ | ✓ | ✓ |
| `msg_box` | — | — | msg_box | ✓ | ✓ | gated (`msg_box`) |
| `FileDialog` | default_extension, file_path, filter, filter_index, initial_dir_path, title | — | file_paths, show_browse_folder, show_browse_folder_in, show_open, show_open_in, show_open_multiple, show_open_multiple_in, show_save, show_save_in | ✓ | ✓ | gated (`show_file_dialog`) |
| `WebView` | — | navigation_completed, navigation_failed | load_html, navigate, navigate_to_file, navigation_error, phase, title, uri | ✓ | ✓ | gated (`webview_create`) |
| `Action` | checkable, checked, enabled, text, visible | triggered | — | ✓ | ✓ | gated (`set_menu`) |
| `Menu` | — | — | action, separator, submenu | ✓ | ✓ | gated (`set_menu`) |
| `MenuBar` | — | — | menu | ✓ | ✓ | gated (`set_menu`) |
| `Splitter` | fixed, handle_width | — | is_fixed, orientation, with_orientation | ✓ | ✓ | gated |
| `TableView` | check_boxes, columns_orderable, model, multi_selection, selected_indexes | selection_changed, item_activated | add_column, columns, refresh | ✓ | ✓ | gated |
| `TreeView` | current_item, expanded, model | current_item_changed, item_activated, expanded_changed | downgrade, ensure_visible | ✓ | ✓ | gated |
| `register_window_class` | — | — | register_window_class | ✓ | ✓ | ✓ |
| `CheckBox` | checked, text | checked_changed, clicked | — | ✓ | ✓ | gated |
| `ComboBox` | current_index, items | current_index_changed | item_text | ✓ | ✓ | gated |
| `Composite` | — | — | child, children, layout | ✓ | ✓ | ✓ |
| `CustomWidget` | invalidates_on_resize, paint_mode | — | invalidate | ✓ | ✓ | gated |
| `DateEdit` | date, range | date_changed | clear, with_none | ✓ | ✓ | ✓ |
| `Dialog` | cancel_button, center_in_owner, client_size, default_button, owner, title | — | accept, cancel, close, new_without_owner, result, run, show | ✓ | ✓ | ✓ |
| `ExternalWidget` | — | — | — | ✓ | ✓ | ✓ |
| `GradientComposite` | color1, color2, vertical | — | on_color1_changed, on_color2_changed, on_vertical_changed | ✓ | ✓ | ✓ |
| `GroupBox` | title | — | child, children, layout | ✓ | ✓ | gated |
| `HSpacer` | — | — | — | ✓ | ✓ | gated |
| `ImageView` | background, image, margin, mode | image_changed, margin_changed | clear_image, image_size, invalidate | ✓ | ✓ | gated |
| `Label` | text | text_changed | — | ✓ | ✓ | ✓ |
| `LineEdit` | password, read_only, text | text_changed | — | ✓ | ✓ | gated |
| `LinkLabel` | text | text_changed, link_activated | — | ✓ | ✓ | gated |
| `ListBox` | current_index, item_styler, items | current_index_changed, item_activated | append_item, apply_item_heights, ensure_item_visible, item_text, item_visible | ✓ | ✓ | gated |
| `LogView` | — | — | append_text, output, text | ✓ | ✓ | gated |
| `MainWindow` | client_size, icon, menu, owner, size, title | drop_files | build, child, children, layout, on_wake, run, start_timer, stop_timer, synchronize, wake_handle | ✓ | ✓ | ✓ |
| `MdiChildWindow` | bounds, owner, title | — | activate, close, is_active, is_maximized, is_minimized, maximize, minimize, restore | ✓ | gated | gated (`mdi_create_client`) |
| `MdiMainWindow` | menu, size, title, window_menu | active_mdi_child_changed | activate_next_mdi_child, activate_previous_mdi_child, active_mdi_child, arrange_icons, cascade, close_all_mdi_children, mdi_children, new_child, run, tile_horizontally, tile_vertically | ✓ | gated | gated (`mdi_create_client`) |
| `NotifyIcon` | context_menu, icon, tool_tip, visible | activated, message_clicked, mouse_down, mouse_up, mouse_double_click | dispose, downgrade, show_custom, show_error, show_info, show_message, show_warning | ✓ | ✓ | ✓ |
| `NumberEdit` | increment, range, value | value_changed | — | ✓ | ✓ | gated |
| `ProgressBar` | indeterminate, range, value | — | max_value, min_value | ✓ | ✓ | gated |
| `PushButton` | text | clicked | — | ✓ | ✓ | ✓ |
| `RadioButton` | checked, text | checked_changed, clicked | group | ✓ | ✓ | gated |
| `Slider` | range, value | value_changed | max_value, min_value, with_orientation | ✓ | ✓ | gated |
| `StatusBar` | text, tool_tip, width | clicked | add, at, clear, contains, insert, is_empty, items, len, remove, remove_at | ✓ | ✓ | gated |
| `TabPage` | — | — | — | ✓ | ✓ | gated |
| `TabWidget` | current_index | current_page_changed | add_page, page, page_count | ✓ | ✓ | gated |
| `TextEdit` | compact_height, read_only, text | text_changed | append_text | ✓ | ✓ | gated |
| `TimeEdit` | show_seconds, time | time_changed | — | ✓ | ✓ | ✓ |
| `ToolBar` | — | — | add_action, add_separator, item_count, with_orientation | ✓ | ✓ | gated |
| `VSpacer` | — | — | — | ✓ | ✓ | gated |
<!-- apidump:end -->

"Gated" means construction returns `Error::Unsupported` on that
platform yet (walk's per-platform porting order).

### Test coverage

| Test | Windows | Linux | macOS | Covers |
| --- | --- | --- | --- | --- |
| layout/event unit tests | ✓ | ✓ | ✓ | the shared scenario table (hand-derived and against walk's golden output), event order/detach/panic containment |
| `tests/ui_windows.rs` | ✓ | — | — | a real window driven by raw messages: every widget's native notification, user-style clicks, the radio group dance and tab stops, the cross-backend scenario (one-way visibility/enablement plus events), the accessibility name/role/state round-trip with its Dynamic Annotation push, the self-drawn widget's pixels (buffered mode, resize repaint), screenshots |
| `tests/ui_linux.rs` | — | ✓ | — | the same cross-backend scenario in the GTK loop: programmatic events exactly once and in order, hide/show round trips, recursive enablement, the accessibility round-trip through GTK's properties; the self-drawn widget's callback and API (no pixel sampling on GTK). User clicks are a Windows-only stage limit |
| `tests/ui_macos.rs` | — | — | ✓ | initial text and bounds only; the cross-backend scenario needs `LineEdit`, which is still gated — stage limit. Asserts the `CustomWidget`, `TextEdit`, `msg_box` and accessibility gates still hold |
| `tests/declarative_windows.rs` | ✓ | — | — | the declarative layer natively: rollback after a failed build, typed lookup errors, every common option (visible/enabled/min/max/alignment/stretch), range/value properties, events attached after build, and the `d!` macro producing the same tree as the builder API |
| `tests/declarative_linux.rs` | — | ✓ | — | the declarative layer portably: rollback, typed lookup, visible/enabled, range/value, the post-build text event. Bounds-dependent options are covered by the Windows row; the declarative test does not run on macOS (stage limit) |
| `tests/textedit_windows.rs` | ✓ | — | — | multiline `EN_CHANGE` (the programmatic drive runs on the UI thread: `WM_SETTEXT` raises no `EN_CHANGE` for multiline edits), the `ES_READONLY` style, `WM_GETDLGCODE` wanting Enter, and compact height growing through the height-for-width path |
| `tests/textedit_linux.rs` | — | ✓ | — | the portable TextEdit contracts: exactly-once text events for set and append, read-only and compact-height round trips. The hfw growth is covered by the Windows row |
| `tests/menu_windows.rs` | ✓ | — | — | native menu commands (`WM_COMMAND`, lParam 0), grayed/checked/hidden states surviving rebuilds, the checkable toggle, submenu items, and the rebuild-on-change model |
| `tests/menu_linux.rs` | — | ✓ | — | the menu builds, installs and rebuilds through every portable change. Activation is a Windows-only stage limit (no native click driver here) |
| `tests/dialog_windows.rs` | ✓ | — | — | the modal dialogs answered through their own buttons: a message box returns the pressed id (IDNO), a cancelled file dialog returns no paths |
| `tests/listbox_windows.rs` | ✓ | — | — | items through the native control, selection and activation through the LBN notifications a click produces (delivered to the parent, as Windows does) |
| `tests/listbox_linux.rs` | — | ✓ | — | the portable contracts: items round-trip, exactly-once selection events, rebuild clears the selection. User clicks are a Windows-only stage limit |
| `tests/imageview_windows.rs` | ✓ | — | — | a generated split-color image read back from the window: margins show the background, the image draws the right halves (the GDI+ path, flips caught) |
| `tests/imageview_linux.rs` | — | ✓ | — | portable contracts: loading publishes once, same-path is a no-op, margin events, failed loads keep state. Pixel output is a Windows-only stage limit |
| `tests/logview_windows.rs` | ✓ | — | — | text queued by a background thread reaches the UI thread through the wake message and lands in the edit |
| `tests/logview_linux.rs` | — | ✓ | — | the portable half: idle wakeups drain the queue on the UI thread into the edit |
| `tests/statusbar_windows.rs` | ✓ | — | — | parts and aligned texts through the native control (SB_ messages probed empirically), a click delivered as NM_CLICK with the part index |
| `tests/statusbar_linux.rs` | — | ✓ | — | portable list contracts: containment, bounds-checked errors, visibility following the item count. Part rendering and clicks are a Windows-only stage limit |
| `tests/linklabel_windows.rs` | ✓ | — | — | walk's markup round-trips through SysLink, the max-width cap wraps the measured height, a click arrives as NM_CLICK carrying index/id/URL |
| `tests/linklabel_linux.rs` | — | ✓ | — | walk-style markup stored and read back exactly (the Pango conversion's parser is unit-tested in the backend); driving an activation is a Windows-only stage limit |
| `tests/drawing_windows.rs` | ✓ | — | — | every new primitive read back from the widget's pixels: background, solid ellipse, polyline band, blitted bitmap, pattern fill, and font ink (hatch and dash run without pixel expectations) |
| `tests/drawing_linux.rs` | — | ✓ | — | every primitive runs in the paint callback and an explicit invalidate repaints; pixel reads are a Windows-only stage limit |
| `tests/tabs_toolbar_windows.rs` | ✓ | — | — | native tab inserts, page show/hide, a user switch delivered as TCN_SELCHANGE through the wrapper (walk's two-window shape), and a toolbar click's WM_COMMAND firing the shared action |
| `tests/tabs_toolbar_linux.rs` | — | ✓ | — | portable contracts: page bookkeeping, exactly-once current-page events, bounds-checked errors, toolbar item lists. Driving a notebook switch is a Windows-only stage limit |
| `tests/imageicon_windows.rs` | ✓ | — | — | an icon built from pixels reaches the window: WM_GETICON returns it and GetIconInfo reports its 16x16 dimensions |
| `tests/imageicon_linux.rs` | — | ✓ | — | icons are portable data: image/file loading round-trips and set_icon is the documented no-op |
| `tests/dropfiles_windows.rs` | ✓ | — | — | a fabricated HDROP delivered as WM_DROPFILES — the real arrival path — publishes the paths into the handler, which fills the edit |
| `tests/dropfiles_linux.rs` | — | ✓ | — | the portable half: the handler attaches and the payload accessor stays clean. Delivering a drop is a Windows-only stage limit |
| `tests/numberedit_windows.rs` | ✓ | — | — | walk's value/range/clamp contracts, the user EN_CHANGE commit through the child map, and a fabricated UDN_DELTAPOS stepping the value |
| `tests/numberedit_linux.rs` | — | ✓ | — | the portable contracts through the native spin button: exactly-once events, range clamping, increment |
| `tests/gridlayout_windows.rs` | ✓ | — | — | walk's flow placement, same-row/same-column cell origins, span anchors, and the spacer's greedy push verified from real bounds |
| `tests/gridlayout_linux.rs` | — | ✓ | — | portable contracts: flow cells, range bookkeeping, foreign-child and zero-span errors, re-placement. Geometry is a Windows-only stage limit |
| `tests/multiplepages_windows.rs` | ✓ | — | — | the multiplepages pieces: vertical toolbar styles (CCS_VERT) with its buttons, and remove_child taking a page out of the container until its native window dies |
| `tests/multiplepages_linux.rs` | — | ✓ | — | portable contracts: page container bookkeeping through remove + re-create, vertical toolbar action list. Native styles are a Windows-only stage limit |
| `tests/tableview_windows.rs` | ✓ | — | — | rows and columns through the native list view (cell text, header count, checkbox style), and the exactly-once selection event driven through a button click |
| `tests/tableview_linux.rs` | — | ✓ | — | portable contracts: columns, refresh with and without a model, selection round-trips with once-per-set events. Native rendering is a Windows-only stage limit |
| `tests/settings.rs` | ✓ | ✓ | — | the `SettingsStore` contract on a memory store: geometry save/restore round-trip, a named child's table state surviving a store swap, the WM_CLOSE/loop-exit save shapes |
| `tests/settings_windows.rs` | ✓ | — | — | geometry (100 50 640 480) restored before show and saved back, plus the TableView's column order and widths surviving a real run — read back through the live control at close time |
| `tests/notifyicon.rs` | ✓ | ✓ | ✓ | the portable `NotifyIcon` contract: hidden start, deduplicating setters, balloons, one-icon-per-window, dispose and the weak handle — the shell is optional (a session whose job object blocks the shell skips with a note, like an environmental Gtk-WARNING) |
| `tests/notifyicon_windows.rs` | ✓ | — | — | the tray callback as the shell delivers it: a fabricated WM_APP+2 with NIN_SELECT/NIN_KEYSELECT, the balloon click and the mouse codes publish exactly the walk events, and nothing fires after dispose |
| `tests/dialog_modal_windows.rs` | ✓ | — | — | the modal round trip: run blocks with the owner disabled, the default button's real BM_CLICK accepts (Dialog::OK), a fabricated IDCANCEL presses the cancel button (Dialog::CANCEL), and the owner is re-enabled and keeps its loop |
| `tests/dialog_linux.rs` | — | ✓ | — | the result protocol (accept/cancel/close, the descendant rule) and the nested-loop wait: run blocks until a scheduled accept destroys the dialog, then reports the result — one test function, because gtk4-rs pins GTK to the first test thread |
| `tests/progressindicator.rs` | ✓ | ✓ | — | the state machine (walk's PIState/total/completed) and the `ProgressHandle` sharing state with a worker thread's write; skips with a note where the taskbar object cannot be created (environmental) |
| `tests/gradientcomposite.rs` | ✓ | ✓ | — | the three properties with deduped change events, the gradient background appearing on a color change, and the solid/clear round-trip through `Widget::set_background` |
| `tests/gradientcomposite_windows.rs` | ✓ | — | — | the backgrounds reach the pixels: a solid red fill and a white-to-blue gradient read back through PrintWindow (tolerance-matched — the GDI+ + capture round trip is off by a few points per channel) |
| `tests/treeview.rs` | ✓ | ✓ | — | the model traits with lazy children (child_count proven untouched until the first expansion), selection through current_item, the expansion state and event payload — one test function per file (gtk4-rs pins GTK to the first test thread) |
| `tests/splitter.rs` | ✓ | ✓ | — | sashes inserted between children, the row filling the client exactly (children + 2×handle), fixed children keeping their size through a re-layout, and the orientation/handle-width API |
| `tests/listbox_ownerdrawing.rs` | ✓ | ✓ | — | the styler switch (a fixed-height styler's `item_height` runs per row), appended rows reading back through `item_text`, and the visibility pair after a pump |
| `tests/externalwidgets.rs` | ✓ | ✓ | — | class registration (twice is fine), children of a registered class with name/background round-trips, and — on Windows — a real WM_LBUTTONDOWN arriving through our window procedure |
| `tests/mdi.rs` | — | ✓ | ✓ | MDI reports `Error::Unsupported` off Windows, naming the API |
| `tests/mdi_windows.rs` | ✓ | — | — | two documents through WM_MDICREATE, activation publishing through WM_MDIACTIVATE, retitling, maximize/restore state, closing through the client, and the Window menu + arrange commands |

- **`settings`** is a trait-based persistence layer (`SettingsStore`):
  install one with `settings::set_settings` (walk's `App().SetSettings`),
  and every widget's **`name`** becomes its persistence key. A named
  main window saves its **frame** (x y w h in 96-dpi pixels) and its
  named descendants' state **before it closes** (walk's
  `FormBase.close` — on Windows via WM_CLOSE, while the window is
  still alive) and restores it **before it is shown** (walk's
  `FormBase.Show`); `TableView` additionally persists its **column
  order and widths** (display order from the control, live widths — a
  dragged width survives; a row refresh leaves the columns alone so the
  state is not reset). Walk's concrete `IniFileSettings` lives in
  `examples/settings.rs` as one implementation of the trait: the
  library ships no file format — apps bring their store (the example's
  format is walk's: `key[|YYYY-MM-DD]=value`). Deviation: the store is
  a trait rather than walk's concrete type, so an app can persist to
  anything (a file, a registry, a test's memory).

- **`NotifyIcon`** (walk's tray icon) is real on Windows —
  `Shell_NotifyIcon` add/modify/delete, the v3 callback message
  (walk's `notifyIconMessageId` → WM_APP+2) routed to the portable
  `activated`/`message_clicked`/mouse events, balloons, and a
  context menu that reuses the menu plumbing (commands arrive as
  WM_COMMAND, like the menu bar). One icon per window, matching
  walk's single message slot. GTK4 removed the tray API and macOS
  has none, so `set_icon`/`set_visible`/… are documented no-ops
  there — the object exists everywhere (the matrix shows ✓✓✓),
  the shell calls only do work on Windows. Handlers on the icon's
  own events capture a [`NotifyIconWeak`] (the event lives inside
  the icon — the `Rc` cycle rule). In a session whose job object
  blocks the shell (harness sandboxes; `JOB_OBJECT_UILIMIT_HANDLES`),
  `NotifyIcon::new` reports the shell error and the integration
  tests skip with a note — the dispatch itself is covered by
  shell-free unit tests.

- **`Dialog`** (walk's `dialog.go`) is a modal form: owned top-
  level window (`Dialog::new(&owner)`), `run()` pumps until it is
  destroyed and returns the `result` (`accept`/`cancel`/`close`),
  default and cancel buttons follow walk's command protocol (the
  default takes `BS_DEFPUSHBUTTON` and is what Enter presses;
  IDCANCEL/Escape presses the cancel button), and it centers
  itself in the owner on show. The modal wait is per backend:
  Windows disables the owner and pumps until the dialog's
  `WM_DESTROY` (a wake through the owner covers destroys that
  happen inside `GetMessage`'s synchronous wait), GTK runs a
  nested `glib::MainLoop` quit by the close request, and macOS
  waits in run-loop slices until the window is gone (documented
  v1 — AppKit's `runModalForWindow` comes later). The dialog role
  goes through the accessibility seam, so screen readers announce
  it as a dialog.

- **`ProgressIndicator`** (walk's taskbar progress) keeps its
  state — `ProgressState` (walk's `PIState`/`TBPF_*`), total,
  completed, overlay — in the portable layer and applies it
  through `ITaskbarList3` on Windows (`CoCreateInstance` +
  `HrInit`, as walk's `newTaskbarList3`); GTK and macOS have no
  taskbar progress API, so their calls are documented no-ops.
  [`ProgressIndicator::handle`] returns a `Send + Sync`
  **`ProgressHandle`** for background work — walk's example
  drives completion from a goroutine; COM lives in one
  apartment, so the handle writes the shared state and wakes the
  window thread, where the drain applies it (every backend's
  wake drains progress next to posted text). The last handle
  drop releases the taskbar object — from the window thread that
  is a real release; from a worker thread the backend's
  thread-local lookup misses by design, never crossing
  apartments.

- **Backgrounds and `GradientBrush`** (walk's `brush.go`
  gradient types + the `Background` property): any widget takes
  `set_background(Some(Background::Solid(..) | Background::Gradient(..)))`.
  A brush is a triangle mesh over colored vertexes
  (`GradientBrush::new`) or a two-color linear gradient built as
  a strip (`GradientBrush::horizontal`/`vertical`); coordinates
  are normalized unless they exceed 1 (walk's absolute rule).
  The mesh is rasterized portably with barycentric
  interpolation at a canonical size and the backend stretches
  it — Windows paints it in the widget's `WM_PAINT` (the
  self-drawn path, extended to any widget that carries a
  background) and suppresses the system erase; Linux ships it
  to GTK as a per-widget CSS `background-image` data URI;
  macOS has no widget background API (documented no-op — walk's
  gradient code is `//go:build windows` too).
  **`GradientComposite`** (walk's widget of the same name) wraps
  a composite with `vertical`/`color1`/`color2` and their change
  events, rebuilding the gradient on every change — the
  gradientcomposite example drives it by hand where walk uses
  `Bind` expressions.

- **`TreeView`** (walk's `treeview.go`) shows a hierarchy from
  the `TreeItem`/`TreeModel` traits: items expose text, parent
  and children lazily (a model may populate on first count, as
  the filebrowser example's `Directory` does; `has_child` has a
  `child_count` default with walk's optional-`HasChilder`
  override), the model exposes its roots plus one change event
  (walk's four model events collapsed into one refresh for v1 —
  the filebrowser publishes none for the tree). On GTK the
  population inserts the real children *before* dropping the
  dummy row (a childless parent collapses and its children never
  join the view's row tree — unselectable), selection runs in
  `Browse` mode, and a programmatic select publishes exactly
  once through the `SETTING_TABLE`-style suppression. Selection,
  activation and expansion are the three view events with the
  publish-then-read payload (`current_item()` /
  `expanded_item()`), `set_current_item` walks the ancestor
  chain, and the first expansion populates the children (walk's
  lazy `insertChildren` — Windows through `TVN_ITEMEXPANDING`,
  GTK through `row_expanded` with a dummy row). Windows drives
  `SysTreeView32`; GTK uses `GtkTreeView` + `TreeStore` (the
  soft-deprecated family, scoped like TableView); macOS is
  gated. Item images and `ItemAt`/`ItemHeight` are not ported
  yet; a Windows quirk the tests document: the control reports
  `TVN_ITEMEXPANDED` for the first programmatic expansion and
  stays quiet through further `TVM_EXPAND`s — the arm publishes
  whenever the control reports, as walk's does.

- **`Splitter`** (walk's `splitter.go`) puts children next to
  each other with draggable sashes: children alternate with
  internal `Sash` children (`[widget, sash, widget, ...]`) and
  the sash positions *are* the split — the first reposition
  distributes the space (equal shares, `set_fixed` children
  keeping their size, walk's stretch-1 model), later passes
  follow the sashes, so a drag survives resizes. The sashes
  carry new **mouse events** on the `Widget` trait
  (`mouse_down`/`mouse_up`/`mouse_move`/`mouse_double_click`
  with the publish-then-read `current_mouse_event()` payload):
  Windows gets them from its window procedure (with capture, so
  a drag keeps its events outside the sash), GTK from
  `EventControllerMotion` + `GestureClick`; only widgets with
  our own window class receive them (system-class controls
  don't). macOS gets the container but never fires the events
  (no public AppKit route — documented). `Sash` is internal —
  applications construct `Splitter` only (the apidump matrix
  skips it).

- **`ItemStyler`** (walk's owner-drawn ListBox): `set_item_styler`
  switches the list to owner-drawing and the backends call the
  trait — `default_item_height`/`item_height` for the rows
  (walk's `LB_SETITEMHEIGHT` on Windows, row size requests on
  GTK) and `style_item` with a [`ListItemStyle`] (selection-aware
  colors, bounds, a canvas) — plus `append_item`,
  `item_text`, `item_visible`/`ensure_item_visible` and the
  width-dependent re-measure on resize (walk's
  `ensureVisibleItemsHeightUpToDate`). The trait takes a
  **`TextMeasurer`** (walk's `lb.MeasureText` through a canvas)
  so a styler never holds the list box — no `Rc` cycle. The
  canvas drawing itself is Windows-only in v1 (GTK applies the
  heights and keeps native row rendering — documented in the
  inventory). Walk's `Synchronize` split into
  `MainWindow::on_wake` + a `Send` [`WakeHandle`]: the handler
  is created on the UI thread (where `Rc` captures are legal)
  and a background thread only pokes the window — plus
  `MainWindow::synchronize` for plain `Send` closures.

- **Window timers** (`MainWindow::start_timer`/`stop_timer`,
  REVIEW.md gh-6 — an xui-native API; walk has no public
  `Form.Timer`): several independent periodic `Fn()` callbacks
  per window that run **on the UI thread** like every other
  handler — `Rc` captures are legal, a handler may stop its own
  or another timer, window teardown cancels everything, and
  generation checks keep stale native ticks out of user code.
  No thread and no async runtime: the callback is for UI work
  and nonblocking polls only — blocking network, filesystem, or
  service work stays on its worker thread, which wakes the UI
  through `WakeHandle`/`synchronize` as before (XSync's
  blocking service fetch remains on its worker unless it becomes
  nonblocking; the timer does not change that). Intervals are
  at least one millisecond (fractional values round up), ticks
  may coalesce while the UI thread is busy, and **macOS returns
  `Error::Unsupported`** after validating the interval — the
  backend is deliberately basic there. See `examples/timer.rs`.

- **`ExternalWidget`** + **`register_window_class`** (walk's
  `InitWidget`/`MustRegisterWindowClass`): a child of a class
  the application registers — the class uses our window
  procedure, so mouse events, the stage-34 background and the
  layout all work on it (walk instead subclasses every system
  class; xui only needs that for controls it does not own, which
  the events cover). `InitWrapperWindow` (wrapping an existing
  control with a custom `WndProc`) is not ported — the example's
  `MyPushButton` logs through `on_clicked` instead. Outside
  Windows the class name means nothing: the widget is a plain
  container/view with the same API (documented).

- **`MdiMainWindow`/`MdiChildWindow`** (walk's `mdi.go`): a
  frame whose client area is the system `MDICLIENT` and
  documents as real MDI child windows — Cascade/Tile/Arrange,
  the Window menu (Windows appends the child list through
  `WM_MDISETMENU`), the active-child event, and the standard
  MDI keyboard, all via `DefFrameProc`/`DefMDIChildProc` at the
  end of our window procedures (our child class is registered
  through `register_window_class`). **Windows-only**: this
  resolves walk's open MDI question as *not available*
  on Linux/macOS — every constructor returns
  `Error::Unsupported` there (GTK has no child windows inside a
  window), and the example bows out with a message. The dirty
  prompt lives in the File→Close action because xui has no
  cancelable closing event yet.

The cross-backend scenario (one nested tree, the same visibility,
enablement and event checks) lives in `tests/support/scenario.rs`
and documents how each platform drives it.

## Testing

```sh
cargo test                              # all platforms
cargo clippy --all-targets -- -D warnings
cargo clippy --target aarch64-apple-darwin --all-targets -- -D warnings  # macOS code from anywhere
```

CI runs the build, tests and clippy with `-D warnings` on
`windows-latest`, `ubuntu-latest` (under Xvfb) and `macos-latest`.
UI test screenshots land in `target/ui-test/`.

To type-check the Linux-only code (the GTK backend and
`tests/ui_linux.rs`) from a machine without GTK development
packages:

```powershell
powershell -File tools/check-linux.ps1
```

It compiles a tiny `pkg-config` shim into the gitignored `.tmp/`
(`cargo clippy` never links, so the probe results are unused) and
runs `cargo clippy --target x86_64-unknown-linux-gnu --all-targets
-- -D warnings` — CI's Linux clippy step, run locally.

Layout expectations can be regenerated from a walk checkout with
`tools/layout_golden/` (see its README).

## License

MIT, like the port's own code. walk is BSD-licensed; see its
repository.
