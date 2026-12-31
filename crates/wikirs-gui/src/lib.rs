//! The GUI Interface (docs/spec/gui.md): gpui + gpui-kit over the core, calling
//! typed Operations in-process, with `watch` taken in on the UI thread
//! (interfaces.md#gui-and-tui).
//!
//! [`layout`] turns the core's document model into styled text with Link
//! ranges (no gpui), [`page`] draws that, and [`workbench::Workbench`] is the
//! window, driving the open-Page `Session` the TUI shares. [`app`] is the
//! application around those windows.

// gpui is written against its prelude: `use gpui_kit::*`.
#![allow(clippy::wildcard_imports)]

pub mod app;
pub mod completion;
pub mod form;
pub mod layout;
pub mod overlay;
pub mod page;
pub mod recent;
pub mod screens;
pub mod workbench;

use std::path::PathBuf;

use gpui_kit::*;
use wikirs_core::Wiki;

pub use workbench::Workbench;

/// Binds the Workbench's keys (⌘ on macOS, ctrl elsewhere): S saves, E toggles
/// source, K opens the palette, P quick open, comma the settings, Enter applies a dry run's Plan;
/// Escape closes an overlay.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("secondary-s", workbench::Save, None),
        KeyBinding::new("secondary-e", workbench::ToggleSource, None),
        KeyBinding::new("secondary-k", overlay::OpenPalette, None),
        KeyBinding::new("secondary-p", overlay::QuickOpen, None),
        KeyBinding::new("secondary-,", workbench::OpenSettings, None),
        KeyBinding::new("escape", overlay::CloseOverlay, Some("Workbench")),
        KeyBinding::new("secondary-enter", overlay::ApplyPlan, Some("Workbench")),
    ]);
}

/// `wikirs gui` on one Wiki: its window, opening `page` first if given, until
/// the last window is closed.
pub fn run(wiki: Wiki, page: Option<String>) {
    start(false, false, move |cx| {
        if let Err(err) = app::show_wiki(wiki, page.as_deref(), cx) {
            eprintln!("error: {err}");
            cx.quit();
        }
    });
}

/// The application, on no particular Wiki: the last session's windows, else
/// `default`, else the welcome window. With `stay_open` it outlives its
/// windows, as Mac apps do.
pub fn run_app(default: Option<PathBuf>, stay_open: bool) {
    start(true, stay_open, move |cx| {
        app::launch(default.as_deref(), cx);
    });
}

fn start(session: bool, stay_open: bool, first: impl FnOnce(&mut App) + 'static) {
    let application = application().with_assets(assets::Assets);
    application.on_reopen(app::reopen);
    application.run(move |cx| {
        gpui_kit::init(cx);
        app::init(
            app::Options {
                open: Box::new(|root| Wiki::open(root)),
                recent_file: wikirs_core::state_base().join("recent.json"),
                session,
                stay_open,
                watch: true,
            },
            cx,
        );
        first(cx);
        cx.activate(true);
    });
}
