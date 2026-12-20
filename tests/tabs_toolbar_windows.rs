//! TabWidget and ToolBar test for the Windows backend: tabs
//! inserted into the native control, a user switch delivered as
//! `TCN_SELCHANGE` from the inner strip (walk's two-window shape),
//! and a toolbar button click that fires the shared action through
//! plain `WM_COMMAND`.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::UI::Controls::{
    NMHDR, TB_BUTTONCOUNT, TCN_SELCHANGE, TCM_GETITEMCOUNT, TCM_SETCURSEL,
};
use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
use xui::{
    Action, BoxLayout, Container, Label, MainWindow, Size96, TabWidget, ToolBar,
};

#[test]
fn tabs_and_toolbar_route_to_actions() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(400, 300));
        mw.set_layout(BoxLayout::vertical());

        let status = Label::new(&mw).expect("Label::new");
        status.set_text("idle").expect("status.set_text");

        let tool_bar = ToolBar::new(&mw).expect("ToolBar::new");
        let action = Action::new();
        action.set_text("Go");
        {
            let status = status.clone();
            action.on_triggered(move || {
                let _ = status.set_text("go!");
            });
        }
        tool_bar.add_action(&action).expect("add_action");
        // The same action in a menu: the test reads the shared id
        // from there (walk's menu/toolbar ActionRef sharing).
        let menu = xui::MenuBar::new().menu("File", xui::Menu::new().action(action.clone()));
        mw.set_menu(&menu).expect("set_menu");

        let tabs = TabWidget::new(&mw).expect("TabWidget::new");
        assert_eq!(tabs.current_index(), -1, "starts without pages");
        {
            let status = status.clone();
            let watched = tabs.clone();
            tabs.on_current_page_changed(move || {
                let _ = status.set_text(&format!("cur {}", watched.current_index()));
            });
        }
        let one = tabs.add_page("One").expect("add_page One");
        one.set_layout(BoxLayout::horizontal());
        let one_label = Label::new(&one).expect("label");
        one_label.set_text("page one").expect("set_text");
        let two = tabs.add_page("Two").expect("add_page Two");
        two.set_layout(BoxLayout::horizontal());
        let two_label = Label::new(&two).expect("label");
        two_label.set_text("page two").expect("set_text");
        assert_eq!(tabs.page_count(), 2, "page count");
        // The first added page was selected (by Win32 and/or the
        // portable add), exactly once.
        assert_eq!(tabs.current_index(), 0, "first page current");

        mw.set_title("xui tabs test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui tabs test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let status = window.wait_for_child("STATIC", Duration::from_secs(5));

    // walk's two-window shape: the inner SysTabControl32 carries
    // the tabs.
    let strip = window.wait_for_child("SysTabControl32", Duration::from_secs(5));
    let items = strip.send(TCM_GETITEMCOUNT, 0, 0);
    assert_eq!(items, 2, "tab count");

    // Native page visibility: the first added page is current —
    // its label visible, the second page's hidden (Win32 pages are
    // plain windows; the portable switch shows/hides them).
    let one_label = window
        .find_child_with_text("STATIC", "page one")
        .expect("page one label");
    let two_label = window
        .find_child_with_text("STATIC", "page two")
        .expect("page two label");
    let visible = |label: &support::Window| unsafe {
        IsWindowVisible(windows::Win32::Foundation::HWND(label.handle() as *mut _)).as_bool()
    };
    // Creation and layout can race the first frames; poll.
    let mut first_visible = false;
    let mut second_hidden = false;
    for _ in 0..30 {
        first_visible = visible(&one_label);
        second_hidden = !visible(&two_label);
        if first_visible && second_hidden {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(first_visible, "the current page never showed");
    assert!(second_hidden, "the new page stayed visible");

    // gh-1 regression: the current page's contents must be laid
    // out — they used to keep their creation (zero) bounds
    // forever because the recursion stopped at the TabWidget.
    let mut laid_out = false;
    for _ in 0..30 {
        let (_, _, w, h) = one_label.screen_bounds();
        if w > 0 && h > 0 {
            laid_out = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(laid_out, "the page's label is laid out (gh-1)");

    // A user switch: select on the strip (silent, as TCM_SETCURSEL
    // is), then the TCN_SELCHANGE it would send to its parent —
    // which lands in our wrapper's dispatch through TAB_OF.
    strip.send(TCM_SETCURSEL, 1, 0);
    // The notification goes to the strip's PARENT — walk's wrapper
    // window, derived directly (children share the wrapper's
    // class, so searching by class would be ambiguous).
    let parent = unsafe {
        windows::Win32::UI::WindowsAndMessaging::GetParent(
            windows::Win32::Foundation::HWND(strip.handle() as *mut _),
        )
    }
    .expect("GetParent of the tab strip");
    let notification = NMHDR {
        hwndFrom: windows::Win32::Foundation::HWND(strip.handle() as *mut _),
        idFrom: 0,
        code: TCN_SELCHANGE,
    };
    unsafe {
        let _ = windows::Win32::UI::WindowsAndMessaging::SendMessageW(
            parent,
            windows::Win32::UI::WindowsAndMessaging::WM_NOTIFY,
            Some(windows::Win32::Foundation::WPARAM(0)),
            Some(windows::Win32::Foundation::LPARAM(
                &notification as *const NMHDR as isize,
            )),
        );
    };
    assert_eq!(status.text(), "cur 1", "user switch event");
    let mut swapped = false;
    for _ in 0..30 {
        if !visible(&one_label) && visible(&two_label) {
            swapped = true;
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(swapped, "the switch did not flip the pages natively");

    // A toolbar click: the action's command id comes from the
    // menu that shares it (walk's ActionRef), and the WM_COMMAND
    // a toolbar click produces delivers it — the toolbar's
    // buttons use command ids, so the menu path fires it.
    let tool_bar = window
        .wait_for_child("ToolbarWindow32", Duration::from_secs(5));
    let buttons = tool_bar.send(TB_BUTTONCOUNT, 0, 0);
    assert_eq!(buttons, 1, "toolbar buttons");
    let command = window
        .menu_item_id("Go")
        .expect("the Go action in the menu");
    window.send(
        windows::Win32::UI::WindowsAndMessaging::WM_COMMAND,
        command as usize, // id in the low word, notification 0
        0,
    );
    assert_eq!(status.text(), "go!", "toolbar/action click fired");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
