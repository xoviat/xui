//! DropFiles test for the Windows backend: a fabricated HDROP
//! delivered as WM_DROPFILES — the real arrival path — publishes
//! the paths and the handler joins them into the edit, as in
//! walk's example.

#![cfg(target_os = "windows")]

mod support;

use std::thread;
use std::time::Duration;

use support::UiTestLock;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
};
use windows::Win32::UI::WindowsAndMessaging::WM_DROPFILES;
use xui::{BoxLayout, Container, MainWindow, Size96, TextEdit};

#[test]
fn dropped_files_reach_the_handler() {
    // One UI test at a time, across threads and processes.
    let _lock = UiTestLock::acquire();

    let app = thread::spawn(move || {
        let mw = MainWindow::new().expect("MainWindow::new");
        mw.set_size(Size96::new(320, 240));
        mw.set_layout(BoxLayout::vertical());

        let edit = TextEdit::new(&mw).expect("TextEdit::new");
        edit.set_read_only(true).expect("set_read_only");
        edit
            .set_text("Drop files here, from windows explorer...")
            .expect("set_text");

        // walk: OnDropFiles: func(files []string) { SetText(join) }
        {
            let window = mw.clone();
            let edit = edit.clone();
            mw.on_drop_files(move || {
                let files = window.current_drop_files();
                let text = files
                    .iter()
                    .map(|file| file.display().to_string())
                    .collect::<Vec<_>>()
                    .join("\r\n");
                let _ = edit.set_text(&text);
            });
        }

        mw.set_title("xui dropfiles test").expect("set_title");
        mw.run().expect("mw.run")
    });

    let window = support::Window::wait_for_title("xui dropfiles test", Duration::from_secs(5));
    window.wait_visible(Duration::from_secs(5));
    let edit = window.wait_for_child("EDIT", Duration::from_secs(5));

    // Build an HDROP in memory: a DROPFILES header (wide string
    // list), then the double-NUL-terminated paths — exactly what
    // explorer hands the window.
    let paths = ["C:\\tmp\\alpha.txt", "C:\\tmp\\beta.log"];
    let mut bytes: Vec<u8> = Vec::new();
    bytes.extend_from_slice(&20u32.to_le_bytes()); // pFiles: header size
    bytes.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    bytes.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    bytes.extend_from_slice(&0i32.to_le_bytes()); // fNC
    bytes.extend_from_slice(&1i32.to_le_bytes()); // fWide = TRUE
    for path in paths {
        bytes.extend_from_slice(
            &path
                .encode_utf16()
                .flat_map(|unit| unit.to_le_bytes())
                .collect::<Vec<u8>>(),
        );
        bytes.extend_from_slice(&0u16.to_le_bytes()); // after each path
    }
    bytes.extend_from_slice(&0u16.to_le_bytes()); // list terminator
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes.len())
            .expect("GlobalAlloc");
        // MOVEABLE: the handle is not the data — lock to copy.
        let buffer = GlobalLock(memory) as *mut u8;
        assert!(!buffer.is_null(), "GlobalLock pointer");
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
        let _ = GlobalUnlock(memory);
        // The handler runs synchronously inside this send; the
        // library calls DragFinish, which frees the memory.
        window.send(WM_DROPFILES, memory.0 as usize, 0);
    }

    let text = edit.text();
    assert_eq!(text, paths.join("\r\n"), "the edit lists the drops");

    window.close();
    let exit = app.join().expect("application thread panicked");
    let _ = exit;
}
