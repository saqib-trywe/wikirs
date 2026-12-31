# GUI (gpui + gpui-kit)

The shape of the GUI Interface. Decided in [GUI editor and layout prototype](../../.scratch/wikirs/issues/11-gui-prototype.md), after trying three variants in a [throwaway prototype](../../.scratch/wikirs/prototypes/11-gui-layout/README.md). How the GUI consumes the registry is in [interfaces.md](interfaces.md), and its reactions to changes on disk are in [process-model.md](process-model.md#open-page-changed-on-disk-gui-and-tui).

## Layout: Workbench (prototype variant A as the base)

- **Left sidebar** has two tabs:
  - **Pages**: the page hierarchy, with Placeholders shown in muted italics.
  - **Tags**: the Tag tree with direct and inclusive counts.
- **Centre**: breadcrumb (Titles along the Page Path, plus an unsaved marker), the change-on-disk banner, then the Page.
- **Right panel**: Backlinks, outgoing Links (Broken Links marked), Outline, and Tags.
- The panels are resizable.

## Editing model

- A Page opens **rendered** (reading first, as in prototype variant B).
- **⌘E** switches to **source and preview side by side**, and ⌘E again returns to the rendered view.
- There's no live-preview hybrid and no WYSIWYG. gpui-kit's editor can't vary font size or hide markup (see the [gpui research](../../.scratch/wikirs/research/01-gpui-outside-zed.md)).
- ⌘S saves via `write_page` with `base_version`.

## Custom UI (beyond the palette)

The generated ⌘K palette reaches every Operation. These also get their own UI:

| UI | Operations |
|---|---|
| Page tree + context menu | `children`, `create_page`, `move_page`, `delete_page`, `reorder_page` |
| Rename / move dialog showing the dry-run Plan before applying | `move_page` (and `rename_tag` from the Tags tree) |
| Backlinks and Links panel | `backlinks`, `links` |
| Tags tree | `tag_tree`, `list_pages{tag}` |
| ⌘P quick open + search | `list_pages`, `search` |
| Clicking a Broken Link offers to create the Page | `resolve_link`, `create_page{path}` |
| `[[` autocomplete in the editor | `list_pages{path_prefix}` / `search` (through gpui-kit's `CompletionProvider`) |
| Outline panel | `outline` |

These also have their own screens:
- **Settings** (breadcrumb bar): every setting with its value, scope and source (`get_config`); Edit opens `set_config` prefilled.
- **Check** (breadcrumb bar): `check`'s diagnostics grouped by kind; clicking one opens its Page.
- **Attachments** (right panel): the open Page's own (`list_attachments`). Click opens the file; Add, Move and Delete open their Operation's form as a dry run.

Everything else (Index maintenance, the `watch` log…) is palette-only for now.

## Changed on disk

This is the banner from the prototype (Reload / Keep mine / Compare). In the real build, Compare is a proper side-by-side diff.

## As built

`wikirs gui [page]` (crate `wikirs-gui`, gpui-kit `=0.7.0` on gpui `=0.3.7`) drives the same open-Page `Session` as the TUI (`wikirs-ui`). ⌘ is ctrl on Linux and Windows.
- **Keys**: ⌘S saves, ⌘E toggles source and preview, ⌘K opens the palette, ⌘P quick open; Escape closes an overlay. In a form the first empty field has the focus, Enter runs it, and ⌘↩ applies a dry run's Plan.
- **Palette forms** come from `wikirs-ui`'s form model, with one row per value and records you can add to. A mutation opens as a dry run: Run shows the Plan (each splice as `-old` / `+new`), and Apply writes it. These forms are also the move/rename, delete, new-Page and rename-Tag dialogs.
- **Context menus**:
  - a Page row: New Child Page, Move / Rename, Delete, Move Up / Down;
  - a Placeholder row: Create Page, Move / Rename;
  - a Tag row: Rename Tag.
- Clicking a Tag lists its Pages (`list_pages{tag}`).
- Quick open matches path or Title, then adds full-text search hits.
- **Changed on disk**: Compare is a line diff, mine (−) against disk (+).
- **Links**:
  - Following `[[page#heading]]` scrolls to the heading.
  - A Placeholder or Broken Link shows "Create it".
  - A paragraph that is only an embedded Attachment shows the image, and clicking it opens the file.
- **Editor**: `[[` autocompletes Page Paths and Titles.
- Clicking a task's checkbox ticks it (`Session::toggle_task`): a Page with no unsaved edits saves at once, with `base_version`; otherwise the tick joins the edits.
- Watch events are taken in every 250 ms on the UI thread.

## Application

The windows around the Workbench (`app.rs`). Which Wikis open at launch is in [wiki-selection.md](wiki-selection.md#gui).

- **`wikirs.app`** (macOS) is the ordinary binary in a bundle, made by `scripts/install.sh --app`. Started from `Contents/MacOS` with no arguments, the binary runs the GUI.
- **Staying open**: the Mac app keeps running with no windows, and its Dock icon brings up the welcome window. Elsewhere, and for `wikirs gui`, closing the last window quits.
- **Menus**: wikirs, File, Edit, View and Window. ⌘O opens a folder, ⇧⌘N makes a Wiki, ⌘W closes the window, ⌘, shows Settings, ⌘Q quits.
- **Unsaved edits**: closing a window or quitting asks Save / Don't Save / Cancel. A refused save (changed on disk) keeps the window open. Quit from the Dock icon and logging out can't ask, because gpui has no hook to stop them.
- **Icon**: drawn by `assets/macos/icon.swift`.

## Rendering work the build needs

The prototype found gaps in gpui-kit 0.6.6's `TextView`, and [ADR 0007](../adr/0007-one-markdown-parse-shared-document-model.md) replaces it for Page rendering:

- **A gpui renderer for the core's document model** (see [markdown.md](markdown.md)). It reuses gpui-kit components (code highlighting, table, text) but not its markdown parser, so wikilinks, frontmatter and Link navigation all come from the core.
- Local image loading for Attachments (gpui-kit #2527: local images render blank).
- gpui / gpui-kit pinned to exact versions (weekly breaking snapshots).
