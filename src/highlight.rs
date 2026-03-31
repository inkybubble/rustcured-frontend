//! Finding the model's quotes in a text, and laying the text out with them highlighted.

use std::ops::Range;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId, Stroke};
use label::answer;
use label::text::clean;
use regex::{Regex, RegexBuilder};

use crate::theme;

/// Where a quote is in a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Word for word, as `label` checks it.
    Exact(Range<usize>),
    /// Only after ignoring case, spacing, punctuation at the ends, "..." and HTML
    /// entities such as `&#039;`.
    Close(Range<usize>),
    Missing,
}

impl Found {
    pub fn range(&self) -> Option<Range<usize>> {
        match self {
            Found::Exact(range) | Found::Close(range) => Some(range.clone()),
            Found::Missing => None,
        }
    }
}

/// Finds `quote` in `text`, word for word if it can, and closely if not.
pub fn find(text: &str, quote: &str) -> Found {
    if answer::is_in_text(text, quote)
        && let Some(start) = text.find(quote)
    {
        return Found::Exact(start..start + quote.len());
    }
    // Labels saved before `label` cleaned its texts can have HTML entities in
    // their quotes, while the table shows its texts cleaned. Cleaning the quote
    // too lets it match either way.
    let quote = clean(quote);
    match loose_pattern(&quote).and_then(|pattern| pattern.find(text)) {
        Some(found) => Found::Close(found.range()),
        None => Found::Missing,
    }
}

/// A pattern that matches `quote` in spite of small differences in how it was copied.
fn loose_pattern(quote: &str) -> Option<Regex> {
    let edge = |c: char| c.is_whitespace() || ".…,;:!?\"'“”‘’".contains(c);
    let core = quote.trim_matches(edge);
    if core.chars().count() < 4 {
        return None;
    }
    let mut pattern = String::new();
    let mut after_space = false;
    for c in core.chars() {
        if c.is_whitespace() {
            if !after_space {
                pattern.push_str(r"\s+");
            }
            after_space = true;
            continue;
        }
        after_space = false;
        match c {
            '\'' | '‘' | '’' => pattern.push_str("(?:'|‘|’|&#039;|&#39;)"),
            '"' | '“' | '”' => pattern.push_str("(?:\"|“|”|&quot;)"),
            '&' => pattern.push_str("(?:&|&amp;)"),
            '-' | '‐' | '‑' | '–' | '—' => pattern.push_str("[-‐‑–—]"),
            c => pattern.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    RegexBuilder::new(&pattern)
        .case_insensitive(true)
        .build()
        .ok()
}

/// Every place `query` appears in `text`, ignoring case.
pub fn search(text: &str, query: &str) -> Vec<Range<usize>> {
    let query = query.trim();
    if query.is_empty() {
        return Vec::new();
    }
    let Ok(pattern) = RegexBuilder::new(&regex::escape(query))
        .case_insensitive(true)
        .build()
    else {
        return Vec::new();
    };
    pattern.find_iter(text).map(|found| found.range()).collect()
}

/// A part of a text to mark with a color.
#[derive(Clone, Debug)]
pub struct Mark {
    pub range: Range<usize>,
    /// The field whose evidence this is.
    pub field: usize,
    pub color: Color32,
    /// An exact quote gets a thicker underline than a close one.
    pub exact: bool,
    /// A strong mark also gets a background. Used for one field at a time, so
    /// the colors never have to be told apart.
    pub strong: bool,
}

/// Lays out `text` with its marks and search matches. Where marks overlap, the
/// first one in `marks` wins.
pub fn layout(
    text: &str,
    marks: &[Mark],
    matches: &[Range<usize>],
    font: FontId,
    wrap_width: f32,
) -> LayoutJob {
    // For each byte of the text, the mark that covers it and whether a search matches it.
    // Marks and matches start and end on character boundaries, so every byte of
    // one character gets the same entries.
    let mut mark_at: Vec<Option<usize>> = vec![None; text.len()];
    for (i, mark) in marks.iter().enumerate().rev() {
        mark_at[mark.range.clone()].fill(Some(i));
    }
    let mut matched = vec![false; text.len()];
    for range in matches {
        matched[range.clone()].fill(true);
    }

    let mut job = LayoutJob::default();
    job.wrap.max_width = wrap_width;
    let mut start = 0;
    for end in 1..=text.len() {
        let same =
            end < text.len() && mark_at[end] == mark_at[start] && matched[end] == matched[start];
        if same {
            continue;
        }
        let mark = mark_at[start].map(|i| &marks[i]);
        job.append(
            &text[start..end],
            0.0,
            text_format(font.clone(), mark, matched[start]),
        );
        start = end;
    }
    job
}

fn text_format(font_id: FontId, mark: Option<&Mark>, matched: bool) -> TextFormat {
    let mut format = TextFormat {
        font_id,
        color: theme::TEXT_SECONDARY,
        ..TextFormat::default()
    };
    if let Some(mark) = mark {
        format.color = theme::TEXT;
        let width = if mark.exact { 2.0 } else { 1.0 };
        format.underline = Stroke::new(width, mark.color);
        if mark.strong {
            let strength = if mark.exact { 0.30 } else { 0.15 };
            format.background = mark.color.gamma_multiply(strength);
        }
    }
    if matched {
        // The search inverts the colors, so it stands apart from every field color.
        format.color = theme::BACKGROUND;
        format.background = theme::TEXT;
    }
    format
}

/// The part of `text` around `range`, with up to `context` characters on each
/// side and "…" where it was cut, and where `range` falls in the result.
pub fn snippet(text: &str, range: Range<usize>, context: usize) -> (String, Range<usize>) {
    let start = text[..range.start]
        .char_indices()
        .rev()
        .take(context)
        .last()
        .map_or(range.start, |(i, _)| i);
    let end = text[range.end..]
        .char_indices()
        .nth(context)
        .map_or(text.len(), |(i, _)| range.end + i);
    let before = if start > 0 { "…" } else { "" };
    let after = if end < text.len() { "…" } else { "" };
    let snippet = format!("{before}{}{after}", &text[start..end]);
    let offset = before.len() + range.start - start;
    (snippet, offset..offset + range.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "My team was great and well-run. It&#039;s much better, really.";

    #[test]
    fn finds_quotes_exactly_or_closely() {
        assert_eq!(find(TEXT, "team was great"), Found::Exact(3..17));
        assert!(
            matches!(find(TEXT, "my team was great..."), Found::Close(range) if range == (0..17))
        );
        assert!(matches!(find(TEXT, "it's much better"), Found::Close(_)));
        assert!(matches!(find(TEXT, "well‑run"), Found::Close(_)));
        // A quote saved before `label` cleaned its texts, in a cleaned text.
        assert!(matches!(
            find("It's much better", "It&#039;s much"),
            Found::Close(range) if range == (0..9)
        ));
        assert_eq!(find(TEXT, "it worked"), Found::Missing);
        assert_eq!(find(TEXT, ""), Found::Missing);
    }

    #[test]
    fn searches_ignoring_case() {
        let matches = search(TEXT, "BETTER");
        assert_eq!(matches.len(), 1);
        assert_eq!(matches[0], 47..53);
        assert!(search(TEXT, "  ").is_empty());
    }

    #[test]
    fn cuts_a_snippet_around_a_range() {
        let (snippet, range) = snippet(TEXT, 22..31, 5);
        assert_eq!(snippet, "… and well-run. It&#…");
        assert_eq!(&snippet[range], "well-run.");
    }
}
