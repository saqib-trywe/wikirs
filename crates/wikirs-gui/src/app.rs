//! The application around the Workbench windows (docs/spec/gui.md#application):
//! one window per Wiki, the welcome window, menus, recent Wikis, and asking
//! about unsaved edits before a window closes.

use std::path::{Path, PathBuf};

use gpui_kit::{
    component::{
        ActiveTheme as _, Root,
        button::{Button, ButtonVariants as _},
        input::{Copy, Cut, Paste, Redo, SelectAll, Undo},
        v_flex,
    },
    *,
};
use wikirs_core::{Operation as _, Wiki, config::Init, config::InitInput};

use crate::{overlay, recent::Recent, workbench, workbench::Workbench};

actions!(
    wikirs,
    [
        About,
        OpenFolder,
        NewWiki,
        CloseWindow,
        Minimize,
        Zoom,
        Hide,
        HideOthers,
        ShowAll,
        Quit
    ]
);

/// File → Open Recent.
#[derive(Clone, PartialEq, Debug, Action)]
#[action(namespace = wikirs, no_json)]
pub struct OpenRecent {
    pub root: PathBuf,
}

/// Opens the Wiki at a path ([`Wiki::open`], or isolated in tests).
pub type Opener = Box<dyn Fn(&Path) -> wikirs_core::Result<Wiki>>;

/// How the application runs.
pub struct Options {
    pub open: Opener,
    /// `recent.json`.
    pub recent_file: PathBuf,
    /// Remember the open windows and reopen them at the next launch: the app,
    /// but not `wikirs gui` on one Wiki.
    pub session: bool,
    /// Keep running with no windows, as Mac apps do.
    pub stay_open: bool,
    /// Watch the Wikis for other writers' changes.
    pub watch: bool,
}

struct WikiWindow {
    handle: AnyWindowHandle,
    root: PathBuf,
    view: WeakEntity<Workbench>,
}

struct Shell {
    options: Options,
    recent: Recent,
    windows: Vec<WikiWindow>,
    welcome: Option<AnyWindowHandle>,
    /// Quitting closes the windows, but they are still the session to reopen.
    quitting: bool,
    /// A "save changes?" prompt is up; a second close or quit waits for it.
    asking: bool,
}

impl Global for Shell {}

impl Shell {
    /// Re-reads the file first, so two processes keep each other's Wikis.
    fn remember(&mut self, opened: Option<&Path>) {
        let mut recent = Recent::load(&self.options.recent_file);
        if let Some(root) = opened {
            recent.opened(root);
        }
        if self.options.session {
            recent.windows = self.windows.iter().map(|w| w.root.clone()).collect();
        }
        if let Err(err) = recent.save(&self.options.recent_file) {
            eprintln!("warning: could not save recent Wikis: {err}");
        }
        self.recent = recent;
    }
}

/// Installs keys, menus and lifecycle handlers. Call once, before any window.
pub fn init(options: Options, cx: &mut App) {
    crate::bind_keys(cx);
    cx.bind_keys([
        KeyBinding::new("secondary-o", OpenFolder, None),
        KeyBinding::new("secondary-shift-n", NewWiki, None),
        KeyBinding::new("secondary-w", CloseWindow, None),
        KeyBinding::new("secondary-q", Quit, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-m", Minimize, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-h", Hide, None),
        #[cfg(target_os = "macos")]
        KeyBinding::new("cmd-alt-h", HideOthers, None),
    ]);
    cx.set_quit_mode(if options.stay_open {
        QuitMode::Explicit
    } else {
        QuitMode::LastWindowClosed
    });
    let recent = Recent::load(&options.recent_file);
    cx.set_global(Shell {
        options,
        recent,
        windows: Vec::new(),
        welcome: None,
        quitting: false,
        asking: false,
    });

    cx.on_action(|_: &About, cx| about(cx));
    cx.on_action(|_: &OpenFolder, cx| open_folder(cx));
    cx.on_action(|_: &NewWiki, cx| new_wiki(cx));
    cx.on_action(|action: &OpenRecent, cx| {
        let root = action.root.clone();
        cx.defer(move |cx| open_or_explain(&root, cx));
    });
    cx.on_action(|_: &CloseWindow, cx| with_active(cx, close));
    cx.on_action(|_: &Minimize, cx| {
        with_active(cx, |handle, cx| {
            let _ = handle.update(cx, |_, window, _| window.minimize_window());
        });
    });
    cx.on_action(|_: &Zoom, cx| {
        with_active(cx, |handle, cx| {
            let _ = handle.update(cx, |_, window, _| window.zoom_window());
        });
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    cx.on_action(|_: &Quit, cx| cx.defer(quit));

    cx.on_window_closed(|cx, id| {
        let shell = cx.global_mut::<Shell>();
        if shell.welcome.is_some_and(|w| w.window_id() == id) {
            shell.welcome = None;
        }
        let before = shell.windows.len();
        shell.windows.retain(|w| w.handle.window_id() != id);
        // Closing the last window quits where the app doesn't stay open: that
        // window is still the session.
        let ending = shell.quitting || (shell.windows.is_empty() && !shell.options.stay_open);
        if shell.windows.len() != before && !ending {
            shell.remember(None);
        }
    })
    .detach();
    // Quit from the Dock or at logout, which doesn't come through `Quit`.
    cx.on_app_quit(|cx| {
        cx.global_mut::<Shell>().quitting = true;
        async {}
    })
    .detach();
    set_menus(cx);
}

/// The app's first windows: the last session's, else `default`, else welcome.
pub fn launch(default: Option<&Path>, cx: &mut App) {
    let last = std::mem::take(&mut cx.global_mut::<Shell>().recent.windows);
    let mut errors = Vec::new();
    for root in &last {
        if let Err(err) = open_wiki(root, None, cx) {
            errors.push(err);
        }
    }
    if cx.global::<Shell>().windows.is_empty()
        && let Some(root) = default
        && let Err(err) = open_wiki(root, None, cx)
    {
        errors.push(err);
    }
    if cx.global::<Shell>().windows.is_empty() {
        show_welcome((!errors.is_empty()).then(|| errors.join("\n")), cx);
    }
}

/// Shows the welcome window if there is no window at all (a click on the Dock
/// icon).
pub fn reopen(cx: &mut App) {
    if cx.windows().is_empty() {
        show_welcome(None, cx);
    }
}

/// Opens the Wiki at `root` in its own window, or brings its window forward.
pub fn open_wiki(root: &Path, page: Option<&str>, cx: &mut App) -> Result<(), String> {
    let wiki = (cx.global::<Shell>().options.open)(root).map_err(|e| e.to_string())?;
    show_wiki(wiki, page, cx)
}

/// Like [`open_wiki`], with the Wiki already open.
pub fn show_wiki(wiki: Wiki, page: Option<&str>, cx: &mut App) -> Result<(), String> {
    let root = wiki.root().to_path_buf();
    let shell = cx.global::<Shell>();
    let watch = shell.options.watch;
    if let Some(open) = shell.windows.iter().find(|w| w.root == root) {
        let (handle, view) = (open.handle, open.view.clone());
        let _ = handle.update(cx, |_, window, cx| {
            window.activate_window();
            if let Some(page) = page {
                let _ = view.update(cx, |workbench, cx| workbench.open(page, window, cx));
            }
        });
    } else {
        // Each further window a little lower, so none hides another.
        #[allow(clippy::cast_precision_loss)]
        let step = px(28. * (shell.windows.len() % 8) as f32);
        let mut bounds = Bounds::centered(None, size(px(1400.), px(900.)), cx);
        bounds.origin += point(step, step);
        let mut opened = None;
        let handle = cx
            .open_window(
                window_options(bounds, format!("wikirs · {}", root.display())),
                |window, cx| {
                    let view = cx.new(|cx| {
                        let mut workbench = Workbench::new(wiki, watch, window, cx);
                        if let Some(page) = page {
                            workbench.open(page, window, cx);
                        }
                        workbench
                    });
                    opened = Some(view.downgrade());
                    window.on_window_should_close(cx, |window, cx| {
                        let handle = window.window_handle();
                        // Asks first; `close` removes the window itself.
                        cx.defer(move |cx| close(handle, cx));
                        false
                    });
                    cx.new(|cx| Root::new(view, window, cx))
                },
            )
            .map_err(|e| format!("could not open a window: {e}"))?;
        if let Some(view) = opened {
            cx.global_mut::<Shell>().windows.push(WikiWindow {
                handle: handle.into(),
                root: root.clone(),
                view,
            });
        }
    }
    cx.global_mut::<Shell>().remember(Some(&root));
    set_menus(cx);
    if let Some(welcome) = cx.global_mut::<Shell>().welcome.take() {
        let _ = welcome.update(cx, |_, window, _| window.remove_window());
    }
    Ok(())
}

/// Opens a Wiki, showing why not in the welcome window.
fn open_or_explain(root: &Path, cx: &mut App) {
    if let Err(err) = open_wiki(root, None, cx) {
        show_welcome(Some(err), cx);
    }
}

/// File → Open Folder…: any folder can be opened as a Wiki.
fn open_folder(cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: Some("Open".into()),
    });
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(paths))) = picked.await {
            cx.update(|cx| {
                for root in paths {
                    open_or_explain(&root, cx);
                }
            });
        }
    })
    .detach();
}

/// File → New Wiki…: names a new folder, then runs `init` in it.
fn new_wiki(cx: &mut App) {
    let home = std::env::home_dir().unwrap_or_default();
    let picked = cx.prompt_for_new_path(&home, Some("Notes"));
    cx.spawn(async move |cx| {
        if let Ok(Ok(Some(root))) = picked.await {
            cx.update(|cx| {
                if let Err(err) = create_wiki(&root, cx) {
                    show_welcome(Some(err), cx);
                }
            });
        }
    })
    .detach();
}

fn create_wiki(root: &Path, cx: &mut App) -> Result<(), String> {
    std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
    let wiki = (cx.global::<Shell>().options.open)(root).map_err(|e| e.to_string())?;
    // An existing Wiki is just opened.
    if !root.join(".wikirs").join("config.toml").exists() {
        Init::run(&wiki, InitInput { dry_run: false }).map_err(|e| e.to_string())?;
    }
    show_wiki(wiki, None, cx)
}

// ------------------------------------------------------------------- closing

/// Runs `f` on the active window once the current action is done with it.
fn with_active(cx: &mut App, f: impl FnOnce(AnyWindowHandle, &mut App) + 'static) {
    cx.defer(move |cx| {
        if let Some(handle) = cx.active_window() {
            f(handle, cx);
        }
    });
}

/// Closes a window, asking first if its Page has unsaved edits.
fn close(handle: AnyWindowHandle, cx: &mut App) {
    if std::mem::replace(&mut cx.global_mut::<Shell>().asking, true) {
        return;
    }
    cx.spawn(async move |cx| {
        let sure = may_close(handle, cx).await;
        cx.update(|cx| {
            cx.global_mut::<Shell>().asking = false;
            if sure {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        });
    })
    .detach();
}

/// Asks about each window's unsaved edits, then quits unless one is cancelled.
fn quit(cx: &mut App) {
    let shell = cx.global_mut::<Shell>();
    if std::mem::replace(&mut shell.asking, true) {
        return;
    }
    let handles: Vec<_> = shell.windows.iter().map(|w| w.handle).collect();
    cx.spawn(async move |cx| {
        for handle in handles {
            if !may_close(handle, cx).await {
                cx.update(|cx| cx.global_mut::<Shell>().asking = false);
                return;
            }
        }
        cx.update(|cx| {
            let shell = cx.global_mut::<Shell>();
            shell.asking = false;
            shell.quitting = true;
            cx.quit();
        });
    })
    .detach();
}

/// Whether the window can go: nothing unsaved, or saved now, or thrown away.
async fn may_close(handle: AnyWindowHandle, cx: &mut AsyncApp) -> bool {
    let answer = cx.update(|cx| {
        let shell = cx.global::<Shell>();
        let view = shell.windows.iter().find(|w| w.handle == handle)?;
        let view = view.view.upgrade()?;
        let session = &view.read(cx).session;
        if !session.dirty() {
            return None;
        }
        let page = session.page.as_ref()?.path.clone();
        let answer = handle
            .update(cx, |_, window, cx| {
                window.activate_window();
                window.prompt(
                    PromptLevel::Warning,
                    &format!("Save the changes to “{page}”?"),
                    Some("They will be lost if you don't save them."),
                    &["Save", "Don't Save", "Cancel"],
                    cx,
                )
            })
            .ok()?;
        Some((view, answer))
    });
    let Some((view, answer)) = answer else {
        return true;
    };
    match answer.await {
        Ok(0) => cx.update(|cx| {
            let _ = handle.update(cx, |_, window, cx| {
                view.update(cx, |workbench, cx| workbench.save(window, cx));
            });
            // Refused (changed on disk): stay, showing why.
            !view.read(cx).session.dirty()
        }),
        Ok(1) => true,
        _ => false,
    }
}

// --------------------------------------------------------------------- menus

fn set_menus(cx: &mut App) {
    let recent: Vec<MenuItem> = existing(&cx.global::<Shell>().recent.wikis)
        .map(|root| MenuItem::action(shown(root), OpenRecent { root: root.clone() }))
        .collect();
    let no_recent = recent.is_empty();
    cx.set_menus([
        Menu::new("wikirs").items([
            MenuItem::action("About wikirs", About),
            MenuItem::separator(),
            MenuItem::action("Settings…", workbench::OpenSettings),
            MenuItem::separator(),
            MenuItem::os_submenu("Services", SystemMenuType::Services),
            MenuItem::separator(),
            MenuItem::action("Hide wikirs", Hide),
            MenuItem::action("Hide Others", HideOthers),
            MenuItem::action("Show All", ShowAll),
            MenuItem::separator(),
            MenuItem::action("Quit wikirs", Quit),
        ]),
        Menu::new("File").items([
            MenuItem::action("New Wiki…", NewWiki),
            MenuItem::action("Open Folder…", OpenFolder),
            MenuItem::submenu(Menu::new("Open Recent").items(recent).disabled(no_recent)),
            MenuItem::separator(),
            MenuItem::action("Close Window", CloseWindow),
            MenuItem::action("Save", workbench::Save),
        ]),
        Menu::new("Edit").items([
            MenuItem::os_action("Undo", Undo, OsAction::Undo),
            MenuItem::os_action("Redo", Redo, OsAction::Redo),
            MenuItem::separator(),
            MenuItem::os_action("Cut", Cut, OsAction::Cut),
            MenuItem::os_action("Copy", Copy, OsAction::Copy),
            MenuItem::os_action("Paste", Paste, OsAction::Paste),
            MenuItem::os_action("Select All", SelectAll, OsAction::SelectAll),
        ]),
        Menu::new("View").items([
            MenuItem::action("Source and Preview", workbench::ToggleSource),
            MenuItem::separator(),
            MenuItem::action("Quick Open…", overlay::QuickOpen),
            MenuItem::action("Command Palette…", overlay::OpenPalette),
        ]),
        Menu::new("Window").items([
            MenuItem::action("Minimize", Minimize),
            MenuItem::action("Zoom", Zoom),
        ]),
    ]);
}

/// Recent Wikis whose folder is still there.
fn existing(wikis: &[PathBuf]) -> impl Iterator<Item = &PathBuf> {
    wikis.iter().filter(|root| root.is_dir())
}

/// A root with the home folder as `~`.
fn shown(root: &Path) -> String {
    std::env::home_dir()
        .and_then(|home| Some(format!("~/{}", root.strip_prefix(home).ok()?.display())))
        .unwrap_or_else(|| root.display().to_string())
}

// ------------------------------------------------------------- small windows

fn window_options(bounds: Bounds<Pixels>, title: String) -> WindowOptions {
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// Opens a [`Panel`] window.
fn panel(panel: Panel, title: &str, height: f32, cx: &mut App) -> Option<AnyWindowHandle> {
    let bounds = Bounds::centered(None, size(px(480.), px(height)), cx);
    let opened = cx.open_window(window_options(bounds, title.into()), |window, cx| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let view = cx.new(|_| PanelView { panel, focus });
        cx.new(|cx| Root::new(view, window, cx))
    });
    match opened {
        Ok(handle) => Some(handle.into()),
        Err(err) => {
            eprintln!("error: could not open a window: {err}");
            None
        }
    }
}

/// The welcome window, replacing one that is already up.
fn show_welcome(error: Option<String>, cx: &mut App) {
    if let Some(old) = cx.global_mut::<Shell>().welcome.take() {
        let _ = old.update(cx, |_, window, _| window.remove_window());
    }
    let recent = existing(&cx.global::<Shell>().recent.wikis)
        .cloned()
        .collect();
    let handle = panel(
        Panel::Welcome { recent, error },
        "Welcome to wikirs",
        520.,
        cx,
    );
    cx.global_mut::<Shell>().welcome = handle;
}

fn about(cx: &mut App) {
    cx.defer(|cx| {
        panel(Panel::About, "About wikirs", 200., cx);
    });
}

enum Panel {
    Welcome {
        recent: Vec<PathBuf>,
        error: Option<String>,
    },
    About,
}

struct PanelView {
    panel: Panel,
    /// Something focused, so the menus' actions have somewhere to start.
    focus: FocusHandle,
}

impl Render for PanelView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let body = v_flex()
            .id("panel")
            .track_focus(&self.focus)
            .size_full()
            .overflow_y_scroll()
            .p_6()
            .gap_3()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .child(div().text_2xl().child("wikirs"));
        match &self.panel {
            Panel::About => body
                .child(concat!("Version ", env!("CARGO_PKG_VERSION")))
                .child(
                    div()
                        .text_color(muted)
                        .child("A local, markdown-native wiki. GPL-3.0-or-later."),
                ),
            Panel::Welcome { recent, error } => body
                .children(error.as_ref().map(|error| {
                    div()
                        .text_color(cx.theme().danger)
                        .child(SharedString::from(error.clone()))
                }))
                .child(
                    Button::new("open-folder")
                        .primary()
                        .label("Open Folder…")
                        .on_click(|_, _, cx| open_folder(cx)),
                )
                .child(
                    Button::new("new-wiki")
                        .label("New Wiki…")
                        .on_click(|_, _, cx| new_wiki(cx)),
                )
                .children((!recent.is_empty()).then(|| {
                    div()
                        .pt_3()
                        .text_sm()
                        .text_color(muted)
                        .child("Recent Wikis")
                }))
                .children(recent.iter().enumerate().map(|(i, root)| {
                    let label = shown(root);
                    let root = root.clone();
                    Button::new(("recent", i))
                        .ghost()
                        .label(label)
                        .on_click(move |_, _, cx| {
                            let root = root.clone();
                            cx.defer(move |cx| open_or_explain(&root, cx));
                        })
                })),
        }
    }
}
