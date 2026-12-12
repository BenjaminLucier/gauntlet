//! Markdown rendered for the terminal rather than shown as source: no `#` heading markers or code
//! fences, the theme's roles, and Rust code highlighted by syntax scope into the theme's syntax
//! roles, so it's in the terminal's own colours too.

use std::str::FromStr;
use std::sync::LazyLock;

use ratatui::style::Style;
use ratatui::text::{Line, Span, Text};
use syntect::easy::ScopeRangeIterator;
use syntect::highlighting::ScopeSelectors;
use syntect::parsing::{ParseState, ScopeStack, SyntaxSet};
use tui_markdown::{AlertKind, Options, StyleSheet};

use super::theme::{
    ACCENT, BAD, CODE, HEADING, INFO, MUTED, SYNTAX_COMMENT, SYNTAX_CONSTANT, SYNTAX_FUNCTION,
    SYNTAX_KEYWORD, SYNTAX_STRING, SYNTAX_TYPE, WARN, tui,
};

/// Markdown styles, all from the theme: tui-markdown's defaults include backgrounds and greys.
#[derive(Clone, Copy)]
struct Sheet;

impl StyleSheet for Sheet {
    fn heading(&self, level: u8) -> Style {
        match level {
            1 => tui(ACCENT.bold().underline()),
            2 => tui(ACCENT.bold()),
            3 => tui(HEADING),
            _ => tui(HEADING.italic()),
        }
    }

    fn heading_marker(&self, _level: u8) -> &'static str {
        ""
    }

    fn heading_meta(&self) -> Style {
        tui(MUTED)
    }

    /// A sentinel, not shown: [`render`] replaces fenced blocks with a gutter.
    fn code_block_fence(&self) -> &str {
        FENCE
    }

    /// Inline code. Code blocks are restyled by [`render`].
    fn code(&self) -> Style {
        tui(CODE)
    }

    fn link(&self) -> Style {
        tui(INFO).underlined()
    }

    fn blockquote(&self) -> Style {
        Style::new().italic()
    }

    fn metadata_block(&self) -> Style {
        tui(MUTED)
    }

    fn html(&self) -> Style {
        tui(MUTED)
    }

    fn math_inline(&self) -> Style {
        Style::new().italic()
    }

    fn math_display(&self) -> Style {
        Style::new().italic()
    }

    fn footnote_ref(&self) -> Style {
        tui(MUTED).italic()
    }

    fn footnote_def(&self) -> Style {
        tui(MUTED)
    }

    fn alert(&self, kind: AlertKind) -> Style {
        tui(match kind {
            AlertKind::Note | AlertKind::Tip => INFO,
            AlertKind::Important => ACCENT,
            AlertKind::Warning => WARN,
            AlertKind::Caution => BAD,
        })
    }

    fn table_header(&self) -> Style {
        tui(HEADING)
    }

    fn table_border(&self) -> Style {
        tui(MUTED)
    }

    fn list_marker(&self) -> Style {
        tui(ACCENT)
    }
}

/// Marks the fence lines around code blocks so [`render`] can find them.
const FENCE: &str = "\u{1}";
const GUTTER: &str = "  \u{2502} ";

/// Render a markdown document. The result owns its text, so it can be cached and drawn every frame
/// without re-parsing.
pub fn render(src: &str) -> Text<'static> {
    let text = tui_markdown::from_str_with_options(src, &Options::new(Sheet));
    let mut lines = Vec::with_capacity(text.lines.len());
    // The highlighter of the code block we're in, if any; `None` inside one that isn't Rust.
    let mut block: Option<Option<Highlighter>> = None;
    for line in text.lines {
        if let Some(lang) = line
            .spans
            .first()
            .and_then(|s| s.content.strip_prefix(FENCE))
        {
            block = match block {
                Some(_) => None,
                None => Some(Highlighter::for_lang(lang)),
            };
            continue;
        }
        let Some(highlighter) = &mut block else {
            let spans = line
                .spans
                .into_iter()
                .map(|s| Span::styled(s.content.into_owned(), s.style))
                .collect();
            lines.push(Line { spans, ..line });
            continue;
        };
        // A code line: its text, restyled, after a gutter.
        let source: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
        let mut spans = vec![Span::styled(GUTTER, tui(MUTED))];
        match highlighter {
            Some(h) => spans.extend(h.line(&source)),
            None => spans.push(Span::raw(source)),
        }
        lines.push(Line::from(spans));
    }
    Text { lines, ..text }
}

/// Render source code as a highlighted block.
pub fn code(src: &str) -> Text<'static> {
    render(&format!("```rust\n{}\n```\n", src.trim_end()))
}

static SYNTAXES: LazyLock<SyntaxSet> = LazyLock::new(SyntaxSet::load_defaults_newlines);

/// Which role each syntax scope gets: the most specific match wins, as in a `TextMate` theme.
/// syntect's Rust syntax scopes `let` and the primitive types alike (`storage.type`), so both are
/// keywords here.
static SCOPES: LazyLock<Vec<(ScopeSelectors, anstyle::Style)>> = LazyLock::new(|| {
    [
        ("comment", SYNTAX_COMMENT),
        ("keyword, storage", SYNTAX_KEYWORD),
        ("keyword.operator", anstyle::Style::new()),
        ("string, constant.character", SYNTAX_STRING),
        ("constant.numeric, constant.language", SYNTAX_CONSTANT),
        (
            "entity.name.type, entity.name.struct, entity.name.enum, entity.name.trait, \
             entity.name.impl, support.type",
            SYNTAX_TYPE,
        ),
        (
            "entity.name.function, support.function, support.macro, variable.function",
            SYNTAX_FUNCTION,
        ),
    ]
    .into_iter()
    .map(|(selector, role)| {
        (
            ScopeSelectors::from_str(selector).expect("the selectors are valid"),
            role,
        )
    })
    .collect()
});

/// Highlights one code block, line by line: a line's scopes depend on the lines before it.
struct Highlighter {
    parse: ParseState,
    stack: ScopeStack,
}

impl Highlighter {
    /// For a fenced block in `lang`: Rust only, which is all the problems use.
    fn for_lang(lang: &str) -> Option<Highlighter> {
        let lang = lang.split([',', ' ']).next().unwrap_or_default();
        if !matches!(lang, "rust" | "rs") {
            return None;
        }
        let syntax = SYNTAXES.find_syntax_by_token("rust")?;
        Some(Highlighter {
            parse: ParseState::new(syntax),
            stack: ScopeStack::new(),
        })
    }

    fn line(&mut self, source: &str) -> Vec<Span<'static>> {
        // The default syntaxes expect each line to end in a newline.
        let with_newline = format!("{source}\n");
        let Ok(ops) = self.parse.parse_line(&with_newline, &SYNTAXES) else {
            return vec![Span::raw(source.to_string())];
        };
        let mut spans: Vec<Span<'static>> = Vec::new();
        for (range, op) in ScopeRangeIterator::new(&ops, &with_newline) {
            if self.stack.apply(op).is_err() {
                return vec![Span::raw(source.to_string())];
            }
            let range = range.start.min(source.len())..range.end.min(source.len());
            if range.is_empty() {
                continue;
            }
            let style = tui(role(&self.stack));
            match spans.last_mut() {
                Some(last) if last.style == style => {
                    last.content.to_mut().push_str(&source[range]);
                }
                _ => spans.push(Span::styled(source[range].to_string(), style)),
            }
        }
        spans
    }
}

/// The role for the innermost scopes in `stack`.
fn role(stack: &ScopeStack) -> anstyle::Style {
    SCOPES
        .iter()
        .filter_map(|(selector, role)| Some((selector.does_match(stack.as_slice())?, *role)))
        .max_by(|(a, _), (b, _)| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal))
        .map_or_else(anstyle::Style::new, |(_, role)| role)
}

#[cfg(test)]
mod tests {
    use ratatui::style::{Color, Modifier};

    use super::*;

    #[test]
    fn hides_markdown_syntax() {
        let src = "# Title\n\nSome `code`.\n\n```rust\nlet x = 1;\n```\n\nAfter.\n";
        let lines: Vec<String> = render(src).lines.iter().map(ToString::to_string).collect();
        assert_eq!(lines[0], "Title");
        assert!(lines.contains(&format!("{GUTTER}let x = 1;")), "{lines:?}");
        assert!(
            lines
                .iter()
                .all(|l| !l.contains("```") && !l.contains(FENCE)),
            "{lines:?}"
        );
        assert_eq!(lines.last().unwrap(), "After.");
    }

    fn style_of(text: &Text, word: &str) -> Style {
        text.lines
            .iter()
            .flat_map(|l| &l.spans)
            .find(|s| s.content.trim() == word)
            .map_or_else(|| panic!("no {word:?} in {:?}", text.lines), |s| s.style)
    }

    #[test]
    fn rust_is_highlighted_with_the_syntax_roles() {
        if super::super::theme::no_color() {
            return; // Every token is the default foreground: nothing to tell apart.
        }
        let text = code(
            "// sum\nstruct Pair;\nfn add(a: u32) -> Option<u32> {\n    let s = \"x\";\n    \
             Some(a + 1)\n}",
        );
        assert_eq!(style_of(&text, "fn"), tui(SYNTAX_KEYWORD));
        assert_eq!(style_of(&text, "let"), tui(SYNTAX_KEYWORD));
        assert_eq!(style_of(&text, "add"), tui(SYNTAX_FUNCTION));
        assert_eq!(style_of(&text, "Pair"), tui(SYNTAX_TYPE));
        assert_eq!(style_of(&text, "Some"), tui(SYNTAX_TYPE));
        assert_eq!(style_of(&text, "\"x\""), tui(SYNTAX_STRING));
        assert_eq!(style_of(&text, "1"), tui(SYNTAX_CONSTANT));
        assert!(
            style_of(&text, "// sum")
                .add_modifier
                .contains(Modifier::ITALIC)
        );
    }

    #[test]
    fn every_style_is_a_named_colour_without_a_background() {
        let src = "# H1\n## H2\n\n> quote\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n- `x` [link](u)\n\n\
                   ```\nplain\n```\n\n```rust\nstruct S; // c\n```\n";
        for span in render(src).lines.iter().flat_map(|l| &l.spans) {
            assert!(
                matches!(
                    span.style.fg,
                    None | Some(
                        Color::Reset
                            | Color::Red
                            | Color::Green
                            | Color::Yellow
                            | Color::Blue
                            | Color::Magenta
                            | Color::Cyan
                    )
                ) && matches!(span.style.bg, None | Some(Color::Reset)),
                "{span:?}"
            );
        }
    }
}
