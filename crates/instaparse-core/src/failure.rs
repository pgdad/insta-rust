//! Parse failures and how they are reported.

use std::fmt::{self, Write as _};

use smol_str::SmolStr;

use crate::combinators::{write_char_range, write_quoted, write_regex};

/// Describes why, and where, a text could not be parsed.
///
/// The position is that of the furthest point the parser reached. Printing a
/// `Failure` shows the offending line, a marker, and what was expected there:
///
/// ```
/// # use instaparse::Parser;
/// let parser = Parser::new("S = 'a'+ 'b'").unwrap();
/// let failure = parser.parse("aac").unwrap_err();
/// assert_eq!((failure.line(), failure.column()), (1, 3));
/// assert_eq!(failure.to_string(), "\
/// Parse error at line 1, column 3:
/// aac
///   ^
/// Expected one of:
/// \"b\" (followed by end-of-string)
/// \"a\"");
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
    index: usize,
    line: usize,
    column: usize,
    text: String,
    reasons: Vec<Reason>,
}

/// One thing that would have allowed the parse to continue.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Reason {
    /// What the parser was looking for.
    pub expected: Expected,
    /// Whether it also had to extend to the end of the text.
    pub full: bool,
}

/// What a parser was looking for when it failed.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Expected {
    /// A literal string.
    String(SmolStr),
    /// A match for a regular expression.
    Regex(SmolStr),
    /// A character with a code point in this inclusive range.
    CharRange(u32, u32),
    /// Anything but this expression (negative lookahead).
    Not(String),
    /// The end of the text.
    EndOfString,
}

impl Failure {
    pub(crate) fn new(source: &str, index: usize, reasons: Vec<Reason>) -> Self {
        // CRLF and lone CR both count as one line break.
        let before = normalize_newlines(&source[..index]);
        let line = before.matches('\n').count() + 1;
        let current = &before[before.rfind('\n').map_or(0, |i| i + 1)..];
        let rest = &source[index..];
        // A failure between CR and LF has the line's end right behind it.
        let rest_of_line = &rest[..rest.find(['\r', '\n']).unwrap_or(rest.len())];
        Self {
            index,
            line,
            column: current.chars().count() + 1,
            text: format!("{current}{rest_of_line}"),
            reasons,
        }
    }

    /// Byte offset of the failure in the parsed text.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Line of the failure, counting from 1.
    pub fn line(&self) -> usize {
        self.line
    }

    /// Column of the failure in characters, counting from 1.
    pub fn column(&self) -> usize {
        self.column
    }

    /// The line of text containing the failure, without its line break.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The distinct things that were expected at this position.
    pub fn reasons(&self) -> &[Reason] {
        &self.reasons
    }
}

fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "Parse error at line {}, column {}:", self.line, self.column)?;
        writeln!(f, "{}", self.text)?;
        // Keep tabs so that the marker lines up with the text.
        for c in self.text.chars().take(self.column - 1) {
            f.write_char(if c.is_whitespace() { c } else { ' ' })?;
        }
        f.write_char('^')?;
        match self.reasons.len() {
            0 => return Ok(()),
            1 => f.write_str("\nExpected:")?,
            _ => f.write_str("\nExpected one of:")?,
        }
        let (full, partial): (Vec<_>, Vec<_>) = self.reasons.iter().partition(|r| r.full);
        for reason in full.into_iter().chain(partial) {
            write!(f, "\n{reason}")?;
        }
        Ok(())
    }
}

impl std::error::Error for Failure {}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.expected.fmt(f)?;
        if self.full { f.write_str(" (followed by end-of-string)") } else { Ok(()) }
    }
}

impl fmt::Display for Expected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::String(s) => write_quoted(f, s),
            Self::Regex(p) => write_regex(f, p),
            Self::CharRange(lo, hi) => write_char_range(f, *lo, *hi),
            Self::Not(expr) => write!(f, "NOT {expr}"),
            Self::EndOfString => f.write_str("end-of-string"),
        }
    }
}
