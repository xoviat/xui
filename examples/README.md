# Porting walk's examples

walk ships27 examples (`examples/` in the walk repository, cloned
in `.tmp/walk-reference/` for regeneration work). This directory
holds the xui ports; each file keeps walk's window title and
structure and notes where it deviates — usually because xui has
deliberately not ported a feature (data binding, shortcuts,
toolbars) or because a widget is not ported yet.

Two substitution rules apply:

* Where an example needs *functionality* covered by a widely used
  cross-platform crate, the example may use that crate directly —
  as a **dev-dependency only**: the xui library itself must not
  depend on it. (`clipboard` uses `arboard`, `logview` uses `log`, and `tableview` uses `jiff` — for Go's builtin `time` — this way.)
* Where walk uses Go's builtin `image` package, the Rust
  equivalent is the `image` crate — that one *is* a library
  dependency, because it plays the role of a standard library.

Status of every walk example:

| walk example | status | needs |
| --- | --- | --- |
| `actions` | **ported** (`actions.rs`) | — (adapted: no `Bind` conditions, shortcuts, toolbar, images or context menu) |
| `radiobutton` | **ported** (`radiobutton.rs`) | — (adapted: `Bind` replaced by `checked_changed` handlers; no `DataBinder`) |
| `clipboard` | **ported** (`clipboard.rs`) | uses `arboard` (example-only crate substitute for walk's `Clipboard()`) |
| `databinding` | blocked | data binding (deliberately not ported), `Dialog`, effects |
| `drawing` | **ported** (`drawing.rs`) | — (adapted: the paint callback receives the full client area — walk reads `ClientBounds` — and the dash pattern comes from GDI+ on Windows and a width-scaled one on GTK) |
| `dropfiles` | **ported** (`dropfiles.rs`) | — (the handler receives the paths as the event's payload, as walk passes them to `OnDropFiles`) |
| `externalwidgets` | **ported** (`externalwidgets.rs`) | — (adaptations: MyPushButton's custom `WndProc` wrapper is not ported — system-class controls do not route to our window procedure — so its log goes through `on_clicked`; the class runs our wnd proc for the registered `MyWidget`s, where walk subclasses system classes; Linux/macOS treat the class name as a Windows concept and make plain containers) |
| `filebrowser` | **ported** (`filebrowser.rs`) | — (adapted: the WebView preview pane is dropped (written before xui's own WebView existed — it could come back in a later stage) so the splitter holds two panes and the table's selection handler went with it; `walk.DriveNames` is `xui::drive_names()`, the sorted reflect model is the `TableModel` trait formatting its own cells, item images are not ported yet) |
| `gradientcomposite` | **ported** (`gradientcomposite.rs`) | — (adapted: walk's `Bind(...)` expressions are direct handlers — the databinding example is out of scope; the `Border` flag is not ported; the background paints on Windows and Linux, macOS has no widget background API) |
| `imageicon` | **ported** (`imageicon.rs`) | — (adapted: `set_icon` applies on Windows only — GTK4 and macOS have no per-window icon API; walk's explicit icon disposal is unnecessary for pixel-data icons) |
| `imageview` | **ported** (`imageview.rs`) | — (adapted: row boxes instead of `Grid{Columns: 2}`) |
| `imageviewer` | **ported** (`imageviewer.rs`) | — (adapted: no icons on the Open items yet, the toolbar sits first in the window's box instead of walk's docked edge, and a page whose image fails to load stays in place) |
| `linklabel` | **ported** (`linklabel.rs`) | — (adapted: activation carries the link as the event's payload (walk passes it to the handler); prints to stdout instead of `log` — Rust's `log` needs a registered logger; per-link `Enabled`/`Visited` states not ported) |
| `listbox` | **ported** (`listbox.rs`) | — (adapted: a horizontal box instead of `HSplitter`, a plain name/value vector instead of `EnvModel`) |
| `listbox_ownerdrawing` | **ported** (`listbox_ownerdrawing.rs`) | — (adaptations: text measuring goes through the portable `TextMeasurer` the backends pass to the styler instead of walk's canvas; the list's strings and the styler's entries are kept in step by hand — xui's ListBox is string-based; timestamps via `jiff`; MultiSelection not ported yet, so the follow-the-end check is visibility-only; `StyleItem`'s canvas paints on Windows, GTK keeps native rows with the heights applied) |
| `logview` | **ported** (`logview.rs`) | uses `log` (example-only stand-in for Go's builtin `log`: `log.SetOutput` becomes the example's `set_output` over `LogView::output`) |
| `mdi` | **ported** (`mdi.rs`) | — (adaptations: MDI is Windows-only — every call returns `Unsupported` elsewhere, the example says so and exits cleanly, resolving multiplatform.md's open question as "not available"; the dirty prompt runs in the File→Close action since xui has no cancelable closing event — the child's X does not ask; no Ctrl+N shortcut — xui has no shortcut API yet) |
| `multiplepages` | **ported** (`multiplepages.rs`) | — (adapted: the machinery composes a MainWindow instead of Go-embedding one, the vertical nav bar is not wrapped in a `ScrollView`, toolbar buttons are text-only until icons reach bars, and the title update runs inline where walk publishes an event) |
| `notifyicon` | **ported** (`notifyicon.rs`) | — (adapted: xui's `run` shows the host window where walk's `Form.Run` does not — the tray itself is identical; on Linux/macOS the calls are documented no-ops since GTK4 has no tray API) |
| `progressindicator` | **ported** (`progressindicator.rs`) | — (adapted: the worker marshals to the window thread through a `ProgressHandle` instead of calling COM from a goroutine; on Linux/macOS the taskbar calls are documented no-ops; an unavailable taskbar object exits with the error where walk logs per call) |
| `settings` | **ported** (`settings.rs`) | — (adapted: the store is example-local — `IniFileSettings` in walk's exact `key[\|date]=value` format — because the library ships a `SettingsStore` trait instead of walk's concrete file store; the app installs it with `set_settings`) |
| `slider` | **ported** (`slider.rs`) | — (adapted: cells placed directly through `GridLayout::place_next` — the same row-major flow walk's declarative builder computes; the button prints to stdout instead of Go's `log`) |
| `statusbar` | **ported** (`statusbar.rs`) | — (adapted: no icons yet — the clicked item toggles its text only and the icon-only item is left out; the bar is the last box child instead of walk's docked window edge) |
| `tableview` | **ported** (`tableview.rs`) | — (adapted: no StyleCell/alternating backgrounds — cell-level custom draw is not ported; no sorting; timestamps via `jiff`, Go's `time` stand-in) |
| `webview` | **ported** (`webview.rs`) | requires the `webview` feature (WebView2/WebKitGTK, documented in the README); Enter→Go button because xui has no key events yet, the address bar follows the navigation events instead of `Bind`, walk's IE chrome toggles are ActiveX surface xui does not carry |
| `webview_events` | blocked | walk's IE `WebBrowserEvents` surface — xui's `navigation_completed`/`navigation_failed` events cover the same ground and are exercised by `webview.rs`; the per-IE-event list has no 1:1 counterpart |

"Blocked" means the example needs an xui widget or feature that
does not exist yet; each is a candidate for the batch that
implements it. The ported examples build with everything else via
`cargo build --all-targets` (CI) and run with
`cargo run --example <name>`.

xui-native examples (no walk counterpart):

| example | what it shows |
| --- | --- |
| `timer` | `MainWindow::start_timer` — a label ticking on the UI thread, self-stop from the handler, the Stop button, and the macOS `Unsupported` gate (REVIEW.md gh-6) |
