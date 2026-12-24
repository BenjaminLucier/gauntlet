//! gauntlet — a terminal trainer: the standard library you reach for every day, then data
//! structures and algorithms, built and applied. Solve them all, then race the clock.

mod core;
mod db;
mod dirs;
mod fmt;
mod memory;
mod perf;
mod problem;
mod run;
mod runner;
mod signal;
mod store;
mod toolchain;
mod tui;
mod ui;

use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::process::ExitCode;
use std::sync::Mutex;

use anyhow::{Context, Result};
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

use crate::core::Gauntlet;
use crate::dirs::{Dirs, show};
use crate::problem::{REQUIRED_FILES, SOLUTION, TEMPLATE, Workspace};
use crate::runner::{Code, Outcome, SENTINEL};
use crate::tui::theme::{self, BAD, GOOD, HEADING, paint};
use crate::ui::{UserError, is_broken_pipe, outln, render_index, render_outcome, user};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Where the data directory is, in the platform's terms.
const DATA_HOME: &str = if cfg!(windows) {
    r"%APPDATA%\gauntlet"
} else {
    "$XDG_DATA_HOME/gauntlet"
};
const LOG_HOME: &str = if cfg!(windows) {
    r"%LOCALAPPDATA%\gauntlet\gauntlet.log"
} else {
    "$XDG_STATE_HOME/gauntlet/gauntlet.log"
};

/// The help text. `dirs` fills in where things are, if it could be worked out.
fn usage(dirs: Option<&Dirs>) -> String {
    fn builtin(d: &Dirs) -> String {
        format!("built in, extracted to {}", show(&d.cache.join("content")))
    }
    let at = |f: fn(&Dirs) -> String, unknown: &str| dirs.map_or_else(|| unknown.to_string(), f);
    let data = at(|d| show(&d.data), DATA_HOME);
    let content = at(
        |d| {
            d.content_override
                .as_ref()
                .map_or_else(|| builtin(d), |c| show(c))
        },
        "built in",
    );
    let log = at(|d| show(&d.log_file()), LOG_HOME);
    format!(
        "gauntlet {VERSION} — 128 practice problems that take you from knowing Rust to being fluent in
it. Solve them all, then race the clock.

USAGE:
  gauntlet [scope]               completionist mode: work through every problem, at your
                                 own pace. scope narrows it to a section (gauntlet trees)
                                 or a problem (gauntlet three_sum); a part of one name
                                 works too (gauntlet pointers)
  gauntlet review [scope]        completionist mode over the problems up for review: those
                                 you're likely to be forgetting, the least likely to be
                                 remembered first, then those whose best solution is
                                 well off the reference solution's runtime or memory
  gauntlet run [scope]           start a timed run over scope (default: everything), e.g.
                                 gauntlet run two_pointers, or resume the run in progress
  gauntlet run --delete          abandon the run in progress and delete its files
  gauntlet run --clean [n]       delete the saved code of finished run n, or of every
                                 finished run; their times and PBs are kept
  gauntlet stats [scope]         straight to the stats
  gauntlet reset                 delete your working files, runs and every event
  gauntlet --version · --help · <command> --help

  Everything else happens inside: press ? for keys. --yes (-y) skips confirmations.
  Open your data directory in your editor: its rust-project.json gives rust-analyzer
  every working file, and clippy on save. Your code is compiled with the rustc (Rust {MIN_RUST} or later) and,
  for a review, the clippy-driver on your PATH.

PATHS AND ENVIRONMENT:
  your data    {data}
               working files, runs and progress ({DATA_HOME})
  problems     {content}
               GAUNTLET_CONTENT_DIR reads them from a directory instead, e.g. a checkout's content/
  log          {log}
               GAUNTLET_LOG=debug (or trace) logs more

MAINTAINERS (in a checkout; cargo run reads content/ and keeps its data under target/dev):
  gauntlet check [scope]    reference solution passes, template untouched, clippy-clean
  gauntlet readme           regenerate the problem index in ./README.md",
        MIN_RUST = toolchain::MIN_RUST,
    )
}

const INDEX_START: &str = "<!-- problems:start -->";
const INDEX_END: &str = "<!-- problems:end -->";

/// The command line. Its top-level `--help` is the hand-written [`usage`], which also says where
/// this machine keeps things; each command's own `--help` comes from the doc comments here.
#[derive(Parser)]
#[command(name = "gauntlet", version, styles = theme::clap_styles())]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
    /// Completionist mode over a section or problem; a part of one name works too.
    scope: Option<String>,
    /// Skip confirmations.
    #[arg(short, long, global = true)]
    yes: bool,
}

#[derive(Subcommand)]
enum Command {
    /// Completionist mode over the problems up for review: those you're likely to be forgetting, then
    /// those whose best solution is well off the reference solution's runtime or memory.
    Review {
        /// A section or problem; a part of one name works too.
        scope: Option<String>,
    },
    /// Start a timed run over a scope, or resume the run in progress.
    Run(RunArgs),
    /// Straight to the stats.
    Stats {
        /// A section or problem; a part of one name works too.
        scope: Option<String>,
    },
    /// Delete your working files, runs and every event.
    Reset,
    /// Maintainers: the reference solution passes, the template is untouched, both are
    /// clippy-clean.
    Check {
        /// A section or problem; a part of one name works too.
        scope: Option<String>,
    },
    /// Maintainers: regenerate the problem index in ./README.md.
    Readme,
    /// Print one frame of the TUI as text: `[run-]<arena|info|stats> [keys] [WxH]`. `run-…` resumes
    /// the run in progress first (and pauses it after).
    #[command(name = "__snapshot", hide = true)]
    Snapshot {
        which: Option<String>,
        #[arg(allow_hyphen_values = true)]
        keys: Option<String>,
        size: Option<String>,
    },
}

/// `gauntlet run [scope] | --delete | --clean [n]`: one of the three.
#[derive(Args)]
#[group(multiple = false)]
struct RunArgs {
    /// A section or problem (default: everything); a part of one name works too.
    scope: Option<String>,
    /// Abandon the run in progress and delete its files.
    #[arg(long)]
    delete: bool,
    /// Delete the saved code of finished run N, or of every finished run (PBs are kept).
    #[arg(long, value_name = "N")]
    #[expect(
        clippy::option_option,
        reason = "clap: absent, `--clean`, or `--clean N`"
    )]
    clean: Option<Option<u32>>,
}

fn main() -> ExitCode {
    let help = usage(Dirs::from_env().ok().as_ref());
    let matches = Cli::command().override_help(help).get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    match run(cli) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        // `gauntlet check | head`: the reader has what it wanted.
        Err(e) if is_broken_pipe(&e) => ExitCode::SUCCESS,
        // Every error is one line, the user's to fix or not; a bug's debug form also goes to the
        // log.
        Err(e) => {
            if !e.chain().any(|c| c.downcast_ref::<UserError>().is_some()) {
                tracing::error!("{e:?}");
            }
            anstream::eprintln!("{} {e:#}", paint(BAD, "error:"));
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli) -> Result<bool> {
    let dirs = Dirs::from_env()?;
    init_logging(&dirs);
    let yes = cli.yes;
    // One gauntlet at a time on a data directory, for anything that may write to it.
    let mut lock = match cli.command {
        Some(Command::Check { .. } | Command::Readme) => None,
        _ => Some(dirs::lock(&dirs.data)?),
    };

    let ok = match cli.command {
        None => tui_session(
            Gauntlet::completionist(cli.scope.as_deref())?,
            tui::Tab::Arena,
        )?,
        Some(Command::Run(args)) => run_command(args, yes)?,
        Some(Command::Review { scope }) => {
            let scope = scope.as_deref();
            review(Gauntlet::review(scope)?, scope, |g| {
                tui_session(g, tui::Tab::Arena)
            })?
        }
        Some(Command::Stats { scope }) => {
            tui_session(Gauntlet::completionist(scope.as_deref())?, tui::Tab::Stats)?
        }
        Some(Command::Reset) => reset(&dirs, yes, lock.take().expect("taken above"))?,
        Some(Command::Check { scope }) => {
            toolchain::require_rustc()?;
            toolchain::require_clippy()?;
            let ws = Workspace::discover()?;
            let idxs = match scope.as_deref() {
                None => (0..ws.problems.len()).collect(),
                Some(q) => ws.select_many(q)?,
            };
            if idxs.is_empty() {
                return Err(user(format!(
                    "no problems to check in {}",
                    show(&ws.roots.content)
                )));
            }
            check(&ws, &idxs)?
        }
        Some(Command::Readme) => write_readme_index(&dirs)?,
        Some(Command::Snapshot { which, keys, size }) => {
            let which = which.unwrap_or_default();
            let (run, which) = match which.strip_prefix("run-") {
                Some(rest) => (true, rest),
                None => (false, which.as_str()),
            };
            let tab = match which {
                "stats" => tui::Tab::Stats,
                "info" => tui::Tab::Info,
                _ => tui::Tab::Arena,
            };
            toolchain::require_rustc()?;
            let (w, h) = size
                .as_deref()
                .and_then(|s| s.split_once('x'))
                .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                .unwrap_or((120, 40));
            ui::out(format_args!(
                "{}",
                tui::snapshot(tab, w, h, keys.as_deref().unwrap_or(""), run)?
            ))?;
            true
        }
    };
    Ok(ok)
}

/// The TUI reads keys from stdin and draws on stdout.
fn require_terminal() -> Result<()> {
    if io::stdin().is_terminal() && io::stdout().is_terminal() {
        return Ok(());
    }
    Err(user(
        "the gauntlet needs a terminal: stdin and stdout can't be redirected",
    ))
}

/// Run the TUI, and stop the run clock when it exits, however it exits.
fn tui_session(mut g: Gauntlet, tab: tui::Tab) -> Result<bool> {
    require_terminal()?;
    // Otherwise every save would show the same error.
    toolchain::require_rustc()?;
    let result = tui::run(&mut g, tab);
    let quit = g.quit();
    result.and(quit).map(|()| true)
}

/// `gauntlet review [scope]`: `open` the review session, unless there's nothing to review: then say
/// so, and what review is, and succeed.
fn review(
    g: Gauntlet,
    scope: Option<&str>,
    open: impl FnOnce(Gauntlet) -> Result<bool>,
) -> Result<bool> {
    if !g.view.is_empty() {
        return open(g);
    }
    let within = match scope {
        Some(q) => format!(" in {}", g.ws.scope_title(&g.ws.resolve_scope(q)?)),
        None => String::new(),
    };
    outln!(
        "Nothing to review{within}: review brings back the problems you're likely to be forgetting, \
         and those whose best solution is well off the reference solution's runtime or memory"
    )?;
    Ok(true)
}

/// `gauntlet run [scope] | --delete | --clean [n]`
fn run_command(args: RunArgs, yes: bool) -> Result<bool> {
    let mut g = Gauntlet::load()?;
    match args {
        RunArgs { delete: true, .. } => {
            let Some(state) = &g.run else {
                outln!("No run in progress.")?;
                return Ok(false);
            };
            let (solved, total) = g.run_progress().unwrap_or_default();
            if !yes
                && !confirm(
                    &format!(
                        "Abandon run {} over {} ({solved}/{total} solved, {} on the clock)?\n\
                         Its files in {} will be deleted. It won't count for PBs; its solves\n\
                         still count as solved. [y/N] ",
                        state.run,
                        g.ws.scope_title(&state.scope),
                        fmt::clock(state.total()),
                        show(&g.ws.run_dir(state.run)),
                    ),
                    "y",
                )?
            {
                outln!("Nothing changed.")?;
                return Ok(false);
            }
            let run = g.delete_run()?;
            outln!("Run {run} deleted.")?;
            Ok(true)
        }
        RunArgs {
            clean: Some(run), ..
        } => clean_runs(&g, run, yes),
        RunArgs { scope, .. } => {
            // Before the run starts: it couldn't be shown, or tested.
            require_terminal()?;
            toolchain::require_rustc()?;
            g.start_or_resume_run(scope.as_deref())?;
            tui_session(g, tui::Tab::Arena)
        }
    }
}

/// `gauntlet run --clean [n]`: delete the files of finished run `n`, or of every finished run.
/// Never the run in progress; the log is untouched.
fn clean_runs(g: &Gauntlet, run: Option<u32>, yes: bool) -> Result<bool> {
    let runs = g.cleanable_runs(run)?;
    if runs.is_empty() {
        match run {
            Some(n) => outln!("Run {n} has no saved code.")?,
            None => outln!("No finished run has saved code.")?,
        }
        return Ok(run.is_none());
    }
    let dirs: Vec<String> = runs.iter().map(|&n| show(&g.ws.run_dir(n))).collect();
    if !yes
        && !confirm(
            &format!(
                "Delete the saved code of {} finished run(s): {}?\n\
                 Their times and PBs are kept. [y/N] ",
                runs.len(),
                dirs.join(", ")
            ),
            "y",
        )?
    {
        outln!("Nothing changed.")?;
        return Ok(false);
    }
    g.clean_runs(&runs)?;
    for dir in &dirs {
        outln!("Removed {dir}")?;
    }
    Ok(true)
}

/// Log to a file: the terminal belongs to the UI.
fn init_logging(dirs: &Dirs) {
    if fs::create_dir_all(&dirs.state).is_err() {
        return;
    }
    let Ok(file) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dirs.log_file())
    else {
        return;
    };
    let level = match std::env::var("GAUNTLET_LOG").as_deref() {
        Ok("trace") => tracing::Level::TRACE,
        Ok("debug") => tracing::Level::DEBUG,
        _ => tracing::Level::INFO,
    };
    tracing_subscriber::fmt()
        .with_writer(Mutex::new(file))
        .with_ansi(false)
        .with_max_level(level)
        .init();
}

/// Ask on stderr, so the answer never mixes with a command's result.
fn confirm(prompt: &str, expected: &str) -> io::Result<bool> {
    let mut stderr = anstream::stderr();
    write!(stderr, "{prompt}")?;
    stderr.flush()?;
    let mut answer = String::new();
    io::stdin().lock().read_line(&mut answer)?;
    Ok(answer.trim().eq_ignore_ascii_case(expected))
}

/// `gauntlet reset`: delete gauntlet's files in the data directory (see [`dirs::reset`]) and the
/// compiled tests. `lock` is this gauntlet's on it.
fn reset(dirs: &Dirs, yes: bool, lock: dirs::Lock) -> Result<bool> {
    let data = show(&dirs.data);
    if !yes
        && !confirm(
            &format!(
                "{} deletes gauntlet's files in {data}: your working files, the run in\n\
                 progress, and every solve, rating and run. Anything else there is left alone.\n\
                 This can't be undone. Type {} to confirm: ",
                paint(BAD, "Reset"),
                paint(HEADING, "reset"),
            ),
            "reset",
        )?
    {
        outln!("Nothing changed.")?;
        return Ok(false);
    }
    let removed = dirs::reset(&dirs.data, &dirs.build_dir(), lock)
        .with_context(|| format!("resetting {data}"))?;
    if removed.is_empty() {
        outln!("Nothing to reset in {data}.")?;
    } else {
        outln!("Reset {data}. Run `gauntlet` to start from the top.")?;
    }
    Ok(true)
}

/// Maintainer check: the reference solution passes, the untouched template reports "not started",
/// both are lint-clean, and nothing references outside sources.
#[expect(
    clippy::too_many_lines,
    reason = "one list of checks, read top to bottom"
)]
fn check(ws: &Workspace, idxs: &[usize]) -> io::Result<bool> {
    let mut failures: Vec<(String, String)> = Vec::new();
    for p in idxs.iter().map(|&i| &ws.problems[i]) {
        let env = ws.env();
        let mut problems_here = Vec::new();

        for file in REQUIRED_FILES {
            if !p.dir.join(file).is_file() {
                problems_here.push(format!("{file} is missing"));
            }
        }
        let tests = p.tests();
        let (solution, template) = (p.solution(), p.template());
        let solution_code = p.solution_code().unwrap_or_default();
        let template_code = p.template_code().unwrap_or_default();
        let solution_code = Code {
            file: &solution,
            source: &solution_code,
            tests: &tests,
        };
        let template_code = Code {
            file: &template,
            source: &template_code,
            tests: &tests,
        };
        if problems_here.is_empty() {
            match env.run_tests(&format!("{}-solution", p.id), &solution_code, true) {
                Ok(sol) => match &sol.outcome {
                    Outcome::Passed(_) if sol.runtime > env.timeout / 5 => {
                        problems_here.push(format!(
                            "{SOLUTION} tests are slow ({})",
                            fmt::runtime(
                                u64::try_from(sol.runtime.as_millis()).unwrap_or(u64::MAX)
                            )
                        ));
                    }
                    Outcome::Passed(_) => {}
                    other => problems_here.push(format!(
                        "{SOLUTION}:\n{}",
                        render_outcome(other, env.timeout)
                    )),
                },
                Err(e) => problems_here.push(format!("{SOLUTION}: couldn't run the tests: {e}")),
            }
            match env.run_tests(&format!("{}-template", p.id), &template_code, true) {
                Ok(tpl) if matches!(tpl.outcome, Outcome::NotStarted) => {}
                Ok(tpl) => problems_here.push(format!(
                    "{TEMPLATE} should fail every test with {SENTINEL}:\n{}",
                    render_outcome(&tpl.outcome, env.timeout)
                )),
                Err(e) => problems_here.push(format!("{TEMPLATE}: couldn't run the tests: {e}")),
            }
            // Templates are kept warning-free with `#![allow]`, so both are linted.
            for (label, code) in [(SOLUTION, &solution_code), (TEMPLATE, &template_code)] {
                match env.lint(&format!("{}-{label}-lint", p.id), code, true, true) {
                    Ok(lint) if lint.clean => {}
                    Ok(lint) => {
                        problems_here
                            .push(format!("{label} has clippy warnings:\n{}", lint.output));
                    }
                    Err(e) => problems_here.push(format!("{label}: couldn't run clippy: {e}")),
                }
            }
        }
        for file in REQUIRED_FILES {
            let text = fs::read_to_string(p.dir.join(file))
                .unwrap_or_default()
                .to_lowercase();
            if text.contains("leetcode") || text.contains("neetcode") {
                problems_here.push(format!("{file} mentions LeetCode/NeetCode"));
            }
        }
        if !ws.section_of(p).drill && p.complexity.is_empty() {
            problems_here
                .push("problem.toml needs a complexity (its section isn't a drill)".into());
        }
        let header = p.template_header();
        let first = fs::read_to_string(p.template())
            .unwrap_or_default()
            .lines()
            .next()
            .map(str::to_string);
        if p.template().is_file() && first.as_deref() != Some(header.as_str()) {
            problems_here.push(format!("{TEMPLATE} line 1 should be exactly:\n{header}"));
        }
        if p.hints.is_empty() {
            problems_here.push("problem.toml has no hints".into());
        }

        if problems_here.is_empty() {
            outln!("{}  {}", paint(GOOD, "  ok"), p.id)?;
        } else {
            outln!("{}  {}", paint(BAD, "FAIL"), p.id)?;
            failures.push((p.id.clone(), problems_here.join("\n")));
        }
    }
    for (id, msg) in &failures {
        outln!("\n{}\n{msg}", paint(HEADING, format!("── {id} ──")))?;
    }
    if failures.is_empty() {
        outln!("\n{}", paint(GOOD, "✓ All checks passed."))?;
    } else {
        outln!(
            "\n{}",
            paint(
                BAD,
                format!("✗ {} problem(s) need attention.", failures.len())
            )
        )?;
    }
    Ok(failures.is_empty())
}

/// `gauntlet readme`: rewrite the problem index in `./README.md`. Only in a checkout: the links
/// point into the content directory beside it.
fn write_readme_index(dirs: &Dirs) -> Result<bool> {
    if dirs.content_override.is_none() {
        return Err(user(
            "`gauntlet readme` updates a checkout's README.md from its content/: run it there with \
             GAUNTLET_CONTENT_DIR set (cargo run -- readme does that)",
        ));
    }
    let ws = Workspace::discover()?;
    let here = std::env::current_dir()?;
    let path = here.join("README.md");
    let text = fs::read_to_string(&path).with_context(|| format!("reading {}", path.display()))?;
    let (Some(a), Some(b)) = (text.find(INDEX_START), text.find(INDEX_END)) else {
        return Err(user(format!(
            "{} needs {INDEX_START} and {INDEX_END} markers",
            path.display()
        )));
    };
    let updated = format!(
        "{}{INDEX_START}\n\n{}\n{}",
        &text[..a],
        render_index(&ws, &here),
        &text[b..]
    );
    fs::write(&path, updated)?;
    outln!(
        "Updated the problem index in README.md ({} problems).",
        ws.problems.len()
    )?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::problem::tests::sample;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("gauntlet").chain(args.iter().copied()))
    }

    #[test]
    fn the_command_line_is_well_formed() {
        Cli::command().debug_assert();
    }

    #[test]
    fn a_bare_word_is_a_scope_and_a_command_name_is_a_command() {
        let cli = parse(&["trees"]).unwrap();
        assert!(cli.command.is_none());
        assert_eq!(cli.scope.as_deref(), Some("trees"));
        let cli = parse(&["-y", "run", "two_pointers"]).unwrap();
        assert!(cli.yes);
        assert!(
            matches!(cli.command, Some(Command::Run(RunArgs { scope: Some(s), .. })) if s == "two_pointers")
        );
    }

    #[test]
    fn run_takes_a_scope_or_delete_or_clean() {
        let run = |args: &[&str]| match parse(args).map(|c| c.command) {
            Ok(Some(Command::Run(r))) => Ok(r),
            Ok(_) => panic!("not a run"),
            Err(e) => Err(e.kind()),
        };
        assert!(run(&["run", "--delete"]).unwrap().delete);
        assert_eq!(run(&["run", "--clean"]).unwrap().clean, Some(None));
        assert_eq!(
            run(&["run", "--clean", "3", "--yes"]).unwrap().clean,
            Some(Some(3))
        );
        assert!(run(&["run", "--clean", "x"]).is_err());
        assert!(run(&["run", "x", "--delete"]).is_err());
        assert!(run(&["run", "--delete", "--clean"]).is_err());
    }

    #[test]
    fn review_with_nothing_to_review_does_not_open_the_tui() {
        let s = sample("main-review");
        let load = |scope: Option<&str>| {
            let mut g = Gauntlet::with_workspace(Workspace::discover_in(&s.0).unwrap()).unwrap();
            g.narrow_to_review(scope).unwrap();
            g
        };
        assert!(review(load(None), None, |_| panic!("opened the TUI")).unwrap());

        // Solved long ago: up for review, but not in the stack section.
        s.solved_in("2020-01-01", &[("dup", 4)]);
        let dup = load(None).idx_of("dup").unwrap();
        assert!(
            review(load(Some("stack")), Some("stack"), |_| panic!(
                "opened the TUI"
            ))
            .unwrap()
        );
        let opened = review(load(None), None, |g| {
            assert_eq!(g.view, [dup]);
            Ok(false)
        });
        assert!(!opened.unwrap(), "something to review: the TUI opens");
    }
}
