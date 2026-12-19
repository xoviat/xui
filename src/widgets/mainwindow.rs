//! The main window, port of walk's `MainWindow`/`FormBase`.

use std::rc::Rc;

use crate::core::{Container, Core, Kind, Widget};
use crate::error::Result;
use crate::geometry::{int_from_96dpi, Size, Size96};
use crate::layout::Orientation;
use crate::event::Event;
use crate::sys;

/// The application's top-level window.
///
/// ```no_run
/// # use xui::{BoxLayout, Container, MainWindow, PushButton};
/// # fn main() -> xui::Result<()> {
/// let mw = MainWindow::new()?;
/// mw.set_title("Hello")?;
/// mw.set_layout(BoxLayout::vertical());
/// let button = PushButton::new(&mw)?;
/// button.set_text("Quit")?;
/// button.on_clicked(|| {});
/// mw.run()?;
/// # Ok(())
/// # }
/// ```
#[derive(Clone)]
pub struct MainWindow(Rc<Core>);

impl MainWindow {
    /// Creates a main window. It is not shown until [`run`] is
    /// called.
    ///
    /// [`run`]: MainWindow::run
    pub fn new() -> Result<MainWindow> {
        let id = sys::create_widget(Kind::MainWindow, None, "", Orientation::Horizontal)?;
        let core = Core::new(id, Kind::MainWindow, false);
        sys::register(id, &core);
        // walk's forms accept file drops (the OnDropFiles property
        // is where the handler goes).
        sys::enable_drops(id);
        Ok(MainWindow(core))
    }

    /// Runs `f` on the window's thread — walk's
    /// `MainWindow.Synchronize`: a background thread queues the
    /// closure and wakes the window; it runs when the wakeup is
    /// processed. Safe from any thread; `f` must be `Send`.
    pub fn synchronize<F: FnOnce() + Send + 'static>(&self, f: F) {
        crate::application::synchronize(self.0.id, self.0.generation, Box::new(f));
    }

    /// Registers a handler that runs on this window's thread at
    /// every [`WakeHandle::wake`](crate::WakeHandle::wake) —
    /// the counterpart for background threads that cannot hold
    /// widget handles (`Rc` is not `Send`): queue plain data
    /// behind an `Arc`, wake, and let the handler (created here,
    /// on the UI thread) pick it up. walk's `Synchronize` shape,
    /// split so the closure is created where its captures are
    /// legal.
    pub fn on_wake<F: Fn() + 'static>(&self, f: F) {
        crate::application::add_wake_handler(self.0.id, self.0.generation, Box::new(f));
    }

    /// A `Send`/`Copy` poke for this window — keep one in a
    /// background thread instead of the window itself (walk's
    /// goroutine holds `mw` because Go allows it).
    pub fn wake_handle(&self) -> crate::WakeHandle {
        crate::WakeHandle {
            window: self.0.id,
            generation: self.0.generation,
        }
    }

    /// Published when files are dropped on the window (walk's
    /// `OnDropFiles`); read the paths from
    /// [`current_drop_files`](MainWindow::current_drop_files) in
    /// the handler — walk passes them to it directly.
    pub fn drop_files(&self) -> Event {
        self.0.drop_files.clone()
    }

    /// Convenience for [`MainWindow::drop_files`].
    pub fn on_drop_files<F: Fn() + 'static>(&self, handler: F) {
        self.0.drop_files.attach(handler);
    }

    /// The paths of the drop a `drop_files` handler is running
    /// for.
    pub fn current_drop_files(&self) -> Vec<std::path::PathBuf> {
        self.0.current_drop_files.borrow().clone()
    }

    /// Returns the window title.
    pub fn title(&self) -> String {
        sys::get_text(self.0.id)
    }

    /// Sets the window title.
    pub fn set_title(&self, title: &str) -> Result<()> {
        sys::set_title(self.0.id, title)
    }

    /// Sets the window's icon (walk's `MainWindow.Icon`), built
    /// from the icon's pixels. Windows applies it to the title
    /// bar, the taskbar and Alt-Tab; GTK4 does not let
    /// applications set window icons from pixels (the desktop
    /// picks one from the launcher entry) and macOS shows the
    /// application icon — both are no-ops, as walk's per-OS story
    /// differs there too.
    pub fn set_icon(&self, icon: &crate::Icon) {
        crate::sys::window_set_icon(self.0.id, &icon.pixels);
    }

    /// Installs the menu bar across the top of the window. Action
    /// changes after this call rebuild the bar so they show up.
    /// Not supported on macOS yet (the menu gate).
    pub fn set_menu(&self, menu: &crate::menu::MenuBar) -> Result<()> {
        crate::menu::remember_window_menu(self.0.id, menu);
        sys::set_menu(self.0.id, &menu.nodes())
    }

    /// Sets the outer size of the window, in 1/96 inch units
    /// ([`Size96`]), as in walk's `SetSize`.
    pub fn set_size(&self, size: Size96) {
        let dpi = sys::dpi(self.0.id);
        sys::set_size_pixels(self.0.id, int_from_96dpi_size(size, dpi));
    }

    /// Sets the client size of the window, in 1/96 inch units
    /// ([`Size96`]), as in walk's `SetClientSize`.
    pub fn set_client_size(&self, size: Size96) {
        let dpi = sys::dpi(self.0.id);
        let client = int_from_96dpi_size(size, dpi);
        let outer = sys::outer_size_from_client(self.0.id, client);
        sys::set_size_pixels(self.0.id, outer);
    }

    /// Shows the window and runs the message loop until the window is
    /// closed. Returns the exit code, as walk's `Form.Run`.
    pub fn run(&self) -> Result<i32> {
        // walk's FormBase.Show: persistent state is restored
        // before the window appears (the store is installed by the
        // app, as in walk — none installed, nothing happens).
        if let Some(store) = crate::settings::current() {
            if let Some(state) = store.get(&self.name()) {
                crate::settings::apply_window_state(&self.0, &state);
            }
            crate::settings::restore_widget_tree(&self.0);
        }
        sys::set_active_form(self.0.id);
        self.set_visible(true);
        sys::focus_first_tabstop(self.0.id);
        let exit_code = sys::run_message_loop()?;
        // Backstop for exits that skip WM_CLOSE (Application::exit):
        // on the close path this already ran while the window was
        // alive; here the table skips its native read and the
        // geometry falls back to the core's frame.
        crate::settings::save_window_persistence(&self.0);
        Ok(exit_code)
    }
}

fn int_from_96dpi_size(size: Size96, dpi: u32) -> Size {
    Size::new(
        int_from_96dpi(size.width, dpi),
        int_from_96dpi(size.height, dpi),
    )
}

impl crate::core::sealed::Sealed for MainWindow {}

impl Widget for MainWindow {
    fn core(&self) -> &Rc<Core> {
        &self.0
    }
}

impl Container for MainWindow {}
