//! Minimal pkg-config stand-in so `cargo check --target
//! x86_64-unknown-linux-gnu` can run the GTK system-deps build
//! scripts on a machine without GTK development packages. It answers
//! version/cflag/lib probes with plausible values; `cargo check`
//! never links, so the flags are never used. Lives in the gitignored
//! `.tmp/` scratch directory.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let libs: Vec<&str> = args
        .iter()
        .filter(|a| !a.starts_with('-'))
        .map(String::as_str)
        .collect();

    if args.iter().any(|a| a == "--modversion") {
        for lib in &libs {
            println!("{}", version_for(lib));
        }
    } else if args.iter().any(|a| a.starts_with("--variable")) {
        println!();
    } else if args
        .iter()
        .any(|a| a == "--cflags" || a == "--libs" || a.starts_with("--cflags") || a.starts_with("--libs"))
    {
        println!();
    }
    // --exists and friends: success with no output.
}

/// Satisfies the version ranges the *-sys crates require:
/// GTK4 wants4.x, glib/gobject/gio/gdk-pixbuf want 2.x,
/// cairo/pango/graphene want 1.x.
fn version_for(lib: &str) -> &'static str {
    if lib.contains("gdk-pixbuf") {
        "2.99.0"
    } else if lib.contains("gtk") || lib.contains("gdk-4") || lib.contains("gtk4") {
        "4.99.0"
    } else if lib.contains("cairo") || lib.contains("pango") || lib.contains("graphene") {
        "1.99.0"
    } else {
        "2.99.0"
    }
}
