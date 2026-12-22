//! task dialog test for the GTK backend: walk's TaskDialog is
//! Windows-only, so xui reports unavailable and Unsupported.

#![cfg(target_os = "linux")]

use xui::TaskDialog;

#[test]
fn task_dialog_is_unsupported() {
    assert!(
        !TaskDialog::available(),
        "task dialogs do not exist off Windows"
    );
    let dialog = TaskDialog {
        title: "xui task dialog".into(),
        main_instruction: "Pick one".into(),
        ..Default::default()
    };
    match dialog.show() {
        Err(error) => assert!(
            error.to_string().contains("not supported"),
            "Unsupported names the operation: {error}"
        ),
        Ok(_) => panic!("TaskDialog must be unsupported off Windows"),
    }
}
