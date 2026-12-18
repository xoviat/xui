# xui

A cross-platform GUI library for Rust — a port of
[walk](https://github.com/lpintes/walk), the "Windows Application
Library Kit" for Go.

xui follows the approach of walk's
[`multiplatform.md`](https://github.com/lpintes/walk/blob/master/multiplatform.md):
one public API with a separate implementation per operating system
(`windows`, `linux` and `macos` modules behind a `cfg`-selected
platform layer), native controls, and walk's own layout engine so
that forms look and behave the same everywhere.

## Status

Three backends work end to end on CI (Windows, Linux, macOS):

- **Widgets**: `MainWindow`, `Composite`, `Label`, `PushButton`,
  `LineEdit`, `TextEdit` (multiline, with compact height-for-width
  sizing), `CheckBox`, `RadioButton` (with walk's group
  semantics), `ProgressBar`, `Slider` (horizontal and vertical),
  `GroupBox` — see the [support matrix](#support-matrix) for
  properties, events and the macOS gate.
- **Layout**: walk's box layout engine ported line by line
  (margins, spacing, stretch factors, alignment, height-for-width
  branches ready for `TextEdit`), unit tested against both
  hand-derived expectations and walk's own output
  (`tests/data/walk_golden.rs`).
- **Win32**: message loop with dialog keys (Tab/Enter), per-monitor
  DPI, default font, `WM_COMMAND`/scroll routing, the application
  manifest as a real `RT_MANIFEST`, `PrintWindow` screenshots that
  work while the window is hidden.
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
  build. `examples/declarative.rs` shows the style; walk's
  reflection, string properties and binding system are
  deliberately not ported (see the module docs).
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
- **Accelerator text**: `&` marks a mnemonic (and `&&` a literal
  `&`) everywhere — Windows renders that natively, GTK stores
  mnemonics as `_` in labels, buttons, check boxes and menus
  (stripped in entries and text views), and macOS strips the marks
  (it has none). Unit tests pin the conversions.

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

| Widget | Properties | Events | Windows | Linux | macOS |
| --- | --- | --- | --- | --- | --- |
| `MainWindow` | title, size | — | ✓ | ✓ | ✓ |
| `Composite` | layout | — | ✓ | ✓ | ✓ |
| `Label` | text, alignment, always_consume_space | `text_changed` | ✓ | ✓ | ✓ |
| `PushButton` | text | `clicked` | ✓ | ✓ | ✓ |
| `LineEdit` | text, read_only | `text_changed` | ✓ | ✓ | gated |
| `TextEdit` | text, read_only, compact_height, append_text | `text_changed` | ✓ | ✓ | gated |
| `CheckBox` | text, checked | `checked_changed`, `clicked` | ✓ | ✓ | gated |
| `RadioButton` | text, checked, group | `checked_changed`, `clicked` | ✓ | ✓ | gated |
| `ProgressBar` | value, range | — | ✓ | ✓ | gated |
| `Slider` | value, range, orientation | `value_changed` | ✓ | ✓ | gated |
| `GroupBox` | title, layout inset | — | ✓ | ✓ | gated |
| `Action`, `Menu`, `MenuBar` | text, enabled, checked, checkable, visible; triggered | `triggered` | ✓ | ✓ | gated (`set_menu`) |
| `msg_box` | title, message, style bits | returns the button id | ✓ | ✓ | gated |
| `FileDialog` | title, file_path, initial_dir_path, filter, filter_index | open / open_multiple / save / browse_folder | ✓ | ✓ | gated |
| `CustomWidget` | paint callback, paint mode, invalidates_on_resize, invalidate | paint (callback, not an event) | ✓ | ✓ | gated |

"Gated" means construction returns `Error::Unsupported` on that
platform yet (walk's per-platform porting order).

### Test coverage

| Test | Windows | Linux | macOS | Covers |
| --- | --- | --- | --- | --- |
| layout/event unit tests | ✓ | ✓ | ✓ | the shared scenario table (hand-derived and against walk's golden output), event order/detach/panic containment |
| `tests/ui_windows.rs` | ✓ | — | — | a real window driven by raw messages: every widget's native notification, user-style clicks, the radio group dance and tab stops, the cross-backend scenario (one-way visibility/enablement plus events), the self-drawn widget's pixels (buffered mode, resize repaint), screenshots |
| `tests/ui_linux.rs` | — | ✓ | — | the same cross-backend scenario in the GTK loop: programmatic events exactly once and in order, hide/show round trips, recursive enablement; the self-drawn widget's callback and API (no pixel sampling on GTK). User clicks are a Windows-only stage limit |
| `tests/ui_macos.rs` | — | — | ✓ | initial text and bounds only; the cross-backend scenario needs `LineEdit`, which is still gated — stage limit. Asserts the `CustomWidget` gate still holds |
| `tests/declarative_windows.rs` | ✓ | — | — | the declarative layer natively: rollback after a failed build, typed lookup errors, every common option (visible/enabled/min/max/alignment/stretch), range/value properties, events attached after build |
| `tests/declarative_linux.rs` | — | ✓ | — | the declarative layer portably: rollback, typed lookup, visible/enabled, range/value, the post-build text event. Bounds-dependent options are covered by the Windows row; the declarative test does not run on macOS (stage limit) |
| `tests/textedit_windows.rs` | ✓ | — | — | multiline `EN_CHANGE` (the programmatic drive runs on the UI thread: `WM_SETTEXT` raises no `EN_CHANGE` for multiline edits), the `ES_READONLY` style, `WM_GETDLGCODE` wanting Enter, and compact height growing through the height-for-width path |
| `tests/textedit_linux.rs` | — | ✓ | — | the portable TextEdit contracts: exactly-once text events for set and append, read-only and compact-height round trips. The hfw growth is covered by the Windows row |
| `tests/menu_windows.rs` | ✓ | — | — | native menu commands (`WM_COMMAND`, lParam 0), grayed/checked/hidden states surviving rebuilds, the checkable toggle, submenu items, and the rebuild-on-change model |
| `tests/menu_linux.rs` | — | ✓ | — | the menu builds, installs and rebuilds through every portable change. Activation is a Windows-only stage limit (no native click driver here) |
| `tests/dialog_windows.rs` | ✓ | — | — | the modal dialogs answered through their own buttons: a message box returns the pressed id (IDNO), a cancelled file dialog returns no paths |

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
