//! shell test for the GTK backend: the trash move is real (the
//! file must be gone). Opening is not exercised — every
//! success path would launch a program.

#![cfg(target_os = "linux")]

use xui::move_to_recycle_bin;

#[test]
fn recycle_bin_moves_the_file() {
    // An empty list moves nothing and is not an error.
    move_to_recycle_bin::<std::path::PathBuf>(&[]).expect("empty move");

    let path = std::env::temp_dir().join(format!("xui-shell-bin-{}", std::process::id()));
    std::fs::write(&path, b"recycle me").expect("write temp file");
    assert!(path.exists(), "the temp file was written");
    match move_to_recycle_bin(std::slice::from_ref(&path)) {
        Ok(()) => assert!(!path.exists(), "the file was moved to the trash"),
        // Env-blocked: no writable trash directory (read-only
        // home, sandboxed session) — same note-and-skip the
        // tray tests use; CI hosts a real one.
        Err(error) if error.to_string().contains("trash directory")
            || error.to_string().contains("Read-only")
            || error.to_string().contains("Permission denied") =>
        {
            eprintln!("note: no writable trash in this environment, skipping: {error}");
            let _ = std::fs::remove_file(&path);
        }
        Err(error) => panic!("move_to_recycle_bin: {error}"),
    }
}
