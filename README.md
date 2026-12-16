# xui

A cross-platform GUI library for Rust — a port of
[walk](https://github.com/lpintes/walk), the "Windows Application
Library Kit" for Go.

xui follows the approach of walk's
[`multiplatform.md`](https://github.com/lpintes/walk/blob/master/multiplatform.md):
one public API with a separate implementation per operating system
(`windows` and `linux` modules behind a `cfg`-selected platform
layer), native controls, and walk's own layout engine so that forms
look and behave the same everywhere.

## Status

Early. The first stage is working:

- `MainWindow`, `Composite`, `Label`, `PushButton`
- walk's box layout engine (margins, spacing, stretch factors,
  alignment), ported line by line and unit tested
- Win32 backend: message loop, dialog keys (Tab/Enter), per-monitor
  DPI, default font, text measuring
- Linux backend: interface complete, GTK 4 implementation pending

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

## Testing

```sh
cargo test
cargo clippy --all-targets -- -D warnings
```

CI runs the build, tests and clippy with `-D warnings` on Windows and
on Linux.

## License

MIT, like the port's own code. walk is BSD-licensed; see its
repository.
