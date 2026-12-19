//! Port of walk's multiplepages example (its `main.go` and
//! `multipagemainwindow.go`): a main window whose page area is
//! driven by a navigation toolbar of exclusive page actions, with
//! the window title prefixed by the current page.
//!
//! Adaptations: walk's machinery is a Go type embedding
//! `MainWindow` — xui's `MultiPageWindow` composes one. walk wraps
//! the vertical nav bar in a `ScrollView` and gives the toolbar
//! actions images; xui puts the vertical toolbar directly in the
//! window's HBox with text-only buttons (no ScrollView overflow
//! handling, and toolbar icons wait on the icon API). Pages are
//! removed and re-created per switch exactly as walk disposes and
//! re-builds them, and the title update runs inline where walk
//! publishes an event for its subscriber.

use std::cell::RefCell;
use std::rc::Rc;

use xui::{
    msg_box, Action, BoxLayout, Composite, Container, HSpacer, Label, MainWindow, Margins, Menu,
    MenuBar, MsgBoxStyle, Orientation, Size, ToolBar, Widget,
};

/// walk's `PageFactoryFunc`: builds a fresh page under the page
/// container.
type PageFactory = Box<dyn Fn(&dyn Container) -> xui::Result<Composite>>;

/// walk's `MultiPageMainWindow`: window + vertical navigation
/// toolbar + page area, one factory per page action.
struct MultiPageWindow {
    window: MainWindow,
    nav: ToolBar,
    page_container: Composite,
    state: Rc<RefCell<State>>,
}

struct State {
    factories: Vec<PageFactory>,
    titles: Vec<&'static str>,
    actions: Vec<Action>,
    current: Option<Composite>,
}

impl MultiPageWindow {
    /// walk's `NewMultiPageMainWindow` minus the config plumbing
    /// the example doesn't use (fonts, context menus, key
    /// handlers): an HBox window with the vertical nav bar on the
    /// left and the page area on the right.
    fn new(title: &str, min_size: Size) -> xui::Result<MultiPageWindow> {
        let window = MainWindow::new()?;
        window.set_title(title)?;
        window.set_min_max_size(min_size, Size::default());
        // walk: Layout: HBox{MarginsZero: true, SpacingZero: true}
        let layout = BoxLayout::horizontal();
        layout.set_margins(Margins::new(0, 0, 0, 0));
        layout.set_spacing(0)?;
        window.set_layout(layout);

        // walk's navTB: the vertical page toolbar on the left
        // (walk wraps it in a ScrollView for overflow).
        let nav = ToolBar::with_orientation(&window, Orientation::Vertical)?;
        let page_container = Composite::new(&window)?;
        let page_layout = BoxLayout::horizontal();
        page_layout.set_margins(Margins::new(0, 0, 0, 0));
        page_layout.set_spacing(0)?;
        page_container.set_layout(page_layout);

        Ok(MultiPageWindow {
            window,
            nav,
            page_container,
            state: Rc::new(RefCell::new(State {
                factories: Vec::new(),
                titles: Vec::new(),
                actions: Vec::new(),
                current: None,
            })),
        })
    }

    /// Registers a page — walk's `newPageAction`: a checkable
    /// action whose trigger becomes the current page (walk's
    /// `SetExclusive` emulated by unchecking the others in the
    /// switch). The navigation toolbar is walk's, minus its
    /// images.
    fn add_page(
        &self,
        title: &'static str,
        factory: impl Fn(&dyn Container) -> xui::Result<Composite> + 'static,
    ) -> xui::Result<()> {
        let index = self.state.borrow().titles.len();
        let action = Action::new();
        action.set_text(title);
        action.set_checkable(true);
        {
            let state = self.state.clone();
            let window = self.window.clone();
            let container = self.page_container.clone();
            action.on_triggered(move || {
                if let Err(error) = switch_page(&state, &container, &window, index) {
                    eprintln!("xui: page switch failed: {error}");
                }
            });
        }
        {
            let mut state = self.state.borrow_mut();
            state.factories.push(Box::new(factory));
            state.titles.push(title);
            state.actions.push(action.clone());
        }
        self.nav.add_action(&action)?;
        // walk selects the first page after the toolbar is built.
        if self.state.borrow().current.is_none() {
            switch_page(&self.state, &self.page_container, &self.window, 0)?;
        }
        Ok(())
    }
}

/// walk's `setCurrentAction`: drop the old page (factories
/// re-create pages per visit, as walk disposes them), build the
/// new one in the page container, sync the exclusive checks, and
/// retitle the window (walk publishes CurrentPageChanged; the
/// example's subscriber did exactly this).
fn switch_page(
    state: &Rc<RefCell<State>>,
    container: &Composite,
    window: &MainWindow,
    index: usize,
) -> xui::Result<()> {
    let mut state = state.borrow_mut();
    if let Some(previous) = state.current.take() {
        container.remove_child(&previous);
        drop(previous);
    }
    let page = (state.factories[index])(container)?;
    state.current = Some(page);
    for (position, action) in state.actions.iter().enumerate() {
        action.set_checked(position == index);
    }
    let title = state.titles[index];
    drop(state);
    window.set_title(&format!("{title} - Walk Multiple Pages Example"))?;
    Ok(())
}

/// One of walk's newFooPage/newBarPage/newBazPage factories: a
/// centered label between horizontal spacers (walk's `HBox{}` with
/// default margins).
fn new_page(parent: &dyn Container, name: &str) -> xui::Result<Composite> {
    let page = Composite::new(parent)?;
    page.set_layout(BoxLayout::horizontal());
    HSpacer::new(&page)?;
    let label = Label::new(&page)?;
    label.set_text(&format!("I'm the {name} page"))?;
    HSpacer::new(&page)?;
    Ok(page)
}

fn main() -> xui::Result<()> {
    // walk's Help menu with the About box.
    let about = Action::new();
    about.set_text("About");
    about.on_triggered(|| {
        let _ = msg_box(
            "About Walk Multiple Pages Example",
            "An example that demonstrates a main window that supports multiple pages.",
            MsgBoxStyle::ICON_INFORMATION,
        );
    });
    let menu = MenuBar::new().menu("Help", Menu::new().action(about));

    let window = MultiPageWindow::new("Walk Multiple Pages Example", Size::new(600, 400))?;
    window.window.set_menu(&menu)?;

    // walk's PageCfgs — Image skipped (toolbar icons are not ported
    // yet): the nav buttons are text-only.
    window.add_page("Foo", |parent| new_page(parent, "Foo"))?;
    window.add_page("Bar", |parent| new_page(parent, "Bar"))?;
    window.add_page("Baz", |parent| new_page(parent, "Baz"))?;

    window.window.run()?;
    Ok(())
}
