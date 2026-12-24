//! The theme: named roles in the terminal's own colours. Code names a role, never a colour: only
//! the named ANSI colours and effects appear here, so the terminal's colour scheme decides how they
//! look, on a light background or a dark one. There are no background colours and no reverse
//! video; a selection is [`MARKER`] and [`SELECTED`]. The plain-text commands write roles through
//! anstream, which drops them when the output isn't a terminal or `NO_COLOR` is set; the TUI
//! converts them with [`tui`], which drops the colours under `NO_COLOR` itself. Also small layout
//! helpers.

use anstyle::AnsiColor;
use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Style, Styled};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear};

use crate::core::Status;
use crate::problem::Difficulty;
use crate::store::Rating;

// ── roles ────────────────────────────────────────────────────────────────

/// The thing that matters on screen: a title, the current item, a key to press, a spinner.
pub const ACCENT: anstyle::Style = AnsiColor::Blue.on_default();
/// Passed, done, available.
pub const GOOD: anstyle::Style = AnsiColor::Green.on_default();
/// Needs a look, held, skipped for a reason.
pub const WARN: anstyle::Style = AnsiColor::Yellow.on_default();
/// Failed, and an error's prefix.
pub const BAD: anstyle::Style = AnsiColor::Red.on_default().bold();
/// A link, a path, a command to run; also the hints.
pub const INFO: anstyle::Style = AnsiColor::Cyan.on_default();
/// Secondary text, borders, hints about keys. Dim, never `BrightBlack`.
pub const MUTED: anstyle::Style = anstyle::Style::new().dimmed();
/// Headings and table headers.
pub const HEADING: anstyle::Style = anstyle::Style::new().bold();
/// The selected row or item, after [`MARKER`]. Never reverse video or a background.
pub const SELECTED: anstyle::Style = ACCENT.bold();
/// Before the selected row; other rows get as many spaces, so nothing shifts as it moves.
pub const MARKER: &str = "▸ ";
/// The columns [`MARKER`] takes.
pub const MARKER_WIDTH: usize = 2;
/// As wide as [`MARKER`]: before the selected row of a list that doesn't have focus.
pub const NO_MARKER: &str = "  ";

/// Personal bests and runs: the run badge, splits, a new best. Yellow, like a gold star; not
/// magenta, which many schemes make a loud pink.
pub const BEST: anstyle::Style = AnsiColor::Yellow.on_default();
/// Inline code in a problem statement.
pub const CODE: anstyle::Style = AnsiColor::Green.on_default();

// Rust syntax in code blocks (see `markdown.rs`). Anything else is the default foreground.

/// Keywords: `fn`, `let`, `if`, `pub`, `impl`.
pub const SYNTAX_KEYWORD: anstyle::Style = AnsiColor::Magenta.on_default();
/// String and character literals.
pub const SYNTAX_STRING: anstyle::Style = AnsiColor::Green.on_default();
/// Numbers, `true`, `false` and other constants.
pub const SYNTAX_CONSTANT: anstyle::Style = AnsiColor::Yellow.on_default();
/// Type names.
pub const SYNTAX_TYPE: anstyle::Style = AnsiColor::Cyan.on_default();
/// Function and macro names.
pub const SYNTAX_FUNCTION: anstyle::Style = AnsiColor::Blue.on_default();
/// Comments.
pub const SYNTAX_COMMENT: anstyle::Style = anstyle::Style::new().dimmed().italic();

/// `text` in `style`, for `format!` in the plain-text commands.
pub fn paint(style: anstyle::Style, text: impl std::fmt::Display) -> String {
    format!("{style}{text}{style:#}")
}

// ── clap ─────────────────────────────────────────────────────────────────

/// Help and error colours: `#[command(styles = theme::clap_styles())]`.
pub const fn clap_styles() -> clap::builder::Styles {
    clap::builder::Styles::styled()
        .header(HEADING.underline())
        .usage(HEADING.underline())
        .literal(ACCENT.bold())
        .placeholder(INFO)
        .error(BAD)
        .valid(GOOD)
        .invalid(WARN)
        .context(MUTED)
        .context_value(INFO)
}

// ── ratatui ──────────────────────────────────────────────────────────────

/// A role as a ratatui style. Under `NO_COLOR` only the effects are kept: anstream never sees a
/// ratatui frame.
pub fn tui(style: anstyle::Style) -> Style {
    let style = if no_color() {
        style.fg_color(None).bg_color(None)
    } else {
        style
    };
    Style::from(style)
}

/// <https://no-color.org>: set and not empty.
pub fn no_color() -> bool {
    static NO_COLOR: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
        std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty())
    });
    *NO_COLOR
}

/// Anything ratatui can style, styled with a role: `"text".role(GOOD)`. The role is added to the
/// style it has, so `"text".bold().role(ACCENT)` stays bold.
pub trait Themed: Styled + Sized {
    fn role(self, role: anstyle::Style) -> Self::Item {
        let style = self.style().patch(tui(role));
        self.set_style(style)
    }
}

impl<T: Styled> Themed for T {}

/// A bordered pane: its border `MUTED`, or `ACCENT` while it has focus. Its titles are never dim,
/// though they're drawn over the border.
pub fn pane(focused: bool) -> Block<'static> {
    Block::bordered()
        .border_style(tui(if focused { ACCENT } else { MUTED }))
        .title_style(Style::new().not_dim())
}

/// A label in `role`: a status badge, the run's number. Bold, so it stands out without colour
/// too, and never dim, whatever it's drawn over. No reverse video or background.
pub fn badge(role: anstyle::Style) -> Style {
    tui(role).bold().not_dim()
}

/// The selected row of a list or table, after [`MARKER`]: `SELECTED` when focused, the plain
/// accent when focus is elsewhere.
pub fn selected(focused: bool) -> Style {
    tui(if focused { SELECTED } else { ACCENT })
}

// ── text ─────────────────────────────────────────────────────────────────

/// `line` cut to `width` columns, ending in `…` if anything was cut.
pub fn fit(line: Line<'static>, width: usize) -> Line<'static> {
    if line.width() <= width {
        return line;
    }
    let mut room = width.saturating_sub(1);
    let mut spans = Vec::new();
    for span in &line.spans {
        let mut cut = String::new();
        for g in span.styled_graphemes(Style::new()) {
            let w = Span::raw(g.symbol).width();
            if w > room {
                break;
            }
            room -= w;
            cut.push_str(g.symbol);
        }
        let whole = cut.len() == span.content.len();
        spans.push(Span::styled(cut, span.style));
        if !whole {
            break;
        }
    }
    if width > 0 {
        let style = spans.last().map_or(Style::new(), |s| s.style);
        spans.push(Span::styled("…", style));
    }
    Line { spans, ..line }
}

/// `text` cut from the start to `width` columns, beginning with `…` if anything was cut: the end of
/// a path is the part that tells it apart.
pub fn fit_start(text: &str, width: usize) -> String {
    if Span::raw(text).width() <= width {
        return text.to_string();
    }
    let mut room = width.saturating_sub(1);
    let mut tail = Vec::new();
    for c in text.chars().rev() {
        let w = Span::raw(c.to_string()).width();
        if w > room {
            break;
        }
        room -= w;
        tail.push(c);
    }
    let tail: String = tail.into_iter().rev().collect();
    if width == 0 {
        tail
    } else {
        format!("…{tail}")
    }
}

// ── widgets ──────────────────────────────────────────────────────────────

pub fn difficulty_role(d: Difficulty) -> anstyle::Style {
    match d {
        Difficulty::Easy => GOOD,
        Difficulty::Medium => WARN,
        Difficulty::Hard => BAD,
    }
}

pub fn difficulty(d: Difficulty) -> Span<'static> {
    d.label().role(difficulty_role(d))
}

pub fn status_role(s: Status) -> anstyle::Style {
    match s {
        Status::Solved => GOOD,
        Status::InProgress => WARN,
        Status::Unseen => MUTED,
    }
}

pub fn status_icon(s: Status) -> Span<'static> {
    let icon = match s {
        Status::Solved => "✓",
        Status::InProgress => "…",
        Status::Unseen => "·",
    };
    icon.role(status_role(s))
}

pub fn status_badge(s: Status) -> Span<'static> {
    let label = match s {
        Status::Solved => " ✓ solved ",
        Status::InProgress => " … in progress ",
        Status::Unseen => " · new ",
    };
    Span::styled(label, badge(status_role(s)))
}

/// `label ……… value` as a line with a fixed-width label column.
pub fn kv<'a>(label: &str, value: impl Into<Line<'a>>) -> Line<'a> {
    let mut line = Line::from(format!("{label:<14}").role(MUTED));
    line.spans.extend(value.into().spans);
    line
}

/// Clear a centred `width` × `height` area for a popup and return it. The popup draws its own
/// border; the terminal's background shows through.
pub fn popup(frame: &mut Frame, width: u16, height: u16) -> Rect {
    let area = centered(frame.area(), width, height);
    frame.render_widget(Clear, area);
    area
}

/// A `width` × `height` rectangle centred in `area` (clamped to fit).
pub fn centered(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height.min(area.height))])
        .flex(Flex::Center)
        .areas(area);
    let [rect] = Layout::horizontal([Constraint::Length(width.min(area.width))])
        .flex(Flex::Center)
        .areas(row);
    rect
}

/// The role of a rating of "I found this problem to be trivial.": from hard (disagree, red)
/// through neutral (the default foreground) to trivial (agree, cyan). The label always says it
/// too.
pub fn rating(r: Option<Rating>) -> anstyle::Style {
    match r.map(Rating::value) {
        None => MUTED,
        Some(1) => BAD,
        Some(2) => WARN,
        Some(3) => anstyle::Style::new(),
        Some(4) => GOOD,
        Some(_) => INFO,
    }
}

#[cfg(test)]
mod tests {
    use ratatui::style::{Color, Modifier, Stylize};

    use super::*;

    #[test]
    fn roles_are_named_colours_and_effects() {
        let named = |c: Option<Color>| {
            matches!(
                c,
                None | Some(
                    Color::Red
                        | Color::Green
                        | Color::Yellow
                        | Color::Blue
                        | Color::Magenta
                        | Color::Cyan
                        | Color::LightRed
                        | Color::LightGreen
                        | Color::LightYellow
                        | Color::LightBlue
                        | Color::LightMagenta
                        | Color::LightCyan
                )
            )
        };
        for role in [
            ACCENT,
            GOOD,
            WARN,
            BAD,
            INFO,
            MUTED,
            HEADING,
            SELECTED,
            BEST,
            CODE,
            SYNTAX_KEYWORD,
            SYNTAX_STRING,
            SYNTAX_CONSTANT,
            SYNTAX_TYPE,
            SYNTAX_FUNCTION,
            SYNTAX_COMMENT,
        ] {
            let style = Style::from(role);
            assert!(named(style.fg) && style.bg.is_none(), "{role:?}");
        }
        // Bold and nothing else: never reverse video.
        assert_eq!(tui(SELECTED).add_modifier, Modifier::BOLD);
        assert_eq!(Style::from(SELECTED).fg, Some(Color::Blue));
        assert_eq!(Style::from(ACCENT).fg, Some(Color::Blue));
        assert_ne!(Style::from(BEST).fg, Style::from(ACCENT).fg);
        assert_eq!(Span::raw(MARKER).width(), MARKER_WIDTH);
        assert_eq!(Span::raw(NO_MARKER).width(), MARKER_WIDTH);
        assert!(tui(MUTED).add_modifier.contains(Modifier::DIM));
    }

    #[test]
    fn a_role_adds_to_the_style_it_has() {
        let span = "x".bold().role(ACCENT);
        assert!(span.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(span.style.fg, tui(ACCENT).fg);
    }

    #[test]
    fn fitting_cuts_with_an_ellipsis() {
        let line = Line::from(vec!["Two ".bold(), "Sum".into()]);
        assert_eq!(fit(line.clone(), 7).to_string(), "Two Sum");
        assert_eq!(fit(line.clone(), 6).to_string(), "Two S…");
        assert_eq!(fit(line.clone(), 4).to_string(), "Two…");
        assert_eq!(fit(line, 0).to_string(), "");
        // Never half a wide character.
        assert_eq!(fit(Line::from("日本語"), 4).to_string(), "日…");
        assert_eq!(fit_start("~/data/two_sum.rs", 12), "…/two_sum.rs");
        assert_eq!(fit_start("two_sum.rs", 12), "two_sum.rs");
    }
}
