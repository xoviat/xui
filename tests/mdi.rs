//! MDI is Windows-only — everywhere else the constructor
//! reports `Error::Unsupported` (walk's multiplatform note:
//! GTK has no child windows inside a window), and the example
//! bows out with a message.

#![cfg(not(target_os = "windows"))]

mod support;

use support::UiTestLock;
use xui::{Error, MdiMainWindow};

#[test]
fn mdi_is_unsupported_off_windows() {
    let _lock = UiTestLock::acquire();

    match MdiMainWindow::new() {
        Err(Error::Unsupported(what)) => {
            assert_eq!(what, "MdiMainWindow", "names the unsupported API");
        }
        other => panic!("expected Unsupported, got {:?}", other.map(|_| "Ok")),
    }
}
