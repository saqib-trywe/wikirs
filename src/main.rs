//! `wikirs`: one binary, every Interface a subcommand (ADR 0001). Thin: resolve
//! the Wiki and dispatch.

use std::process::ExitCode;

use wikirs_cli::{ConfigCommand, Output, ServeArgs, Top, print_error};
use wikirs_core::{Command, Discovery, Error, Wiki, config_base, resolve_root};

/// Subcommands whose feature this binary was built without (`--help` marks them).
fn not_built() -> Vec<&'static str> {
    [
        ("mcp", cfg!(feature = "mcp")),
        ("serve", cfg!(feature = "http")),
        ("tui", cfg!(feature = "tui")),
        ("gui", cfg!(feature = "gui")),
    ]
    .into_iter()
    .filter(|(_, built)| !built)
    .map(|(name, _)| name)
    .collect()
}

fn open_wiki(flag: Option<&str>, discovery: Discovery, verbose: bool) -> Result<Wiki, Error> {
    let env = std::env::var("WIKIRS_WIKI").ok();
    let cwd = std::env::current_dir().map_err(|e| Error::io(None, &e))?;
    let root = resolve_root(flag, env.as_deref(), &cwd, discovery, &config_base())?;
    if verbose {
        // Which of the resolution steps (wiki-selection.md) chose it.
        let how = if flag.is_some() {
            "--wiki"
        } else if env.is_some() {
            "WIKIRS_WIKI"
        } else if matches!(discovery, Discovery::Init) {
            "the current directory"
        } else if root.join(".wikirs").is_dir()
            && cwd.starts_with(&root)
            && !matches!(discovery, Discovery::Mcp)
        {
            "the nearest folder with .wikirs/"
        } else {
            "default_wiki"
        };
        eprintln!("wiki: {} (from {how})", root.display());
    }
    Wiki::open(root)
}

/// Whether nothing says which Wiki to use (wiki-selection.md).
#[cfg(feature = "gui")]
fn no_wiki(flag: Option<&str>) -> bool {
    let env = std::env::var("WIKIRS_WIKI").ok();
    std::env::current_dir().is_ok_and(|cwd| {
        resolve_root(flag, env.as_deref(), &cwd, Discovery::Cli, &config_base()).is_err()
    })
}

/// Started from a Mac app bundle (`wikirs.app/Contents/MacOS/wikirs`) with no
/// arguments, as Finder and the Dock do: that means the GUI, not `--help`.
#[cfg(all(target_os = "macos", feature = "gui"))]
fn launched_as_app() -> bool {
    std::env::args_os().len() == 1
        && std::env::current_exe().is_ok_and(|exe| {
            exe.parent()
                .is_some_and(|dir| dir.ends_with("Contents/MacOS"))
        })
}

fn main() -> ExitCode {
    #[cfg(all(target_os = "macos", feature = "gui"))]
    if launched_as_app() {
        // The cwd means nothing here, so never walk up from it.
        let default = resolve_root(
            None,
            None,
            std::path::Path::new("/"),
            Discovery::Mcp,
            &config_base(),
        );
        wikirs_gui::run_app(default.ok(), true);
        return ExitCode::SUCCESS;
    }
    let invocation = wikirs_cli::parse(&not_built());
    let (flag, json) = (invocation.wiki.as_deref(), invocation.json);
    let verbose = invocation.verbose;
    let command = match invocation.command {
        Ok(command) => command,
        Err(err) => return print_error(&err, json),
    };
    match command {
        Top::Op(command) => {
            // `init` creates the `.wikirs/` that walking up looks for: it targets the cwd.
            let discovery = if matches!(command, Command::Init(_)) {
                Discovery::Init
            } else {
                Discovery::Cli
            };
            let output = Output {
                json,
                fail_on_diagnostics: invocation.fail_on_diagnostics,
            };
            wikirs_cli::run_operation(command, open_wiki(flag, discovery, verbose), output)
        }
        Top::Config(ConfigCommand::Adopt { from, dry_run }) => wikirs_cli::run_adopt(
            open_wiki(flag, Discovery::Cli, verbose),
            from.as_deref(),
            dry_run,
            json,
        ),
        Top::Catalogue => {
            println!(
                "{}",
                serde_json::to_string_pretty(&wikirs_core::catalogue()).unwrap_or_default()
            );
            ExitCode::SUCCESS
        }
        Top::Serve(args) => match open_wiki(flag, Discovery::Cli, verbose) {
            Err(err) => print_error(&err, json),
            Ok(wiki) => run_serve(&wiki, &args),
        },
        Top::Gui { page } => match open_wiki(flag, Discovery::Cli, verbose) {
            // Not in a Wiki and none named: the last session, or the welcome window.
            #[cfg(feature = "gui")]
            Err(_) if page.is_none() && no_wiki(flag) => {
                wikirs_gui::run_app(None, false);
                ExitCode::SUCCESS
            }
            Err(err) => print_error(&err, json),
            Ok(wiki) => run_gui(wiki, page),
        },
        Top::Tui { page } => match open_wiki(flag, Discovery::Cli, verbose) {
            Err(err) => print_error(&err, json),
            Ok(wiki) => run_tui(wiki, page.as_deref()),
        },
        // MCP clients start us with an unpredictable cwd: never walk up (wiki-selection.md).
        Top::Mcp { read_only } => match open_wiki(flag, Discovery::Mcp, verbose) {
            Err(err) => print_error(&err, json),
            Ok(wiki) => run_mcp(wiki, read_only),
        },
    }
}

#[cfg(feature = "mcp")]
fn run_mcp(wiki: Wiki, read_only: bool) -> ExitCode {
    match wikirs_mcp::run_stdio(wiki, read_only) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error[io]: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(not(feature = "mcp"))]
fn run_mcp(_wiki: Wiki, _read_only: bool) -> ExitCode {
    eprintln!("error: `mcp` is not built into this binary (rebuild with the `mcp` feature)");
    ExitCode::from(2)
}

#[cfg(feature = "gui")]
fn run_gui(wiki: Wiki, page: Option<String>) -> ExitCode {
    wikirs_gui::run(wiki, page);
    ExitCode::SUCCESS
}

#[cfg(not(feature = "gui"))]
fn run_gui(_wiki: Wiki, _page: Option<String>) -> ExitCode {
    eprintln!("error: `gui` is not built into this binary (rebuild with the `gui` feature)");
    ExitCode::from(2)
}

#[cfg(feature = "tui")]
fn run_tui(wiki: Wiki, page: Option<&str>) -> ExitCode {
    match wikirs_tui::run(wiki, page) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error[io]: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(not(feature = "tui"))]
fn run_tui(_wiki: Wiki, _page: Option<&str>) -> ExitCode {
    eprintln!("error: `tui` is not built into this binary (rebuild with the `tui` feature)");
    ExitCode::from(2)
}

#[cfg(feature = "http")]
fn run_serve(wiki: &Wiki, args: &ServeArgs) -> ExitCode {
    let outcome = if args.print_token {
        wikirs_http::token::get_or_create(wiki).map(|(token, _)| println!("{token}"))
    } else if args.rotate_token {
        wikirs_http::token::rotate(wiki).map(|token| println!("{token}"))
    } else {
        let options = wikirs_http::ServeOptions {
            bind: args.bind.clone(),
            port: args.port,
            allow_remote: args.allow_remote,
            read_only: args.read_only,
        };
        wikirs_http::serve(wiki, &options)
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(not(feature = "http"))]
fn run_serve(_wiki: &Wiki, _args: &ServeArgs) -> ExitCode {
    eprintln!("error: `serve` is not built into this binary (rebuild with the `http` feature)");
    ExitCode::from(2)
}
