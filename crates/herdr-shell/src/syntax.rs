// HERDR: built-in pure-Rust syntax highlighting for script editors, adapted from Base's showcase.
use std::{
    collections::HashMap,
    num::NonZeroUsize,
    ops::Range,
    path::{Path, PathBuf},
    sync::{LazyLock, OnceLock},
};

use gpui::{Context, HighlightStyle, SharedString, Window};
use gpui_base::input::{
    EditorState, FoldRange, HighlightStyleResolver, InputEdit, InputHighlighter, Rope,
};
use syntect::{
    parsing::{ParseState, Scope, ScopeStack, SyntaxDefinition, SyntaxReference, SyntaxSet},
    util::LinesWithEndings,
};

/// Loading the default syntax definitions deserializes a few megabytes, so share
/// one set across every highlighter instance.
static SYNTAX_SET: LazyLock<SyntaxSet> = LazyLock::new(|| {
    let (set, user) = load_syntax_set(USER_SYNTAX_DIR.get().map(PathBuf::as_path));
    let _ = USER_SYNTAXES.set(user);
    set
});

/// HERDR (ushineko spec 009): a folder of extra `*.sublime-syntax` grammars, read
/// when the first editor highlights. Set by the host before that.
static USER_SYNTAX_DIR: OnceLock<PathBuf> = OnceLock::new();
/// The names of the grammars that came from that folder.
static USER_SYNTAXES: OnceLock<Vec<String>> = OnceLock::new();

/// Names the folder of extra grammars. Only the first call counts, and only
/// before the first highlight.
pub fn set_user_syntax_dir(dir: PathBuf) {
    let _ = USER_SYNTAX_DIR.set(dir);
}

/// A grammar the editor highlights with.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct SyntaxInfo {
    pub name: String,
    pub extensions: Vec<String>,
    /// From the grammar folder, not built in.
    pub user: bool,
}

/// Every grammar the editor has, built-in ones first.
pub fn syntaxes() -> Vec<SyntaxInfo> {
    let set = &*SYNTAX_SET;
    let user = USER_SYNTAXES.get().map(Vec::as_slice).unwrap_or_default();
    set.syntaxes()
        .iter()
        .enumerate()
        .map(|(index, syntax)| SyntaxInfo {
            name: syntax.name.clone(),
            extensions: syntax.file_extensions.clone(),
            // A built-in grammar may share a user grammar's name: the user ones come last.
            user: index >= set.syntaxes().len() - user.len(),
        })
        .collect()
}

/// The default grammars plus the `*.sublime-syntax` files in `dir`, in name order,
/// and the names of those added. A file that can't be read or parsed is skipped.
/// No folder, or nothing in it: the defaults alone, as loaded without one.
fn load_syntax_set(dir: Option<&Path>) -> (SyntaxSet, Vec<String>) {
    let defaults = SyntaxSet::load_defaults_newlines();
    let Some(entries) = dir.and_then(|dir| std::fs::read_dir(dir).ok()) else {
        return (defaults, Vec::new());
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().is_some_and(|ext| ext == "sublime-syntax"))
        .collect();
    files.sort();
    let definitions: Vec<SyntaxDefinition> = files
        .iter()
        .filter_map(|path| {
            let stem = path.file_stem().and_then(|stem| stem.to_str());
            let loaded = std::fs::read_to_string(path)
                .map_err(|e| e.to_string())
                .and_then(|text| SyntaxDefinition::load_from_str(&text, true, stem).map_err(|e| e.to_string()));
            match loaded {
                Ok(definition) => Some(definition),
                Err(error) => {
                    tracing::warn!("syntax grammar {} skipped: {error}", path.display());
                    None
                }
            }
        })
        .collect();
    if definitions.is_empty() {
        return (defaults, Vec::new());
    }
    let names = definitions.iter().map(|definition| definition.name.clone()).collect();
    let mut builder = defaults.into_builder();
    for definition in definitions {
        builder.add(definition);
    }
    (builder.build(), names)
}

/// A small, WASM-compatible example adapter for Base's parser-independent
/// highlighting API. Syntect identifies scopes; the application-owned resolver
/// supplies all colors and font styles.
pub(crate) struct SyntectHighlighter {
    language: SharedString,
    syntax: &'static SyntaxReference,
    /// Non-overlapping highlights, ordered by start offset.
    highlights: Vec<(Range<usize>, &'static str)>,
    fold_ranges: Vec<FoldRange>,
    /// Scope ids are cheap to compare but expensive to stringify, so remember
    /// the semantic name each one maps to.
    semantic_names: HashMap<Scope, Option<&'static str>>,
}

const MAX_TOKENS_PER_LINE: usize = 8192;

impl SyntectHighlighter {
    pub(crate) fn new(language: &str) -> Option<Self> {
        let syntax = find_syntax(language)?;

        Some(Self {
            language: language.to_owned().into(),
            syntax,
            highlights: Vec::new(),
            fold_ranges: Vec::new(),
            semantic_names: HashMap::new(),
        })
    }

    fn push_highlight(&mut self, range: Range<usize>, scopes: &ScopeStack) {
        if range.is_empty() {
            return;
        }

        let markdown = self.syntax.name == "Markdown";
        let mut names = scopes.scopes.iter().rev().filter_map(|scope| {
            *self
                .semantic_names
                .entry(*scope)
                .or_insert_with(|| semantic_name(*scope, markdown))
        });
        let mut name = names.next();
        // URL escapes and separators have their own nested scopes.
        if markdown && name != Some("link") && names.any(|outer| outer == "link") {
            name = Some("link");
        }
        if let Some(name) = name {
            // Syntect splits a Markdown URL at each path separator.
            if name == "link"
                && let Some((previous, "link")) = self.highlights.last_mut()
                && previous.end == range.start
            {
                previous.end = range.end;
            } else {
                self.highlights.push((range, name));
            }
        }
    }

    fn reparse(&mut self, text: &str) {
        let mut parser = ParseState::new(self.syntax);
        let mut lines = Vec::new();
        let mut base = 0;
        self.highlights.clear();

        let limit = NonZeroUsize::new(MAX_TOKENS_PER_LINE);
        for line in LinesWithEndings::from(text) {
            if let Ok(parsed) = parser.parse_line_with_limit(line, &SYNTAX_SET, limit) {
                // Corrections are one-based since the last reset. Later replays win.
                for (number, ops) in parsed.replayed {
                    if let Some(index) = number.checked_sub(1)
                        && let Some((_, previous)) = lines.get_mut(base + index)
                    {
                        *previous = Some(ops);
                    }
                }
                lines.push((line.len(), Some(parsed.ops)));
            } else {
                lines.push((line.len(), None));
                parser = ParseState::new(self.syntax);
                base = lines.len();
            }
        }

        let mut scopes = ScopeStack::new();
        let mut offset = 0;
        for (len, ops) in lines {
            if let Some(ops) = ops {
                let mut cursor = 0;
                for (index, operation) in ops {
                    self.push_highlight(offset + cursor..offset + index, &scopes);
                    let _ = scopes.apply(&operation);
                    cursor = index;
                }
                self.push_highlight(offset + cursor..offset + len, &scopes);
            } else {
                scopes = ScopeStack::new();
            }
            offset += len;
        }
    }
}

fn find_syntax(language: &str) -> Option<&'static SyntaxReference> {
    SYNTAX_SET
        .find_syntax_by_token(language)
        .or_else(|| SYNTAX_SET.find_syntax_by_extension(language))
}

impl InputHighlighter for SyntectHighlighter {
    fn language(&self) -> SharedString {
        self.language.clone()
    }

    fn update(
        &mut self,
        _edit: Option<InputEdit>,
        text: &Rope,
        folding: bool,
        _window: &mut Window,
        _cx: &mut Context<EditorState>,
    ) {
        // `syntect` has no incremental mode, so the whole document is reparsed.
        // Read the rope once and reuse that string for folding too.
        let text = text.to_string();
        self.reparse(&text);
        self.fold_ranges = if folding {
            brace_fold_ranges(&text)
        } else {
            Vec::new()
        };
    }

    fn styles(
        &self,
        range: &Range<usize>,
        resolver: &dyn HighlightStyleResolver,
    ) -> Vec<(Range<usize>, HighlightStyle)> {
        resolve_styles(&self.highlights, range, resolver)
    }

    fn fold_ranges(&self, _: &Rope) -> Vec<FoldRange> {
        self.fold_ranges.clone()
    }

    fn fold_ranges_for_edit(&self, _: Range<usize>, _: &Rope) -> Vec<FoldRange> {
        self.fold_ranges.clone()
    }
}

/// Turn the highlights overlapping `range` into gap-free style runs.
///
/// `highlights` is ordered and non-overlapping, so the first candidate is found
/// by binary search instead of scanning the whole document on every frame.
fn resolve_styles(
    highlights: &[(Range<usize>, &'static str)],
    range: &Range<usize>,
    resolver: &dyn HighlightStyleResolver,
) -> Vec<(Range<usize>, HighlightStyle)> {
    let first = highlights.partition_point(|(highlight, _)| highlight.end <= range.start);
    let mut runs = Vec::new();
    let mut cursor = range.start;

    for (highlight_range, name) in &highlights[first..] {
        if highlight_range.start >= range.end {
            break;
        }

        let start = highlight_range.start.max(range.start);
        let end = highlight_range.end.min(range.end);
        if start >= end || end <= cursor {
            continue;
        }
        if cursor < start {
            runs.push((cursor..start, HighlightStyle::default()));
        }
        runs.push((start..end, resolver.style(name).unwrap_or_default()));
        cursor = end;
    }

    if cursor < range.end {
        runs.push((cursor..range.end, HighlightStyle::default()));
    }
    runs
}

fn semantic_name(scope: Scope, markdown: bool) -> Option<&'static str> {
    let scope = scope.build_string();
    // Other grammars, including reStructuredText, use the same markup prefixes.
    if markdown && let Some(name) = markup_name(&scope) {
        return Some(name);
    }
    let name = if scope.starts_with("comment") {
        "comment"
    } else if scope.starts_with("constant.character.escape") {
        "string.escape"
    } else if scope.starts_with("string") {
        "string"
    } else if scope.starts_with("constant.numeric") {
        "number"
    } else if scope.starts_with("constant.language.boolean") {
        "boolean"
    } else if scope.starts_with("keyword.operator") {
        "operator"
    } else if scope.starts_with("keyword") || scope.starts_with("storage") {
        "keyword"
    } else if scope.starts_with("entity.name.function") || scope.starts_with("support.function") {
        "function"
    } else if scope.starts_with("entity.name.type")
        || scope.starts_with("entity.name.class")
        || scope.starts_with("support.type")
    {
        "type"
    } else if scope.starts_with("variable") {
        "variable"
    } else if scope.starts_with("constant") {
        "constant"
    } else if scope.starts_with("punctuation") {
        "punctuation"
    } else {
        return None;
    };
    Some(name)
}

/// HERDR: Markdown's scopes, so a Markdown editor shows its structure. A marker
/// (`#`, `**`, a list bullet) takes its construct's name rather than
/// `punctuation`, the way VS Code colors it. Lists and links name only their
/// marker and URL: the list item's own text stays plain.
fn markup_name(scope: &str) -> Option<&'static str> {
    const NAMES: &[(&[&str], &str)] = &[
        (
            &["markup.heading", "punctuation.definition.heading"],
            "heading",
        ),
        (&["markup.bold", "punctuation.definition.bold"], "strong"),
        (
            &["markup.italic", "punctuation.definition.italic"],
            "emphasis",
        ),
        (&["markup.raw", "punctuation.definition.raw"], "code"),
        (
            &["markup.quote", "punctuation.definition.blockquote"],
            "quote",
        ),
        (
            &[
                "markup.list.numbered.bullet",
                "markup.list.unnumbered.bullet",
                "punctuation.definition.list_item",
            ],
            "list",
        ),
        (
            &[
                "markup.underline.link",
                "punctuation.separator.path.markdown",
            ],
            "link",
        ),
    ];
    NAMES
        .iter()
        .find(|(prefixes, _)| prefixes.iter().any(|prefix| scope.starts_with(prefix)))
        .map(|(_, name)| *name)
}

/// HERDR: a Markdown name a mod gave no color takes the color of a code name,
/// so a mod that themes `keyword`, `string` and `comment` themes Markdown too.
fn markup_fallback(root: &str) -> Option<&'static str> {
    Some(match root {
        "heading" | "strong" | "list" => "keyword",
        "code" => "string",
        "quote" => "comment",
        "link" => "function",
        _ => return None,
    })
}

fn brace_fold_ranges(text: &str) -> Vec<FoldRange> {
    let mut starts = Vec::new();
    let mut ranges = Vec::new();

    for (line_number, line) in text.lines().enumerate() {
        let mut chars = line.chars().peekable();
        let mut quoted = false;
        let mut escaped = false;
        while let Some(character) = chars.next() {
            if !quoted && character == '/' && chars.peek() == Some(&'/') {
                break;
            }
            if character == '"' && !escaped {
                quoted = !quoted;
            } else if !quoted && character == '{' {
                starts.push(line_number);
            } else if !quoted && character == '}' {
                if let Some(start_line) = starts.pop() {
                    if start_line < line_number {
                        ranges.push(FoldRange::new(start_line, line_number));
                    }
                }
            }
            escaped = quoted && character == '\\' && !escaped;
            if character != '\\' {
                escaped = false;
            }
        }
    }
    ranges
}

/// HERDR: semantic overrides fall back to readable, dark-editor defaults.
#[derive(Default)]
pub(crate) struct SyntaxStyles(pub std::collections::HashMap<String, gpui::Hsla>);

impl HighlightStyleResolver for SyntaxStyles {
    fn style(&self, name: &str) -> Option<HighlightStyle> {
        let root = name.split('.').next()?;
        let fallback = markup_fallback(root);
        let color = self
            .0
            .get(name)
            .or_else(|| self.0.get(root))
            .or_else(|| fallback.and_then(|fallback| self.0.get(fallback)))
            .copied()
            .or_else(|| {
                let rgb = match fallback.unwrap_or(root) {
                    "comment" => 0x7f848e,
                    "string" => 0x98c379,
                    "number" => 0xd19a66,
                    "keyword" => 0xc678dd,
                    "boolean" | "constant" => 0xe5c07b,
                    "function" => 0x61afef,
                    "type" => 0xe5c07b,
                    "operator" => 0x56b6c2,
                    // Unclassified identifiers and punctuation follow the theme foreground.
                    _ => return None,
                };
                Some(gpui::rgb(rgb).into())
            });
        let font_weight = matches!(root, "heading" | "strong").then_some(gpui::FontWeight::BOLD);
        let font_style = (root == "emphasis").then_some(gpui::FontStyle::Italic);
        (color.is_some() || font_weight.is_some() || font_style.is_some()).then(|| HighlightStyle {
            color,
            font_weight,
            font_style,
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolved_styles_cover_the_requested_range_without_gaps() {
        let runs = resolve_styles(
            &[(2..4, "keyword"), (6..8, "string")],
            &(0..10),
            &SyntaxStyles::default(),
        );
        let ranges: Vec<_> = runs.into_iter().map(|(range, _)| range).collect();
        assert_eq!(ranges, vec![0..2, 2..4, 4..6, 6..8, 8..10]);
    }

    #[test]
    fn semantic_overrides_and_nested_names_resolve() {
        let color = gpui::rgb(0xc678dd).into();
        let styles = SyntaxStyles(HashMap::from([("string".into(), color)]));
        assert_eq!(styles.style("string.escape").unwrap().color, Some(color));
        assert!(styles.style("keyword").is_some());
        assert!(find_syntax("rust").is_some());
        assert!(find_syntax("rs").is_some());
        assert!(find_syntax("unknown-language").is_none());
    }

    #[test]
    fn grammars_from_the_folder_load_and_broken_ones_are_skipped() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("toy.sublime-syntax"),
            "%YAML 1.2\n---\nname: Toy\nscope: source.toy\nfile_extensions: [toy]\ncontexts:\n  main:\n    - match: '\\bneeds\\b'\n      scope: keyword.other.toy\n    - match: '\"'\n      push:\n        - meta_scope: string.quoted.toy\n        - match: '\"'\n          pop: true\n",
        )
        .unwrap();
        std::fs::write(dir.path().join("broken.sublime-syntax"), "name: [unclosed\n").unwrap();
        std::fs::write(dir.path().join("notes.txt"), "not a grammar").unwrap();

        let (set, user) = load_syntax_set(Some(dir.path()));
        assert_eq!(user, vec!["Toy".to_string()]);
        let toy = set.find_syntax_by_extension("toy").expect("found by extension");
        assert_eq!(toy.name, "Toy");
        assert!(set.find_syntax_by_extension("rs").is_some(), "built-in grammars stay");

        let text = "x needs \"y\"\n";
        let mut parser = ParseState::new(toy);
        let ops = parser.parse_line(text, &set).unwrap().ops;
        let mut stack = ScopeStack::new();
        let mut names = Vec::new();
        let mut cursor = 0;
        for (index, op) in ops {
            if index > cursor {
                names.push((text[cursor..index].to_string(), stack.to_string()));
            }
            stack.apply(&op).unwrap();
            cursor = index;
        }
        assert!(names.iter().any(|(t, s)| t == "needs" && s.contains("keyword.other.toy")), "{names:?}");
        assert!(names.iter().any(|(t, s)| t.contains('y') && s.contains("string.quoted.toy")), "{names:?}");

        let (defaults, none) = load_syntax_set(None);
        assert!(none.is_empty());
        assert!(defaults.find_syntax_by_extension("toy").is_none());
    }

    fn highlight_names<'a>(language: &str, text: &'a str) -> Vec<(&'a str, &'static str)> {
        let mut highlighter = SyntectHighlighter::new(language).unwrap();
        highlighter.reparse(text);
        highlighter
            .highlights
            .into_iter()
            .map(|(range, name)| (text[range].trim(), name))
            .filter(|(text, _)| !text.is_empty())
            .collect()
    }

    #[test]
    fn js_highlighter_does_not_hang_on_arrow_function_near_stack_limit() {
        let text = format!("{}\n() => 1;\n{}", "{".repeat(94), "}".repeat(94));
        let mut highlighter = SyntectHighlighter::new("js").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            highlighter.reparse(&text);
            highlighter.reparse("const answer = 42;");
            tx.send(highlighter.highlights).unwrap();
        });
        let highlights = rx.recv_timeout(std::time::Duration::from_secs(30)).unwrap();
        assert!(highlights.contains(&(15..17, "number")));
    }

    #[test]
    fn over_budget_line_is_plain_and_next_line_starts_fresh() {
        let text = format!(
            "/*\n*/{}\nconst answer = 42;",
            ";".repeat(MAX_TOKENS_PER_LINE)
        );
        let mut expected = highlight_names("js", "/*\n");
        expected.extend(highlight_names("js", "const answer = 42;"));
        assert_eq!(highlight_names("js", &text), expected);
    }

    #[test]
    fn normal_code_keeps_its_highlights() {
        for (language, text, keyword) in [
            ("js", "const answer = 42;", "const"),
            ("rs", "let answer = 42;", "let"),
        ] {
            let names = highlight_names(language, text);
            assert!(names.contains(&(keyword, "keyword")), "{names:?}");
            assert!(names.contains(&("42", "number")), "{names:?}");
        }
    }

    #[test]
    fn markdown_quote_ends_after_unmatched_backtick() {
        let text = "> a stray ` backtick\n\nplain text\n";
        let mut highlighter = SyntectHighlighter::new("md").unwrap();
        highlighter.reparse(text);
        let plain = text.find("plain text").unwrap();
        assert!(
            highlighter
                .highlights
                .iter()
                .all(|(range, _)| range.end <= plain),
            "{:?}",
            highlighter.highlights
        );
    }

    #[test]
    fn markdown_links_include_url_escapes() {
        for url in [
            "https://example.org/a%20b",
            "https://example.org/a/b?q=a%20b",
        ] {
            let text = format!("[x]({url})");
            let names = highlight_names("md", &text);
            assert!(names.contains(&(url, "link")), "{names:?}");
        }
    }

    #[test]
    fn markdown_shows_its_structure() {
        let text =
            "# Title\n\n- item with `code` and **bold** and *it*\n\n> quote\n\n[x](http://x)\n";
        let names = highlight_names("markdown", text);
        assert_eq!(highlight_names("md", text), names);
        for expected in [
            ("#", "heading"),
            ("Title", "heading"),
            ("-", "list"),
            ("`", "code"),
            ("code", "code"),
            ("**", "strong"),
            ("bold", "strong"),
            ("it", "emphasis"),
            ("quote", "quote"),
            ("http://x", "link"),
        ] {
            assert!(names.contains(&expected), "{expected:?} not in {names:?}");
        }
        assert!(!names.iter().any(|(text, _)| text.contains("item with")));
    }

    #[test]
    fn restructuredtext_keeps_its_existing_syntax() {
        let names = highlight_names("rst", "**strong** and *emphasis* and ``literal``.\n");
        assert!(names.contains(&("**", "punctuation")), "{names:?}");
        assert!(
            !names
                .iter()
                .any(|(text, _)| matches!(*text, "strong" | "emphasis" | "literal")),
            "{names:?}"
        );
    }

    #[test]
    fn markdown_names_follow_code_colors_and_set_weight() {
        let keyword = gpui::rgb(0x112233).into();
        let heading = gpui::rgb(0x445566).into();
        let styles = SyntaxStyles(HashMap::from([("keyword".into(), keyword)]));
        let style = styles.style("heading").unwrap();
        assert_eq!(style.color, Some(keyword));
        assert_eq!(style.font_weight, Some(gpui::FontWeight::BOLD));
        assert_eq!(
            styles.style("emphasis").unwrap().font_style,
            Some(gpui::FontStyle::Italic)
        );
        assert!(styles.style("code").unwrap().color.is_some());

        let styles = SyntaxStyles(HashMap::from([
            ("keyword".into(), keyword),
            ("heading".into(), heading),
        ]));
        assert_eq!(styles.style("heading").unwrap().color, Some(heading));
    }
}
