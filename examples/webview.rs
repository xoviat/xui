//! Port of walk's webview example: an address bar over the
//! browser. walk binds the line edit to `wv.URL` and navigates
//! on Enter; xui has no key events and no expression binding
//! (both documented gaps), so a Go button drives navigation and
//! the address bar follows the navigation events instead of a
//! `Bind`.
//!
//! Deviations: walk's per-URL window icon through the
//! declarative `Functions` map has no counterpart (`d!` has no
//! expression engine — see the declarative docs), and walk's IE
//! chrome toggles (`ShortcutsEnabled`,
//! `NativeContextMenuEnabled`, status bar, theater mode) are
//! ActiveX surface that xui's API does not carry.
//!
//! Requires the `webview` feature: the WebView2 Runtime on
//! Windows, WebKitGTK on Linux; macOS reports Unsupported.

use xui::{
    BoxLayout, Composite, Container, LineEdit, MainWindow, Margins, PushButton, Size96, WebView,
};

const HOME: &str = "https://github.com/xoviat/xui";

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("xui WebView Example")?;
    mw.set_size(Size96::new(800, 600));
    let layout = BoxLayout::vertical();
    layout.set_margins(Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    // The address bar: current URI plus Go (walk navigates on
    // Enter — xui has no key events yet, so the button is the
    // adaptation).
    let bar = Composite::new(&mw)?;
    bar.set_layout(BoxLayout::horizontal());
    let address = LineEdit::new(&bar)?;
    let go = PushButton::new(&bar)?;
    go.set_text("Go")?;

    let view = WebView::new(&mw)?;
    view.navigate(HOME)?;
    address.set_text(HOME)?;

    // Go navigates to what the bar says.
    {
        let view = view.clone();
        let address = address.clone();
        go.on_clicked(move || {
            let _ = view.navigate(&address.text());
        });
    }

    // The bar follows the engine (walk: `Bind("wv.URL")` plus
    // `URLChanged` — xui: the navigation events read `uri()`).
    {
        let address = address.clone();
        // The completed event carries the document URI.
        view.on_navigation_completed(move |uri| {
            let _ = address.set_text(uri);
        });
    }
    {
        let address = address.clone();
        let reader = view.clone();
        // The failed event carries the error; the address bar
        // still shows the URI that was attempted.
        view.on_navigation_failed(move |_| {
            let _ = address.set_text(&reader.uri());
        });
    }

    mw.run()?;
    Ok(())
}
