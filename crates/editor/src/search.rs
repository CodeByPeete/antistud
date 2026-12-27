use std::ops::Range;

use ldraw::{Change, Document, Edit};

/// A place in the text: a line, and a byte in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Mark {
    /// The position of the line.
    pub line: usize,
    /// The byte in its text.
    pub column: usize,
}

/// The text between two places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Span {
    /// Where it begins.
    pub start: Mark,
    /// The place behind it.
    pub end: Mark,
}

impl Span {
    /// Nothing but a place for the cursor.
    pub const fn at(line: usize, column: usize) -> Self {
        let place = Mark { line, column };
        Self { start: place, end: place }
    }

    /// A piece of one line.
    pub const fn within(line: usize, columns: Range<usize>) -> Self {
        Self { start: Mark { line, column: columns.start }, end: Mark { line, column: columns.end } }
    }
}

/// What to find in a text, and what to put there.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    /// The text to find, inside of one line.
    pub find: String,
    /// The text to put there.
    pub replacement: String,
    /// Whether capital and small letters are different.
    pub exact_case: bool,
    /// Whether to look towards the beginning.
    pub backward: bool,
    /// The only lines to look at.
    pub within: Option<Range<usize>>,
}

impl Query {
    /// The next match behind some text, or before it. The last match has no next one.
    pub fn next(&self, document: &Document, from: Span) -> Option<Span> {
        let lines = self.lines(document);
        if self.find.is_empty() {
            return None;
        }
        let matches = |line: usize| document.line_at(line).map_or_else(Vec::new, |found| self.matches(found.text()));
        if self.backward {
            let last = (from.start.line + 1).min(lines.end);
            return (lines.start..last).rev().find_map(|line| {
                let is_before = |found: &Range<usize>| line < from.start.line || found.end <= from.start.column;
                Some(Span::within(line, matches(line).into_iter().rfind(is_before)?))
            });
        }
        (from.end.line.max(lines.start)..lines.end).find_map(|line| {
            let is_behind = |found: &Range<usize>| line > from.end.line || found.start >= from.end.column;
            Some(Span::within(line, matches(line).into_iter().find(is_behind)?))
        })
    }

    /// Where to go on when there is no next match, so that the next search begins again.
    pub fn restart(&self, document: &Document) -> Span {
        let lines = self.lines(document);
        if !self.backward {
            return Span::at(lines.start, 0);
        }
        let last = lines.end.saturating_sub(1);
        Span::at(last, document.line_at(last).map_or(0, |line| line.text().len()))
    }

    /// Whether some text is a match.
    pub fn is_match(&self, document: &Document, span: Span) -> bool {
        let line = document.line_at(span.start.line).filter(|_| span.start.line == span.end.line);
        let text = line.and_then(|line| line.text().get(span.start.column..span.end.column));
        text.is_some_and(|text| self.match_at(text) == Some(text.len()))
    }

    /// Replaces every match, and says how many there are. What is put there isn't searched again.
    pub fn replace_all(&self, document: &Document) -> (Edit, usize) {
        let lines = self.lines(document);
        let mut count = 0;
        let changed = document.lines().skip(lines.start).take(lines.len()).filter_map(|line| {
            let matches = self.matches(line.text());
            let mut text = String::new();
            let mut done = 0;
            for found in &matches {
                text.push_str(&line.text()[done..found.start]);
                text.push_str(&self.replacement);
                done = found.end;
            }
            count += matches.len();
            (!matches.is_empty()).then(|| Change::Replace(line.id(), text + &line.text()[done..]))
        });
        (changed.collect(), count)
    }

    fn lines(&self, document: &Document) -> Range<usize> {
        let all = 0..document.len();
        self.within.as_ref().map_or(all.clone(), |own| own.start.min(all.end)..own.end.min(all.end))
    }

    /// All matches in a line that don't overlap.
    fn matches(&self, text: &str) -> Vec<Range<usize>> {
        let mut found = Vec::new();
        let mut at = 0;
        while let Some(first) = text[at..].chars().next() {
            match self.match_at(&text[at..]).filter(|length| *length > 0) {
                Some(length) => {
                    found.push(at..at + length);
                    at += length;
                }
                None => at += first.len_utf8(),
            }
        }
        found
    }

    /// The length of a match at the beginning of a text.
    fn match_at(&self, text: &str) -> Option<usize> {
        if self.exact_case {
            return text.starts_with(&self.find).then_some(self.find.len());
        }
        let mut rest = text.char_indices();
        for wanted in self.find.chars() {
            let (_, letter) = rest.next()?;
            if letter != wanted && !letter.to_lowercase().eq(wanted.to_lowercase()) {
                return None;
            }
        }
        Some(rest.next().map_or(text.len(), |(at, _)| at))
    }
}
