//! hotkey test for the Windows backend: registration, a
//! delivered `WM_HOTKEY`, the duplicate refusal, and
//! unregistering — all without anyone pressing a key: the test
//! posts the message Windows would.

#![cfg(target_os = "windows")]

mod support;

use std::cell::Cell;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use support::UiTestLock;
use xui::{Application, GlobalHotkey, MainWindow, Modifiers, Size96};

/// F24: no keyboard sends it, so the combination is free on
/// every machine.
const VK_F24: u16 = 0x7B;
const VK_F23: u16 = 0x7A;

#[test]
fn global_hotkey_registers_fires_and_unregisters() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_title("xui hotkey owner").expect("set_title");

        let fired = Rc::new(Cell::new(0u32));
        let hotkey = match GlobalHotkey::new(&mw, Modifiers::CONTROL | Modifiers::ALT, VK_F24) {
            Ok(hotkey) => hotkey,
            // Env-blocked: some sessions refuse RegisterHotKey
            // outright (ERROR_ACCESS_DENIED, no policy set) —
            // same note-and-skip the tray tests use; machines
            // that allow hotkeys run the whole test.
            Err(error) if error.to_string().contains("Access is denied") => {
                eprintln!("note: hotkey registration blocked in this session, skipping: {error}");
                return;
            }
            Err(error) => panic!("register: {error}"),
        };
        assert_eq!(hotkey.id(), 1, "the first id of a window is 1");
        assert!(!hotkey.repeat(), "repeat defaults to off");
        hotkey.on_activated({
            let fired = fired.clone();
            move || fired.set(fired.get() + 1)
        });

        let window = support::Window::wait_for_title("xui hotkey owner", Duration::from_secs(5));

        // Deliver WM_HOTKEY exactly as Windows would: id in
        // wParam, to the owner window.
        window.send(0x0312, hotkey.id() as usize, 0);
        let deadline = Instant::now() + Duration::from_secs(5);
        while fired.get() == 0 && Instant::now() < deadline {
            Application::get().pump_events();
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(fired.get(), 1, "the handler ran once");

        // A second registration of the same combination fails:
        // Windows keeps one per session, by this or another
        // program (walk wraps ErrHotkeyAlreadyRegistered).
        let duplicate = GlobalHotkey::new(&mw, Modifiers::CONTROL | Modifiers::ALT, VK_F24);
        match duplicate {
            Err(error) => assert!(
                error.to_string().contains("already registered"),
                "the refusal names the conflict: {error}"
            ),
            Ok(_) => panic!("the same combination must not register twice"),
        }

        // Dispose stops delivery and is idempotent.
        hotkey.dispose();
        hotkey.dispose();
        window.send(0x0312, hotkey.id() as usize, 0);
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            Application::get().pump_events();
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(fired.get(), 1, "a disposed hotkey publishes nothing");

        // A second hotkey of the same window takes the
        // smallest free id — with the first disposed that is
        // 1 again (walk's allocation reuses freed ids) — and
        // dropping the window with it live unregisters without
        // panicking (forget_window's path).
        let second = GlobalHotkey::new(&mw, Modifiers::CONTROL | Modifiers::ALT, VK_F23)
            .expect("second register");
        assert_eq!(second.id(), 1, "the freed id is reused");
        drop(mw);
        for _ in 0..5 {
            Application::get().pump_events();
            thread::sleep(Duration::from_millis(10));
        }
        drop(second);
    });

    app.join().expect("application thread panicked");
}
