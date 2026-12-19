//! The API dump: parses the crate's public API and generates the
//! README support matrix, so the matrix cannot drift from the API
//! (multiplatform.md's apidump idea — "API parity is checked by a
//! tool, not by discipline").
//!
//! ```text
//! cargo run --example apidump            # print the matrix rows
//! cargo run --example apidump -- --check  # verify the README matches
//! ```
//!
//! What is extracted:
//!
//! * **Widgets** — types with `impl Widget for X`, with their
//!   public inherent methods.
//! * **Rows** — every name re-exported from the crate root (the
//!   public API surface), so `Action`, `FileDialog` and `msg_box`
//!   get rows too.
//! * **Properties** — `set_x` methods; **events** — methods
//!   returning `Event` plus `on_x` conveniences; **other** — the
//!   remaining public methods.
//! * **Platform columns** — a widget is ✓ where the backend's
//!   `create_widget` has its `Kind::X` arm; the special rows read
//!   each backend's entry point (`set_menu`, `msg_box`,
//!   `show_file_dialog`) and report a gate when its body is only
//!   `Err(Unsupported)`.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use syn::{Expr, ImplItem, Item, ItemImpl, Visibility};

const START: &str = "<!-- apidump:start -->";
const END: &str = "<!-- apidump:end -->";

fn main() {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let api = Api::load(&manifest.join("src"));
    let rows = api.matrix_rows();

    let readme_path = manifest.join("README.md");
    // Normalize line endings: Windows runners check out with
    // autocrlf, and the rows are always LF.
    let readme = std::fs::read_to_string(&readme_path)
        .expect("read README")
        .replace("\r\n", "\n");

    if std::env::args().any(|arg| arg == "--check") {
        let generated = replace_section(&readme, &rows);
        if generated == readme {
            println!("README support matrix is up to date");
        } else {
            eprintln!("README support matrix is stale; run: cargo run --example apidump");
            std::process::exit(1);
        }
    } else {
        print!("{rows}");
    }
}

/// Replaces the marked section of the README with `rows`.
fn replace_section(readme: &str, rows: &str) -> String {
    let start = readme.find(START).expect("README lacks apidump:start");
    let end = readme.find(END).expect("README lacks apidump:end");
    let mut out = String::with_capacity(readme.len());
    out.push_str(&readme[..start + START.len()]);
    out.push('\n');
    out.push_str(rows);
    out.push_str(&readme[end..]);
    out
}

struct Api {
    /// Re-exported public names, in crate-root order.
    exports: Vec<String>,
    /// `impl Widget for X` names.
    widgets: BTreeSet<String>,
    /// Inherent public methods per type.
    methods: HashMap<String, Vec<String>>,
    /// Methods returning `Event`, per type.
    events: HashMap<String, Vec<String>>,
    /// Public free functions.
    functions: Vec<String>,
    /// `Kind::X` arms present in each backend's `create_widget`.
    created: HashMap<&'static str, BTreeSet<String>>,
    /// Entry points (`backend:function`) whose body is only
    /// `Err(Unsupported)` — the gates.
    gated: HashMap<String, bool>,
}

impl Api {
    fn load(src: &Path) -> Api {
        let mut api = Api {
            exports: Vec::new(),
            widgets: BTreeSet::new(),
            methods: HashMap::new(),
            events: HashMap::new(),
            functions: Vec::new(),
            created: HashMap::new(),
            gated: HashMap::new(),
        };

        let mut files: Vec<PathBuf> = Vec::new();
        collect_files(src, &mut files);
        for file in &files {
            let source = std::fs::read_to_string(file).expect("read source");
            let syntax = syn::parse_file(&source).unwrap_or_else(|error| {
                panic!("cannot parse {}: {error}", file.display());
            });
            let name = file.file_name().unwrap().to_string_lossy().to_string();
            let backend = match name.as_str() {
                "windows.rs" => Some("windows"),
                "linux.rs" => Some("linux"),
                "macos.rs" => Some("macos"),
                _ => None,
            };
            api.inspect(&name, backend, &syntax);
        }
        api
    }

    fn inspect(&mut self, file: &str, backend: Option<&'static str>, syntax: &syn::File) {
        for item in &syntax.items {
            match item {
                Item::Use(item_use) => {
                    if file == "lib.rs" && matches!(item_use.vis, Visibility::Public(_)) {
                        collect_exports(&item_use.tree, &mut self.exports);
                    }
                }
                Item::Impl(item_impl) => self.inspect_impl(item_impl),
                Item::Fn(item_fn) => {
                    if matches!(item_fn.vis, Visibility::Public(_)) {
                        self.functions.push(item_fn.sig.ident.to_string());
                    }
                }
                _ => {}
            }
        }

        if let Some(backend) = backend {
            for item in &syntax.items {
                if let Item::Fn(item_fn) = item {
                    let name = item_fn.sig.ident.to_string();
                    if name == "create_widget" {
                        let arms = self.created.entry(backend).or_default();
                        collect_kind_arms(&item_fn.block, arms);
                    }
                    if matches!(
                        name.as_str(),
                        "set_menu"
                            | "msg_box"
                            | "show_file_dialog"
                            | "mdi_create_client"
                            | "webview_create"
                    ) {
                        let gated = is_unsupported_only(&item_fn.block);
                        self.gated.insert(format!("{backend}:{name}"), gated);
                    }
                }
            }
        }
    }

    fn inspect_impl(&mut self, item_impl: &ItemImpl) {
        // `impl Widget for X` marks the widgets.
        if let Some((trait_path, _)) = &item_impl.trait_ {
            if trait_path.is_ident("Widget")
                && let syn::Type::Path(path) = &*item_impl.self_ty
                && let Some(last) = path.path.segments.last()
            {
                self.widgets.insert(last.ident.to_string());
            }
            return;
        }

        // Inherent impls: the public methods of a type.
        let syn::Type::Path(path) = &*item_impl.self_ty else {
            return;
        };
        let Some(last) = path.path.segments.last() else {
            return;
        };
        let mut type_name = last.ident.to_string();
        // The list and item types are documented under their
        // widget's row: they exist only as part of it (like the
        // methods a widget shares with its module).
        if matches!(type_name.as_str(), "StatusBarItem" | "StatusBarItems") {
            type_name = "StatusBar".to_string();
        }
        for item in &item_impl.items {
            let ImplItem::Fn(method) = item else {
                continue;
            };
            if !matches!(method.vis, Visibility::Public(_)) {
                continue;
            }
            let name = method.sig.ident.to_string();
            if returns_event(&method.sig.output) {
                self.events
                    .entry(type_name.clone())
                    .or_default()
                    .push(name);
            } else {
                self.methods
                    .entry(type_name.clone())
                    .or_default()
                    .push(name);
            }
        }
    }

    fn matrix_rows(&self) -> String {
        let mut out = String::new();
        out.push_str("| Widget | Properties | Events | Other | Windows | Linux | macOS |\n");
        out.push_str("| --- | --- | --- | --- | --- | --- | --- |\n");
        for name in &self.exports {
            if let Some(row) = self.row(name) {
                writeln!(
                    out,
                    "| `{}` | {} | {} | {} | {} | {} | {} |",
                    row.name,
                    list(&row.properties),
                    list(&row.events),
                    list(&row.other),
                    row.windows,
                    row.linux,
                    row.macos,
                )
                .unwrap();
            }
        }
        out
    }

    fn row(&self, name: &str) -> Option<Row> {
        // The matrix covers widgets and the dialog/menu surface —
        // pure data types (Color, ...) and geometry helpers
        // are public API but not matrix rows.
        // TabPage has no inherent methods (its API is the shared
        // Container/Widget traits), so the method-empty check below
        // would drop it; its row still carries the platform gates.
        // Sash is created by the Splitter, never constructed by
        // an application — internal, no row.
        if name == "Sash" {
            return None;
        }
        let special = matches!(
            name,
            "Action" | "Menu" | "MenuBar" | "FileDialog" | "msg_box" | "TabPage"
                | "NotifyIcon" | "ProgressIndicator" | "GradientComposite"
                | "register_window_class"
                | "MdiMainWindow"
                | "MdiChildWindow"
                | "WebView"
        );
        if !self.widgets.contains(name) && !special {
            return None;
        }

        let methods = self.methods.get(name).cloned().unwrap_or_default();
        let events = self.events.get(name).cloned().unwrap_or_default();
        let is_free_fn = self.functions.iter().any(|function| function == name);
        if methods.is_empty() && events.is_empty() && !is_free_fn && name != "TabPage" {
            return None;
        }

        let mut properties = Vec::new();
        let mut other = Vec::new();
        for method in &methods {
            if method == "new" || method == "default" {
                continue;
            }
            if let Some(property) = method.strip_prefix("set_") {
                push(&mut properties, property);
            } else if let Some(convenience) = method.strip_prefix("on_") {
                // The `on_x` convenience is folded into the event
                // list if `x()` exists; otherwise it names one.
                if !events.iter().any(|event| event == convenience) {
                    push(&mut other, method);
                }
            } else if methods
                .iter()
                .any(|setter| *setter == format!("set_{method}"))
            {
                // The getter of a property already listed by its
                // setter; not a separate API item.
            } else {
                push(&mut other, method);
            }
        }
        if is_free_fn {
            push(&mut other, name);
        }
        properties.sort();
        other.sort();

        let (windows, linux, macos) = self.platforms(name, self.widgets.contains(name));
        Some(Row {
            name: name.to_string(),
            properties,
            events,
            other,
            windows,
            linux,
            macos,
        })
    }

    fn platforms(&self, name: &str, is_widget: bool) -> (String, String, String) {
        // The MDI frame derives from MainWindow and documents
        // are MDI children — the kind-derived columns would say
        // ✓ everywhere, but the API is Unsupported off Windows.
        if matches!(name, "MdiMainWindow" | "MdiChildWindow" | "WebView") {
            let entry = if name == "WebView" {
                "webview_create"
            } else {
                "mdi_create_client"
            };
            return (
                mark(!self.is_gated("windows", entry)),
                mark(!self.is_gated("linux", entry)),
                if self.is_gated("macos", entry) {
                    format!("gated (`{entry}`)")
                } else {
                    "✓".into()
                },
            );
        }
        if is_widget {
            // A TabPage is a Composite with a title (it is created
            // under its TabWidget), so its platform columns follow
            // the composite's.
            let kind = match name {
                // A TabPage is a Composite with a title...
                // Composite subclasses: same native kind, their
                // own portable type.
                "TabPage" | "GradientComposite" => "Kind::Composite".to_string(),
                // ExternalWidget creates with the user's class
                // under Kind::External.
                "ExternalWidget" => "Kind::External".to_string(),
                // The MDI frame is a MainWindow with an MDICLIENT
                // child; documents are real MDI child windows.
                "MdiMainWindow" => "Kind::MainWindow".to_string(),
                "MdiChildWindow" => "Kind::MdiChild".to_string(),
                // HSpacer/VSpacer are one widget (walk's two
                // constructors) distinguished by orientation.
                "HSpacer" | "VSpacer" => "Kind::Spacer".to_string(),
                _ => format!("Kind::{name}"),
            };
            let windows = self
                .created
                .get("windows")
                .is_some_and(|arms| arms.contains(&kind));
            let linux = self
                .created
                .get("linux")
                .is_some_and(|arms| arms.contains(&kind));
            let macos = self
                .created
                .get("macos")
                .is_some_and(|arms| arms.contains(&kind));
            let mut columns = (
                mark(windows),
                mark(linux),
                if macos { "✓".into() } else { "gated".into() },
            );
            if name == "TabPage" && columns.2 == "✓" {
                // Created only through TabWidget::add_page, which is
                // gated where TabWidget is.
                columns.2 = "gated".into();
            }
            return columns;
        }

        // Special rows: the backends' entry points decide.
        let entry = match name {
            "Action" | "Menu" | "MenuBar" => Some("set_menu"),
            "FileDialog" => Some("show_file_dialog"),
            "msg_box" => Some("msg_box"),
            // The tray: added on every backend (the no-op side is
            // documented, not gated).
            "NotifyIcon" => Some("tray_add"),
            // Taskbar progress: attached everywhere, a no-op
            // where the platform has no taskbar API.
            "ProgressIndicator" => Some("progress_attach"),
            // MDI: the client create is Unsupported off Windows.
            "MdiMainWindow" | "MdiChildWindow" => Some("mdi_create_client"),
            // The browser: created through the feature-gated
            // engine entry (Unsupported on macOS).
            "WebView" => Some("webview_create"),
            _ => None,
        };
        let Some(entry) = entry else {
            return ("✓".into(), "✓".into(), "✓".into());
        };
        (
            mark(!self.is_gated("windows", entry)),
            mark(!self.is_gated("linux", entry)),
            if self.is_gated("macos", entry) {
                format!("gated (`{entry}`)")
            } else {
                "✓".into()
            },
        )
    }

    fn is_gated(&self, backend: &str, entry: &str) -> bool {
        self.gated
            .get(&format!("{backend}:{entry}"))
            .copied()
            .unwrap_or(false)
    }
}

struct Row {
    name: String,
    properties: Vec<String>,
    events: Vec<String>,
    other: Vec<String>,
    windows: String,
    linux: String,
    macos: String,
}

fn mark(supported: bool) -> String {
    if supported { "✓".into() } else { "gated".into() }
}

fn push(list: &mut Vec<String>, value: &str) {
    if !list.iter().any(|existing| existing == value) {
        list.push(value.to_string());
    }
}

fn list(values: &[String]) -> String {
    if values.is_empty() {
        "—".into()
    } else {
        values.join(", ")
    }
}

fn returns_event(output: &syn::ReturnType) -> bool {
    let syn::ReturnType::Type(_, ty) = output else {
        return false;
    };
    matches!(&**ty, syn::Type::Path(path) if path.path.segments.last().is_some_and(|last| matches!(last.ident.to_string().as_str(), "Event" | "PayloadEvent")))
}

/// Collects `Kind::X` patterns from every `match` in the block,
/// including matches bound by `let` (how the backends dispatch).
fn collect_kind_arms(block: &syn::Block, out: &mut BTreeSet<String>) {
    for stmt in &block.stmts {
        match stmt {
            syn::Stmt::Expr(expr, _) => collect_from_expr(expr, out),
            syn::Stmt::Local(local) => {
                if let Some(init) = &local.init {
                    collect_from_expr(&init.expr, out);
                }
            }
            _ => {}
        }
    }
}

/// One match pattern: a plain `Kind::X` path, or the alternatives
/// of an OR arm (`Kind::CustomWidget | Kind::ImageView`, how the
/// backends share an arm between the self-drawn widgets).
fn collect_pat(pattern: &syn::Pat, out: &mut BTreeSet<String>) {
    match pattern {
        syn::Pat::Path(pattern) => {
            if pattern.path.segments.len() == 2
                && pattern
                    .path
                    .segments
                    .first()
                    .is_some_and(|first| first.ident == "Kind")
            {
                out.insert(format!("Kind::{}", pattern.path.segments.last().unwrap().ident));
            }
        }
        syn::Pat::Or(or) => {
            for case in &or.cases {
                collect_pat(case, out);
            }
        }
        syn::Pat::Paren(paren) => collect_pat(&paren.pat, out),
        _ => {}
    }
}

fn collect_from_expr(expr: &Expr, out: &mut BTreeSet<String>) {
    match expr {
        // The backends bind their match in a `let`, sometimes
        // inside an `unsafe` or plain block.
        Expr::Match(expr_match) => {
            for arm in &expr_match.arms {
                collect_pat(&arm.pat, out);
            }
        }
        Expr::Unsafe(expr_unsafe) => collect_kind_arms(&expr_unsafe.block, out),
        Expr::Block(expr_block) => collect_kind_arms(&expr_block.block, out),
        Expr::Let(expr_let) => collect_from_expr(&expr_let.expr, out),
        _ => {}
    }
}

/// Whether a function's body is exactly `Err(Error::Unsupported(...))`.
fn is_unsupported_only(block: &syn::Block) -> bool {
    if block.stmts.len() != 1 {
        return false;
    }
    let syn::Stmt::Expr(expr, _) = &block.stmts[0] else {
        return false;
    };
    let Expr::Call(call) = expr else {
        return false;
    };
    matches!(&*call.func, Expr::Path(path) if path.path.is_ident("Err"))
}

fn collect_exports(tree: &syn::UseTree, out: &mut Vec<String>) {
    match tree {
        syn::UseTree::Path(path) => collect_exports(&path.tree, out),
        syn::UseTree::Name(name) => out.push(name.ident.to_string()),
        syn::UseTree::Rename(rename) => out.push(rename.rename.to_string()),
        syn::UseTree::Group(group) => {
            for item in &group.items {
                collect_exports(item, out);
            }
        }
        syn::UseTree::Glob(_) => {}
    }
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("read source dir") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            collect_files(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
}
