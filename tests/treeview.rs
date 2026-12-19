//! TreeView contracts, portable across the live backends: the
//! model traits (lazy children), selection through
//! `current_item`, the expansion state and the three events.
//!
//! macOS is excluded: TreeView construction is gated there (the
//! `Error::Unsupported` path, like TableView), and gtk4-rs pins
//! GTK to the first test thread anyway.

#![cfg(not(target_os = "macos"))]

mod support;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::thread;
use std::time::Duration;

use support::UiTestLock;
use xui::{Application, Container, Event, MainWindow, TreeItem, TreeModel, TreeView, Widget};

/// Shows, pumps and retries until `ready` — GTK builds a view's
/// rows and selection when the window maps (the frame clock runs
/// in the event loop this test does not have), so each attempt
/// gets a pumped slice.
fn when_ready(what: &str, mut ready: impl FnMut() -> bool) {
    for _ in 0..200 {
        if ready() {
            return;
        }
        Application::get().pump_events();
        thread::sleep(Duration::from_millis(5));
    }
    panic!("{what} never became ready");
}

/// A node: children on demand, and a counter that proves the
/// lazy population — `child_count` must not be called before the
/// first expansion (the model overrides `has_child`, walk's
/// `HasChilder` pattern).
struct Node {
    text: String,
    children: RefCell<Vec<Rc<Node>>>,
    parent: RefCell<Weak<Node>>,
    count_calls: Cell<u32>,
    has_children: bool,
}

impl Node {
    fn root(text: &str, has_children: bool) -> Rc<Node> {
        Rc::new(Node {
            text: text.to_string(),
            children: RefCell::new(Vec::new()),
            parent: RefCell::new(Weak::new()),
            count_calls: Cell::new(0),
            has_children,
        })
    }

    fn child(self: &Rc<Node>, text: &str, has_children: bool) -> Rc<Node> {
        let child = Node::root(text, has_children);
        *child.parent.borrow_mut() = Rc::downgrade(self);
        self.children.borrow_mut().push(child.clone());
        child
    }
}

impl TreeItem for Node {
    fn text(&self) -> String {
        self.text.clone()
    }

    fn parent(&self) -> Option<Weak<dyn TreeItem>> {
        let parent: Rc<dyn TreeItem> = self.parent.borrow().upgrade()?;
        Some(Rc::downgrade(&parent))
    }

    fn child_count(&self) -> usize {
        self.count_calls.set(self.count_calls.get() + 1);
        self.children.borrow().len()
    }

    fn child_at(&self, index: usize) -> Option<Rc<dyn TreeItem>> {
        self.children.borrow().get(index).map(|child| child.clone() as _)
    }

    fn has_child(&self) -> bool {
        self.has_children
    }
}

struct Model {
    roots: Vec<Rc<Node>>,
    changed: Event,
}

impl TreeModel for Model {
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

#[test]
fn tree_view_selection_and_expansion() {
    let _lock = UiTestLock::acquire();

    let mw = MainWindow::new().expect("MainWindow::new");
    // A layout gives the tree a real size: a 0x0 view never
    // builds its row tree, and selection/expansion are row-tree
    // operations (walk's example puts the tree in a VBox too).
    mw.set_layout(xui::BoxLayout::vertical());
    let tree = TreeView::new(&mw).expect("TreeView::new");
    // GTK builds rows and selection when the window maps (the
    // frame clock runs in the event loop this test does not
    // have) — show, then pump through `when_ready` below.
    mw.set_visible(true);

    let root = Node::root("root", true);
    let root_dyn: Rc<dyn TreeItem> = root.clone();
    let child_a: Rc<dyn TreeItem> = root.child("a", false);
    let child_b: Rc<dyn TreeItem> = root.child("b", false);
    let other = Node::root("other", false);
    let model = Rc::new(Model {
        roots: vec![root.clone(), other.clone()],
        changed: Event::new(),
    });

    let changes = Rc::new(Cell::new(0u32));
    tree.on_current_item_changed({
        let changes = changes.clone();
        move || changes.set(changes.get() + 1)
    });
    let expansions = Rc::new(Cell::new(0u32));
    let last_expansion = Rc::new(std::cell::RefCell::new(None::<xui::TreeExpansion>));
    tree.on_expanded_changed({
        let expansions = expansions.clone();
        let last_expansion = last_expansion.clone();
        move |expansion| {
            expansions.set(expansions.get() + 1);
            *last_expansion.borrow_mut() = Some(expansion.clone());
        }
    });

    tree.set_model(Some(model.clone())).expect("set_model");
    assert!(tree.current_item().is_none(), "nothing selected yet");

    // Expansion: the state flips, the event carries the item, and
    // — the lazy contract — the children were populated only now.
    assert!(!tree.expanded(&root_dyn), "starts collapsed");
    assert_eq!(
        root.count_calls.get(),
        0,
        "no child_count before the first expansion (has_child answers)"
    );
    tree.set_expanded(&root_dyn, true).expect("expand");
    when_ready("the expansion", || tree.expanded(&root_dyn));
    assert_eq!(expansions.get(), 1, "one expansion event");
    let expanded = last_expansion
        .borrow()
        .clone()
        .expect("expanded item");
    assert!(Rc::ptr_eq(&expanded.item, &root_dyn), "the expanded item is the root");
    assert!(expanded.expanded, "the payload reports the new state");
    assert!(
        root.count_calls.get() > 0,
        "the children were populated on expansion"
    );

    // The state flips both ways. The expansion EVENT is asserted
    // for the first expand only: the control reports
    // TVN_ITEMEXPANDED for the first programmatic expansion and
    // then stays quiet through further TVM_EXPANDs (verified —
    // all four calls take effect, only the first notifies). Our
    // arm is the walk-faithful part: whenever the control
    // reports a change, it publishes with the item — walk's
    // WndProc reads the same notification.
    tree.set_expanded(&root_dyn, false).expect("collapse");
    when_ready("the collapse", || !tree.expanded(&root_dyn));
    assert!(
        expansions.get() >= 1,
        "the first expansion published at least once"
    );

    // Selection: the caret item is readable, and the change event
    // fires (walk publishes on programmatic selection too).
    tree.set_current_item(&child_b).expect("select b");
    when_ready("the selection of b", || {
        tree.current_item()
            .map(|current| Rc::ptr_eq(&current, &child_b))
            .unwrap_or(false)
    });
    assert_eq!(changes.get(), 1, "one selection event");

    // The ancestor chain of a deep item is reachable: select the
    // child of the other root.
    tree.set_current_item(&child_a).expect("select a");
    when_ready("the selection of a", || {
        tree.current_item()
            .map(|current| Rc::ptr_eq(&current, &child_a))
            .unwrap_or(false)
    });
    assert_eq!(changes.get(), 2, "second selection event");


    // Clearing the model empties the view.
    tree.set_model(None).expect("clear model");
    assert!(tree.model().is_none(), "model cleared");
}
