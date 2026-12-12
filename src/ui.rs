//! Plain-text output for the few commands that run outside the TUI.

use std::fmt::{self, Write as _};
use std::io::{self, Write as _};
use std::path::Path;
use std::time::Duration;

use anyhow::Error;

use crate::problem::{Workspace, relative_path};
use crate::runner::{Outcome, SENTINEL};
use crate::tui::theme::{BAD, GOOD, paint};

/// Write a line of a command's result to stdout, through anstream: the theme's styles are dropped
/// when stdout isn't a terminal or `NO_COLOR` is set. Everything else (prompts, errors) goes to
/// stderr. A closed pipe comes back as a `BrokenPipe` error, which `main` treats as success.
macro_rules! outln {
    ($($arg:tt)*) => {
        $crate::ui::out(format_args!("{}\n", format_args!($($arg)*)))
    };
}
pub(crate) use outln;

pub fn out(args: fmt::Arguments<'_>) -> io::Result<()> {
    let mut stdout = anstream::stdout();
    stdout.write_fmt(args)?;
    stdout.flush()
}

/// Whether `e` is a write to a closed pipe (`gauntlet check | head`): not an error.
pub fn is_broken_pipe(e: &Error) -> bool {
    e.chain()
        .filter_map(|c| c.downcast_ref::<io::Error>())
        .any(|e| e.kind() == io::ErrorKind::BrokenPipe)
}

/// An error that's the user's to fix, not a bug. `main` prints every error as one `error:` line;
/// only a bug's is also logged in full.
#[derive(Debug)]
pub struct UserError(pub String);

impl fmt::Display for UserError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UserError {}

pub fn user(msg: impl Into<String>) -> Error {
    Error::new(UserError(msg.into()))
}

pub fn render_outcome(outcome: &Outcome, timeout: Duration) -> String {
    match outcome {
        Outcome::Passed(output) => {
            format!("{output}\n{}\n", paint(GOOD.bold(), "✓ All tests passed!"))
        }
        Outcome::NotStarted => format!("Not started: the tests hit a {SENTINEL}.\n"),
        Outcome::Failed(out) => format!("{out}\n{}\n", paint(BAD, "✗ Some tests failed.")),
        Outcome::CompileError(err) => format!("{err}\n{}\n", paint(BAD, "✗ Doesn't compile.")),
        Outcome::Timeout(out) => format!(
            "{out}\n{}\n",
            paint(BAD, format!("✗ Timed out after {}s.", timeout.as_secs()))
        ),
    }
}

/// Markdown index for the project README: a heading and a table per section, linking each statement
/// relative to `readme_dir`.
pub fn render_index(ws: &Workspace, readme_dir: &Path) -> String {
    let mut out = String::new();
    let mut last = None;
    for p in &ws.problems {
        if last != Some(p.section) {
            if last.is_some() {
                out.push('\n');
            }
            let s = ws.section_of(p);
            let _ = write!(out, "### {}\n\n", s.title);
            if !s.description.is_empty() {
                let _ = write!(out, "{}\n\n", s.description);
            }
            out.push_str("| Problem | Difficulty |\n|---|---|\n");
            last = Some(p.section);
        }
        let readme = relative_path(readme_dir, &p.readme())
            .to_string_lossy()
            .replace('\\', "/");
        let _ = writeln!(out, "| [{}]({readme}) | {} |", p.title, p.difficulty);
    }
    out
}
