//! Headless tests of the application around the Workbench: which windows a
//! launch opens, the pickers, and asking about unsaved edits.

use std::path::{Path, PathBuf};

use gpui::{AnyWindowHandle, TestAppContext};
use gpui_kit::component::Root;
use wikirs_core::Wiki;
use wikirs_gui::{app, recent::Recent};

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    /// A Wiki folder with one Page, `a`.
    fn wiki(&self, name: &str) -> PathBuf {
        let root = self.dir.path().canonicalize().unwrap().join(name);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("a.md"), "# A\n").unwrap();
        root
    }

    fn recent_file(&self) -> PathBuf {
        self.dir.path().join("recent.json")
    }

    fn recent(&self) -> Recent {
        Recent::load(&self.recent_file())
    }

    fn start(&self, cx: &mut TestAppContext) {
        let base = self.dir.path().join("base");
        let options = app::Options {
            open: Box::new(move |root| Wiki::open_isolated(root, &base)),
            recent_file: self.recent_file(),
            session: true,
            stay_open: true,
            watch: false,
        };
        cx.update(|cx| {
            gpui_kit::init(cx);
            app::init(options, cx);
        });
    }
}

/// ⌘W on the only window. The test platform, unlike a real one, doesn't make
/// a new window active by itself.
fn close_window(cx: &mut TestAppContext) {
    cx.windows()[0]
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    cx.update(|cx| cx.dispatch_action(&app::CloseWindow));
    cx.run_until_parked();
}

fn launch(cx: &mut TestAppContext, default: Option<&Path>) {
    cx.update(|cx| app::launch(default, cx));
    cx.run_until_parked();
}

fn open(cx: &mut TestAppContext, root: &Path) {
    cx.update(|cx| app::open_wiki(root, None, cx)).unwrap();
    cx.run_until_parked();
}

/// Makes the open Page's buffer differ from the file.
fn edit(cx: &mut TestAppContext, window: AnyWindowHandle, text: &str) {
    let root = window.downcast::<Root>().unwrap();
    root.update(cx, |root, _, cx| {
        let view = root
            .view()
            .clone()
            .downcast::<wikirs_gui::Workbench>()
            .unwrap();
        view.update(cx, |workbench, _| {
            workbench.session.open("a");
            workbench.session.set_buffer(text.into());
            assert!(workbench.session.dirty());
        });
    })
    .unwrap();
}

#[gpui::test]
fn a_launch_reopens_the_last_session(cx: &mut TestAppContext) {
    let fx = Fixture::new();
    let (one, two) = (fx.wiki("one"), fx.wiki("two"));
    Recent {
        wikis: vec![],
        windows: vec![one.clone(), fx.dir.path().join("gone"), two.clone()],
    }
    .save(&fx.recent_file())
    .unwrap();
    fx.start(cx);
    launch(cx, None);
    assert_eq!(cx.windows().len(), 2, "a missing folder is skipped");
    assert_eq!(fx.recent().windows, [one.clone(), two.clone()]);
    assert_eq!(fx.recent().wikis, [two, one.clone()]);

    open(cx, &one);
    assert_eq!(cx.windows().len(), 2, "one window per Wiki");
}

#[gpui::test]
fn without_a_session_the_default_wiki_or_the_welcome_window_opens(cx: &mut TestAppContext) {
    let fx = Fixture::new();
    let one = fx.wiki("one");
    fx.start(cx);
    launch(cx, None);
    assert_eq!(cx.windows().len(), 1, "welcome");
    assert!(fx.recent().windows.is_empty());

    // Open Folder… replaces the welcome window with the Wiki's.
    cx.update(|cx| cx.dispatch_action(&app::OpenFolder));
    cx.run_until_parked();
    let picked = one.clone();
    cx.simulate_path_prompt_response(move |options| {
        assert!(options.directories && !options.files);
        Some(vec![picked])
    });
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(fx.recent().windows, std::slice::from_ref(&one));

    // Closed by hand: not reopened, but still recent. The app stays open.
    close_window(cx);
    assert!(cx.windows().is_empty());
    assert!(fx.recent().windows.is_empty());
    assert_eq!(fx.recent().wikis, std::slice::from_ref(&one));

    cx.update(app::reopen);
    assert_eq!(cx.windows().len(), 1, "the Dock icon brings up welcome");
    launch(cx, Some(&one));
    assert_eq!(fx.recent().windows, [one], "default_wiki");
}

#[gpui::test]
fn a_new_wiki_is_initialised(cx: &mut TestAppContext) {
    let fx = Fixture::new();
    let root = fx.dir.path().canonicalize().unwrap().join("fresh");
    fx.start(cx);
    launch(cx, None);
    cx.update(|cx| cx.dispatch_action(&app::NewWiki));
    cx.run_until_parked();
    let picked = root.clone();
    cx.simulate_new_path_selection(move |_| Some(picked));
    cx.run_until_parked();
    assert!(root.join(".wikirs/config.toml").is_file());
    assert_eq!(fx.recent().windows, [root]);
}

#[gpui::test]
fn closing_asks_about_unsaved_edits(cx: &mut TestAppContext) {
    let fx = Fixture::new();
    let one = fx.wiki("one");
    let file = one.join("a.md");
    fx.start(cx);
    open(cx, &one);
    let close = |cx: &mut TestAppContext, answer: &str| {
        close_window(cx);
        assert!(cx.has_pending_prompt());
        cx.simulate_prompt_answer(answer);
        cx.run_until_parked();
    };

    edit(cx, cx.windows()[0], "# Edited\n");
    close(cx, "Cancel");
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# A\n");
    close(cx, "Save");
    assert!(cx.windows().is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Edited\n");

    open(cx, &one);
    edit(cx, cx.windows()[0], "# Lost\n");
    close(cx, "Don't Save");
    assert!(cx.windows().is_empty());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Edited\n");

    // A save that's refused keeps the window, and the other writer's text.
    open(cx, &one);
    edit(cx, cx.windows()[0], "# Mine\n");
    std::fs::write(&file, "# Theirs\n").unwrap();
    close(cx, "Save");
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "# Theirs\n");
}

#[gpui::test]
fn quitting_can_be_cancelled(cx: &mut TestAppContext) {
    let fx = Fixture::new();
    let one = fx.wiki("one");
    fx.start(cx);
    open(cx, &one);
    edit(cx, cx.windows()[0], "# Edited\n");
    cx.update(|cx| cx.dispatch_action(&app::Quit));
    cx.run_until_parked();
    assert!(cx.has_pending_prompt());
    cx.simulate_prompt_answer("Cancel");
    cx.run_until_parked();
    assert_eq!(cx.windows().len(), 1);
    assert_eq!(fx.recent().windows, [one], "still the session");
}
