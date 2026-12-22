//! Grammars (ordered maps of rules) and the errors found while building them.

use std::fmt;

use indexmap::IndexMap;
use smol_str::SmolStr;

use crate::combinators::{Combinator, cat, hide, nt, opt};
use crate::failure::Failure;

/// An ordered collection of named rules.
///
/// Build one from `(name, combinator)` pairs with [`FromIterator`], or from
/// text with [`ebnf_rules`](crate::combinators::ebnf_rules) and
/// [`abnf_rules`](crate::combinators::abnf_rules). `Grammar` implements
/// [`Extend`], so grammars can be merged; later rules replace earlier ones of
/// the same name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grammar {
    pub(crate) rules: IndexMap<SmolStr, Combinator>,
}

impl Grammar {
    /// Creates an empty grammar.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a rule, replacing any existing rule of that name.
    pub fn insert(&mut self, name: impl Into<SmolStr>, rule: Combinator) -> &mut Self {
        self.rules.insert(name.into(), rule);
        self
    }

    /// The right-hand side of the rule called `name`.
    pub fn get(&self, name: &str) -> Option<&Combinator> {
        self.rules.get(name)
    }

    /// Whether there is a rule called `name`.
    pub fn contains(&self, name: &str) -> bool {
        self.rules.contains_key(name)
    }

    /// Iterates over the rules in definition order.
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (&str, &Combinator)> {
        self.rules.iter().map(|(name, rule)| (name.as_str(), rule))
    }

    /// The number of rules.
    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// Whether the grammar has no rules.
    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Makes all string literals case-insensitive, or all of them case-sensitive.
    pub fn with_string_ci(self, case_insensitive: bool) -> Self {
        self.map_rules(|rule| rule.with_string_ci(case_insensitive))
    }

    /// Fails if any rule refers to a rule that doesn't exist.
    pub(crate) fn check(&self) -> Result<(), GrammarError> {
        let mut missing: Option<SmolStr> = None;
        for rule in self.rules.values() {
            rule.for_each_nt(&mut |name| {
                if missing.is_none() && !self.rules.contains_key(name) {
                    missing = Some(name.clone());
                }
            });
        }
        match missing {
            Some(name) => Err(GrammarError::UndefinedRule(name.into())),
            None => Ok(()),
        }
    }

    pub(crate) fn map_rules(&self, f: impl Fn(Combinator) -> Combinator) -> Grammar {
        self.iter().map(|(name, rule)| (name, f(rule.clone()))).collect()
    }

    /// Allows `ws` (starting at rule `ws_start`) in front of every token, and
    /// after the rule `start`.
    pub(crate) fn auto_whitespace(
        &self,
        start: &str,
        ws: &Grammar,
        ws_start: &str,
    ) -> Result<Grammar, GrammarError> {
        let mut ws = ws.clone();
        if let Some(rule) = ws.rules.get_mut(ws_start) {
            rule.hide_tag = true;
        }
        let ws_ref = hide(opt(nt(ws_start)));
        let mut result = self.map_rules(|rule| rule.with_whitespace(&ws_ref));
        if let Some(rule) = result.rules.get_mut(start) {
            let hide_tag = std::mem::take(&mut rule.hide_tag);
            *rule = Combinator { hide_tag, ..cat([rule.clone(), ws_ref]) };
        }
        for (name, rule) in ws.rules {
            if self.contains(&name) {
                return Err(GrammarError::WhitespaceConflict(name.into()));
            }
            result.rules.insert(name, rule);
        }
        Ok(result)
    }

    pub(crate) fn fmt_starting_with(&self, f: &mut fmt::Formatter<'_>, start: &str) -> fmt::Result {
        let first = self.rules.get_key_value(start);
        let rest = self.rules.iter().filter(|(name, _)| *name != start);
        for (i, (name, rule)) in first.into_iter().chain(rest).enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            if rule.hide_tag {
                write!(f, "<{name}> = {rule}")?
            } else {
                write!(f, "{name} = {rule}")?
            }
        }
        Ok(())
    }
}

/// Prints the rules in EBNF notation, one per line.
impl fmt::Display for Grammar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.fmt_starting_with(f, self.rules.first().map_or("", |(name, _)| name))
    }
}

impl<K: Into<SmolStr>> FromIterator<(K, Combinator)> for Grammar {
    fn from_iter<I: IntoIterator<Item = (K, Combinator)>>(iter: I) -> Self {
        let mut grammar = Self::new();
        grammar.extend(iter);
        grammar
    }
}

impl<K: Into<SmolStr>> Extend<(K, Combinator)> for Grammar {
    fn extend<I: IntoIterator<Item = (K, Combinator)>>(&mut self, iter: I) {
        self.rules.extend(iter.into_iter().map(|(name, rule)| (name.into(), rule)));
    }
}

impl IntoIterator for Grammar {
    type Item = (SmolStr, Combinator);
    type IntoIter = indexmap::map::IntoIter<SmolStr, Combinator>;

    fn into_iter(self) -> Self::IntoIter {
        self.rules.into_iter()
    }
}

/// Why a grammar could not be turned into a [`Parser`](crate::Parser).
#[derive(Debug)]
#[non_exhaustive]
pub enum GrammarError {
    /// The grammar text is malformed.
    Syntax(Box<Failure>),
    /// A rule is used on a right-hand side, but never defined.
    UndefinedRule(String),
    /// The requested start rule doesn't exist.
    UnknownStart(String),
    /// A regular expression doesn't compile.
    InvalidRegex {
        /// The offending pattern.
        pattern: String,
        /// The error reported by the regex engine.
        source: Box<fancy_regex::Error>,
    },
    /// A string literal contains an invalid escape sequence.
    InvalidString(String),
    /// An ABNF number or range is out of bounds or reversed.
    InvalidNumber(String),
    /// The grammar and its whitespace parser both define this rule.
    WhitespaceConflict(String),
    /// The grammar file could not be read.
    Io(std::io::Error),
}

impl fmt::Display for GrammarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax(failure) => write!(f, "error parsing grammar specification:\n{failure}"),
            Self::UndefinedRule(name) => write!(
                f,
                "`{name}` occurs on the right-hand side of the grammar, but not on the left"
            ),
            Self::UnknownStart(name) => write!(f, "start rule `{name}` is not defined"),
            Self::InvalidRegex { pattern, source } => {
                write!(f, "invalid regular expression `{pattern}`: {source}")
            }
            Self::InvalidString(message) => write!(f, "invalid string literal: {message}"),
            Self::InvalidNumber(message) => write!(f, "invalid number: {message}"),
            Self::WhitespaceConflict(name) => {
                write!(f, "rule `{name}` is defined by both the grammar and its whitespace parser")
            }
            Self::Io(error) => write!(f, "cannot read grammar: {error}"),
        }
    }
}

impl std::error::Error for GrammarError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Syntax(failure) => Some(failure),
            Self::InvalidRegex { source, .. } => Some(source),
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<std::io::Error> for GrammarError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}
