//! The `filebrowser` example, ported from walk's
//! `examples/filebrowser`: a directory tree beside a file table,
//! in a splitter — selecting a tree node lists the directory.
//!
//! Adaptations: walk's `WebView` preview pane is dropped (the
//! webview examples are out of scope) so the splitter holds two
//! panes; the table's `OnCurrentIndexChanged` handler went with
//! it. `walk.DriveNames()` is `xui::drive_names()`, the
//! `SortedReflectTableModelBase` is the `TableModel` trait with
//! the example formatting its own cells (timestamps via `jiff`,
//! as in the tableview example), and item images are not ported
//! yet (walk's `Image()` shows drive/folder icons — v1 lists
//! names only).

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use xui::{
    downcast, Alignment1D, BoxLayout, Container, Event, MainWindow, Size, Size96, Splitter, TableModel,
    TableView, TableViewColumn, TreeItem, TreeModel, TreeView, Widget, drive_names,
};

/// A directory node: populated on first count (walk's
/// `Directory.ChildCount` fills lazily — the tree view asks
/// when the expander appears).
struct Directory {
    name: String,
    parent: RefCell<Weak<Directory>>,
    children: RefCell<Option<Vec<Rc<Directory>>>>,
}

impl Directory {
    fn new(name: &str, parent: Option<&Rc<Directory>>) -> Rc<Directory> {
        let directory = Rc::new(Directory {
            name: name.to_string(),
            parent: RefCell::new(Weak::new()),
            children: RefCell::new(None),
        });
        if let Some(parent) = parent {
            *directory.parent.borrow_mut() = Rc::downgrade(parent);
        }
        directory
    }

    /// The full path: the name chain up to the root (walk's
    /// `Directory.Path`).
    fn path(&self) -> String {
        let mut elements = vec![self.name.clone()];
        let mut current = self.parent.borrow().upgrade();
        while let Some(parent) = current {
            elements.push(parent.name.clone());
            current = parent.parent.borrow().upgrade();
        }
        elements.reverse();
        elements
            .iter()
            .map(String::as_str)
            .collect::<std::path::PathBuf>()
            .to_string_lossy()
            .into_owned()
    }

    /// Loads the direct subdirectories once (walk's
    /// `ResetChildren`). Takes `&Rc<Self>` because the children
    /// point back at it — the trait methods reconstruct it from
    /// `&self` (safe: every `Directory` is created behind an
    /// `Rc::new`, see `as_rc`).
    fn reset_children(self: &Rc<Directory>) {
        if self.children.borrow().is_some() {
            return;
        }
        let mut entries: Vec<Rc<Directory>> = Vec::new();
        if let Ok(read) = std::fs::read_dir(self.path()) {
            for entry in read.flatten() {
                if !entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                    continue;
                }
                let name = entry.file_name().to_string_lossy().into_owned();
                if should_exclude(&name) {
                    continue;
                }
                entries.push(Directory::new(&name, Some(self)));
            }
        }
        entries.sort_by_key(|entry| entry.name.to_lowercase());
        *self.children.borrow_mut() = Some(entries);
    }

    /// A counted `Rc` for `self` from `&self` — balanced by the
    /// drop at the end of the caller (the object already lives
    /// behind an `Rc::new`; this only bumps the count for the
    /// duration of the call).
    fn as_rc(&self) -> Rc<Directory> {
        unsafe {
            Rc::increment_strong_count(self as *const Directory);
            Rc::from_raw(self as *const Directory)
        }
    }
}

impl TreeItem for Directory {
    fn text(&self) -> String {
        self.name.clone()
    }

    fn parent(&self) -> Option<Weak<dyn TreeItem>> {
        let parent: Rc<dyn TreeItem> = self.parent.borrow().upgrade()?;
        Some(Rc::downgrade(&parent))
    }

    fn child_count(&self) -> usize {
        if self.children.borrow().is_none() {
            self.as_rc().reset_children();
        }
        self.children.borrow().as_ref().map(|c| c.len()).unwrap_or(0)
    }

    fn child_at(&self, index: usize) -> Option<Rc<dyn TreeItem>> {
        if self.children.borrow().is_none() {
            self.as_rc().reset_children();
        }
        self.children
            .borrow()
            .as_ref()
            .and_then(|children| children.get(index))
            .map(|child| child.clone() as Rc<dyn TreeItem>)
    }

    fn has_child(&self) -> bool {
        // Cheap: a directory is expandable if it exists — the
        // expander may show for an empty directory (walk's
        // default asks ChildCount, which populates; this keeps
        // the tree from reading the whole filesystem up front).
        true
    }
}

/// The tree's model: the drives as roots (walk's
/// `DirectoryTreeModel` with `LazyPopulation`).
struct DirectoryTreeModel {
    roots: Vec<Rc<Directory>>,
    changed: Event,
}

impl DirectoryTreeModel {
    fn new() -> DirectoryTreeModel {
        let roots = drive_names()
            .iter()
            .filter(|drive| !matches!(drive.as_str(), "A:\\" | "B:\\"))
            .map(|drive| Directory::new(drive, None))
            .collect();
        DirectoryTreeModel {
            roots,
            changed: Event::new(),
        }
    }
}

impl TreeModel for DirectoryTreeModel {
    fn lazy_population(&self) -> bool {
        true
    }

    fn root_count(&self) -> usize {
        self.roots.len()
    }

    fn root_at(&self, index: usize) -> Option<Rc<dyn TreeItem>> {
        self.roots.get(index).map(|root| root.clone() as _)
    }

    fn items_changed(&self) -> Event {
        self.changed.clone()
    }
}

/// One file system entry (walk's `FileInfo`); the mtime is unix
/// seconds, formatted when the cell is read (the tableview
/// example's jiff shape).
struct FileInfo {
    name: String,
    size: i64,
    modified: Option<i64>,
}

/// The table's model: the current directory's entries (walk's
/// `FileInfoModel` — walk sorts them; v1 lists them as read).
struct FileInfoModel {
    dir_path: RefCell<String>,
    items: RefCell<Vec<FileInfo>>,
}

impl FileInfoModel {
    fn new() -> FileInfoModel {
        FileInfoModel {
            dir_path: RefCell::new(String::new()),
            items: RefCell::new(Vec::new()),
        }
    }

    /// Loads one directory level (walk's `SetDirPath`). The
    /// table refreshes explicitly afterwards (walk publishes a
    /// rows reset; xui's `TableModel` is pull-based).
    fn set_dir_path(&self, dir_path: &str) {
        *self.dir_path.borrow_mut() = dir_path.to_string();
        let mut items = self.items.borrow_mut();
        items.clear();
        if let Ok(read) = std::fs::read_dir(dir_path) {
            for entry in read.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if should_exclude(&name) {
                    continue;
                }
                let metadata = entry.metadata().ok();
                let is_dir = metadata
                    .as_ref()
                    .map(|m| m.is_dir())
                    .unwrap_or(false);
                let size = metadata.as_ref().map(|m| m.len() as i64).unwrap_or(0);
                let modified = metadata.as_ref().and_then(|m| {
                    let since = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
                    Some(since.as_secs() as i64)
                });
                items.push(FileInfo {
                    name,
                    size,
                    modified,
                });
                if is_dir {
                    // One level only: directories are not
                    // recursed into (walk's filepath.SkipDir).
                    continue;
                }
            }
        }
    }
}

impl TableModel for FileInfoModel {
    fn row_count(&self) -> usize {
        self.items.borrow().len()
    }

    fn cell_text(&self, row: usize, column: usize) -> String {
        let items = self.items.borrow();
        let Some(item) = items.get(row) else {
            return String::new();
        };
        match column {
            0 => item.name.clone(),
            1 => item.size.to_string(),
            // walk's Format "2006-01-02 15:04:05".
            2 => item
                .modified
                .and_then(|seconds| jiff::Timestamp::from_second(seconds).ok())
                .map(|timestamp| {
                    let zoned = timestamp.to_zoned_datetime(jiff::tz::TimeZone::system());
                    jiff::fmt::strtime::format("%Y-%m-%d %H:%M:%S", &zoned).unwrap_or_default()
                })
                .unwrap_or_default(),
            _ => String::new(),
        }
    }
}

/// The entries walk's example keeps out of the listing.
fn should_exclude(name: &str) -> bool {
    matches!(name, "System Volume Information" | "pagefile.sys" | "swapfile.sys")
}

fn main() -> xui::Result<()> {
    let mw = MainWindow::new()?;
    mw.set_title("xui File Browser Example")?;
    mw.set_min_max_size(Size::new(600, 400), Size::new(16_777_215, 16_777_215));
    mw.set_size(Size96::new(1024, 640));
    let layout = BoxLayout::horizontal();
    layout.set_margins(xui::Margins::new(0, 0, 0, 0));
    mw.set_layout(layout);

    let tree_model = Rc::new(DirectoryTreeModel::new());
    let table_model = Rc::new(FileInfoModel::new());

    // walk: HSplitter{Children: TreeView, TableView, WebView} —
    // the WebView pane is out of scope, so two panes.
    let splitter = Splitter::new(&mw)?;

    let tree = TreeView::new(&splitter)?;
    tree.set_model(Some(tree_model.clone()))?;

    let table = TableView::new(&splitter)?;
    table.add_column(TableViewColumn::new("Name").width(192))?;
    table.add_column(
        TableViewColumn::new("Size")
            .width(64)
            .alignment(Alignment1D::Far),
    )?;
    table.add_column(TableViewColumn::new("Modified").width(120))?;
    table.set_model(table_model.clone() as Rc<dyn TableModel>)?;

    // walk: SetFixed(treeView, true) — the tree keeps its size.
    splitter.set_fixed(&tree, true);

    // walk: OnCurrentItemChanged -> the table lists the
    // directory (walk also feeds the WebView URL — dropped). The
    // handler holds the tree weakly (the event lives inside it)
    // and the model/table strongly — no cycle.
    tree.on_current_item_changed({
        let weak = tree.downgrade();
        let table = table.clone();
        let table_model = table_model.clone();
        move || {
            let Some(tree) = weak.upgrade() else {
                return;
            };
            let Some(item) = tree.current_item() else {
                return;
            };
            let Some(directory) = downcast::<Directory>(&item) else {
                return;
            };
            let path = directory.path();
            table_model.set_dir_path(&path);
            let _ = table.refresh();
        }
    });

    mw.run()?;
    Ok(())
}
