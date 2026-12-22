//! Building blocks for grammars.
//!
//! A [`Combinator`] is a plain value describing the right-hand side of a
//! grammar rule. The functions in this module build them. You can write a whole
//! [`Grammar`](crate::Grammar) this way, or mix hand-built combinators with
//! fragments of textual notation using [`ebnf`] and [`abnf`].
//!
//! ```
//! use instaparse::{Grammar, Parser, combinators::*};
//!
//! let grammar = Grammar::from_iter([
//!     ("S", plus(alt([nt("Num"), nt("Word")]))),
//!     ("Num", regex("[0-9]+")),
//!     ("Word", ebnf("#'[a-z]+'")?),
//! ]);
//! let parser = Parser::from_grammar(grammar, "S")?;
//! assert_eq!(
//!     parser.parse("abc12").unwrap().to_string(),
//!     r#"[:S [:Word "abc"] [:Num "12"]]"#,
//! );
//! # Ok::<(), instaparse::GrammarError>(())
//! ```

use std::fmt::{self, Display as _, Write as _};

use smol_str::SmolStr;

pub use crate::abnf::{abnf, abnf_rules};
pub use crate::cfg::{ebnf, ebnf_rules};

/// A parsing expression: the right-hand side of a grammar rule, or a part of one.
///
/// Create one with the functions in [`combinators`](self). Its [`Display`]
/// implementation prints it in EBNF notation.
///
/// [`Display`]: fmt::Display
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Combinator {
    pub(crate) expr: Expr,
    pub(crate) hide: bool,
    pub(crate) hide_tag: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Expr {
    Epsilon,
    String(SmolStr),
    StringCi(SmolStr),
    Char { lo: u32, hi: u32 },
    Regex(SmolStr),
    Nt(SmolStr),
    Opt(Box<Combinator>),
    Plus(Box<Combinator>),
    Star(Box<Combinator>),
    Rep { min: u32, max: Option<u32>, inner: Box<Combinator> },
    Alt(Vec<Combinator>),
    Ord(Box<Combinator>, Box<Combinator>),
    Cat(Vec<Combinator>),
    Look(Box<Combinator>),
    Neg(Box<Combinator>),
}

impl From<Expr> for Combinator {
    fn from(expr: Expr) -> Self {
        Self { expr, hide: false, hide_tag: false }
    }
}

/// Matches the empty string.
pub fn epsilon() -> Combinator {
    Expr::Epsilon.into()
}

fn is_epsilon(c: &Combinator) -> bool {
    c.expr == Expr::Epsilon && !c.hide && !c.hide_tag
}

fn unary(inner: Combinator, make: impl FnOnce(Box<Combinator>) -> Expr) -> Combinator {
    if is_epsilon(&inner) { inner } else { make(Box::new(inner)).into() }
}

/// Zero or one, i.e. `inner?`.
pub fn opt(inner: Combinator) -> Combinator {
    unary(inner, Expr::Opt)
}

/// One or more, i.e. `inner+`.
pub fn plus(inner: Combinator) -> Combinator {
    unary(inner, Expr::Plus)
}

/// Zero or more, i.e. `inner*`.
pub fn star(inner: Combinator) -> Combinator {
    unary(inner, Expr::Star)
}

/// Between `min` and `max` repetitions; a `max` of `None` means unbounded.
///
/// EBNF has no notation for this, but ABNF does: `2*4'x'`.
///
/// # Panics
///
/// Panics if `max` is less than `min`.
pub fn rep(min: u32, max: impl Into<Option<u32>>, inner: Combinator) -> Combinator {
    let max = max.into();
    assert!(max.is_none_or(|max| min <= max), "rep: minimum exceeds maximum");
    unary(inner, |inner| Expr::Rep { min, max, inner })
}

/// Unordered choice, i.e. `a | b | c`. All alternatives are explored.
pub fn alt(choices: impl IntoIterator<Item = Combinator>) -> Combinator {
    let mut choices: Vec<_> = choices.into_iter().collect();
    if choices.iter().all(is_epsilon) {
        epsilon()
    } else if choices.len() == 1 {
        choices.remove(0)
    } else {
        Expr::Alt(choices).into()
    }
}

/// Ordered choice, i.e. `a / b / c`. Earlier alternatives are preferred.
///
/// Later alternatives are still explored if the preferred ones don't lead to a
/// complete parse, and they still show up in [`Parser::parses`](crate::Parser::parses).
pub fn ord(choices: impl IntoIterator<Item = Combinator>) -> Combinator {
    let mut kept: Vec<Combinator> = Vec::new();
    let mut seen_epsilon = false;
    for choice in choices {
        // Once epsilon has been tried, trying it again is pointless.
        if is_epsilon(&choice) {
            if seen_epsilon {
                continue;
            }
            seen_epsilon = true;
        }
        kept.push(choice);
    }
    let Some(last) = kept.pop() else { return epsilon() };
    kept.into_iter().rfold(last, |rest, first| Expr::Ord(Box::new(first), Box::new(rest)).into())
}

/// Concatenation, i.e. `a b c`.
pub fn cat(parts: impl IntoIterator<Item = Combinator>) -> Combinator {
    let mut parts: Vec<_> = parts.into_iter().filter(|c| !is_epsilon(c)).collect();
    match parts.len() {
        0 => epsilon(),
        1 => parts.remove(0),
        _ => Expr::Cat(parts).into(),
    }
}

/// Matches `s` literally.
pub fn string(s: impl Into<SmolStr>) -> Combinator {
    let s = s.into();
    if s.is_empty() { epsilon() } else { Expr::String(s).into() }
}

/// Matches `s`, ignoring case. The parse tree contains `s` as written in the
/// grammar, not as it appeared in the input.
pub fn string_ci(s: impl Into<SmolStr>) -> Combinator {
    let s = s.into();
    if s.is_empty() { epsilon() } else { Expr::StringCi(s).into() }
}

/// Matches exactly the character `c`.
pub fn unicode_char(c: char) -> Combinator {
    char_range(c, c)
}

/// Matches any one character whose code point lies in `lo..=hi`.
///
/// Bounds are `u32` code points (a `char` converts), so that ranges which
/// begin or end inside the surrogate block can be expressed, as ABNF allows.
///
/// # Panics
///
/// Panics if `lo` is greater than `hi`.
pub fn char_range(lo: impl Into<u32>, hi: impl Into<u32>) -> Combinator {
    let (lo, hi) = (lo.into(), hi.into());
    assert!(lo <= hi, "char_range: minimum exceeds maximum");
    Expr::Char { lo, hi }.into()
}

/// Matches a regular expression at the current position.
///
/// The syntax is that of the [`fancy_regex`] crate: everything the `regex`
/// crate supports, plus lookaround and backreferences. The pattern only sees
/// the text from the current position on, so lookbehind and `\b` can't inspect
/// what other parts of the grammar have matched before it. It is checked when a [`Parser`](crate::Parser) is built from the grammar.
pub fn regex(pattern: impl Into<SmolStr>) -> Combinator {
    let pattern = pattern.into();
    if pattern.is_empty() { epsilon() } else { Expr::Regex(pattern).into() }
}

/// Refers to the rule called `name`.
pub fn nt(name: impl Into<SmolStr>) -> Combinator {
    Expr::Nt(name.into()).into()
}

/// Positive lookahead, i.e. `&inner`: succeeds without consuming input if
/// `inner` matches here.
pub fn look(inner: Combinator) -> Combinator {
    Expr::Look(Box::new(inner)).into()
}

/// Negative lookahead, i.e. `!inner`: succeeds without consuming input if
/// `inner` does not match here.
pub fn neg(inner: Combinator) -> Combinator {
    Expr::Neg(Box::new(inner)).into()
}

/// Hides whatever `inner` matches from the parse tree, i.e. `<inner>`.
pub fn hide(mut inner: Combinator) -> Combinator {
    inner.hide = true;
    inner
}

/// Hides the tag of a rule, splicing its content into the parent node.
/// Wrap it around the entire right-hand side; it is what `<rule> = ...` means.
pub fn hide_tag(mut inner: Combinator) -> Combinator {
    inner.hide_tag = true;
    inner
}

impl Combinator {
    pub(crate) fn children(&self) -> &[Combinator] {
        match &self.expr {
            Expr::Opt(c) | Expr::Plus(c) | Expr::Star(c) | Expr::Look(c) | Expr::Neg(c) => {
                std::slice::from_ref(c)
            }
            Expr::Rep { inner, .. } => std::slice::from_ref(inner),
            Expr::Alt(cs) | Expr::Cat(cs) => cs,
            _ => &[],
        }
    }

    /// Calls `f` with the name of every rule referred to.
    pub(crate) fn for_each_nt(&self, f: &mut impl FnMut(&SmolStr)) {
        match &self.expr {
            Expr::Nt(name) => f(name),
            Expr::Ord(a, b) => {
                a.for_each_nt(f);
                b.for_each_nt(f);
            }
            _ => self.children().iter().for_each(|c| c.for_each_nt(f)),
        }
    }

    /// Whether there is a regular expression in here, not following rules.
    pub(crate) fn has_regex(&self) -> bool {
        match &self.expr {
            Expr::Regex(_) => true,
            Expr::Ord(a, b) => a.has_regex() || b.has_regex(),
            _ => self.children().iter().any(Self::has_regex),
        }
    }

    /// Applies `f` to each direct child.
    fn map_children(self, f: &mut impl FnMut(Combinator) -> Combinator) -> Combinator {
        let mut b = |c: Box<Combinator>| Box::new(f(*c));
        let expr = match self.expr {
            Expr::Opt(c) => Expr::Opt(b(c)),
            Expr::Plus(c) => Expr::Plus(b(c)),
            Expr::Star(c) => Expr::Star(b(c)),
            Expr::Look(c) => Expr::Look(b(c)),
            Expr::Neg(c) => Expr::Neg(b(c)),
            Expr::Rep { min, max, inner } => Expr::Rep { min, max, inner: b(inner) },
            Expr::Ord(x, y) => {
                let x = b(x);
                Expr::Ord(x, b(y))
            }
            Expr::Alt(cs) => Expr::Alt(cs.into_iter().map(f).collect()),
            Expr::Cat(cs) => Expr::Cat(cs.into_iter().map(f).collect()),
            leaf => leaf,
        };
        Combinator { expr, ..self }
    }

    /// Recursively undoes [`hide`].
    pub(crate) fn unhide_content(mut self) -> Combinator {
        self.hide = false;
        self.map_children(&mut Combinator::unhide_content)
    }

    pub(crate) fn set_string_ci(&mut self, ci: bool) {
        match &mut self.expr {
            Expr::String(s) if ci => self.expr = Expr::StringCi(std::mem::take(s)),
            Expr::StringCi(s) if !ci => self.expr = Expr::String(std::mem::take(s)),
            Expr::Opt(c) | Expr::Plus(c) | Expr::Star(c) | Expr::Look(c) | Expr::Neg(c) => {
                c.set_string_ci(ci);
            }
            Expr::Rep { inner, .. } => inner.set_string_ci(ci),
            Expr::Alt(cs) | Expr::Cat(cs) => cs.iter_mut().for_each(|c| c.set_string_ci(ci)),
            Expr::Ord(a, b) => {
                a.set_string_ci(ci);
                b.set_string_ci(ci);
            }
            _ => {}
        }
    }

    /// Makes all string literals in this expression case-insensitive, or all
    /// of them case-sensitive.
    pub fn with_string_ci(mut self, case_insensitive: bool) -> Combinator {
        self.set_string_ci(case_insensitive);
        self
    }

    /// Inserts `ws` in front of every token.
    pub(crate) fn with_whitespace(self, ws: &Combinator) -> Combinator {
        match self.expr {
            Expr::String(_) | Expr::StringCi(_) | Expr::Regex(_) | Expr::Char { .. } => {
                let hide_tag = self.hide_tag;
                let token = Combinator { hide_tag: false, ..self };
                Combinator { hide_tag, ..cat([ws.clone(), token]) }
            }
            _ => self.map_children(&mut |c| c.with_whitespace(ws)),
        }
    }

    /// Rust source text that rebuilds this value. Used by `defparser!`.
    #[doc(hidden)]
    pub fn to_rust_source(&self, path: &str) -> String {
        let list = |cs: &[Combinator]| {
            let items: Vec<_> = cs.iter().map(|c| c.to_rust_source(path)).collect();
            format!("[{}]", items.join(", "))
        };
        let one =
            |name: &str, c: &Combinator| format!("{path}::{name}({})", c.to_rust_source(path));
        let mut s = match &self.expr {
            Expr::Epsilon => format!("{path}::epsilon()"),
            Expr::String(s) => format!("{path}::string({:?})", s.as_str()),
            Expr::StringCi(s) => format!("{path}::string_ci({:?})", s.as_str()),
            Expr::Char { lo, hi } => format!("{path}::char_range({lo}u32, {hi}u32)"),
            Expr::Regex(p) => format!("{path}::raw_regex({:?})", p.as_str()),
            Expr::Nt(n) => format!("{path}::nt({:?})", n.as_str()),
            Expr::Opt(c) => one("opt", c),
            Expr::Plus(c) => one("plus", c),
            Expr::Star(c) => one("star", c),
            Expr::Look(c) => one("look", c),
            Expr::Neg(c) => one("neg", c),
            Expr::Rep { min, max, inner } => {
                format!("{path}::rep({min}u32, {max:?}, {})", inner.to_rust_source(path))
            }
            Expr::Alt(cs) => format!("{path}::alt({})", list(cs)),
            Expr::Cat(cs) => format!("{path}::cat({})", list(cs)),
            Expr::Ord(a, b) => {
                format!("{path}::ord([{}, {}])", a.to_rust_source(path), b.to_rust_source(path))
            }
        };
        if self.hide {
            s = format!("{path}::hide({s})");
        }
        if self.hide_tag {
            s = format!("{path}::hide_tag({s})");
        }
        s
    }
}

/// Like [`regex`], but keeps an empty pattern as a regular expression that
/// contributes `""` to the tree, which is what `#''` means in a grammar.
#[doc(hidden)]
pub fn raw_regex(pattern: impl Into<SmolStr>) -> Combinator {
    Expr::Regex(pattern.into()).into()
}

// ---------------------------------------------------------------------------
// Printing

impl fmt::Display for Combinator {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.hide {
            f.write_char('<')?;
            self.expr.fmt(f)?;
            f.write_char('>')
        } else {
            self.expr.fmt(f)
        }
    }
}

impl fmt::Display for Expr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let is_alt = |c: &Combinator| matches!(c.expr, Expr::Alt(_));
        let is_ord = |c: &Combinator| matches!(c.expr, Expr::Ord(..));
        let is_choice = |c: &Combinator| is_alt(c) || is_ord(c);
        // `&` and `!` apply to everything up to the end of a repetition, and
        // can't be stacked.
        let is_compound = |c: &Combinator| {
            is_choice(c) || matches!(c.expr, Expr::Cat(_) | Expr::Look(_) | Expr::Neg(_))
        };
        match self {
            Expr::Epsilon => f.write_char('ε'),
            Expr::String(s) | Expr::StringCi(s) => write_quoted(f, s),
            Expr::Char { lo, hi } => write_char_range(f, *lo, *hi),
            Expr::Regex(p) => write_regex(f, p),
            Expr::Nt(name) => f.write_str(name),
            Expr::Opt(c) => write!(f, "{}?", Paren(c, is_compound(c))),
            Expr::Plus(c) => write!(f, "{}+", Paren(c, is_compound(c))),
            Expr::Star(c) => write!(f, "{}*", Paren(c, is_compound(c))),
            Expr::Rep { min, max, inner } => {
                write!(f, "{}{{{min}", Paren(inner, is_compound(inner)))?;
                match max {
                    Some(max) if max == min => f.write_str("}"),
                    Some(max) => write!(f, ",{max}}}"),
                    None => f.write_str(",}"),
                }
            }
            Expr::Look(c) => write!(f, "&{}", Paren(c, is_compound(c))),
            Expr::Neg(c) => write!(f, "!{}", Paren(c, is_compound(c))),
            Expr::Ord(a, b) => write!(f, "{} / {}", Paren(a, is_alt(a)), Paren(b, is_alt(b))),
            Expr::Alt(cs) => write_joined(f, cs, " | ", is_ord),
            Expr::Cat(cs) => write_joined(f, cs, " ", is_choice),
        }
    }
}

struct Paren<'a>(&'a Combinator, bool);

impl fmt::Display for Paren<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // `<...>` already groups, so hidden parts never need parentheses.
        if self.1 && !self.0.hide { write!(f, "({})", self.0) } else { self.0.fmt(f) }
    }
}

fn write_joined(
    f: &mut fmt::Formatter<'_>,
    parts: &[Combinator],
    separator: &str,
    needs_paren: impl Fn(&Combinator) -> bool,
) -> fmt::Result {
    for (i, part) in parts.iter().enumerate() {
        if i > 0 {
            f.write_str(separator)?;
        }
        Paren(part, needs_paren(part)).fmt(f)?;
    }
    Ok(())
}

/// Writes `s` as a double-quoted literal, escaped the way grammars expect.
pub(crate) fn write_quoted(f: &mut impl fmt::Write, s: &str) -> fmt::Result {
    f.write_char('"')?;
    for c in s.chars() {
        match c {
            '"' => f.write_str("\\\"")?,
            '\\' => f.write_str("\\\\")?,
            '\n' => f.write_str("\\n")?,
            '\t' => f.write_str("\\t")?,
            '\r' => f.write_str("\\r")?,
            '\u{c}' => f.write_str("\\f")?,
            '\u{8}' => f.write_str("\\b")?,
            c => f.write_char(c)?,
        }
    }
    f.write_char('"')
}

pub(crate) fn write_regex(f: &mut impl fmt::Write, pattern: &str) -> fmt::Result {
    f.write_str("#\"")?;
    let mut escaped = false;
    for c in pattern.chars() {
        match c {
            '\n' => f.write_str("\\n")?,
            '\r' => f.write_str("\\r")?,
            '\t' => f.write_str("\\t")?,
            '\u{c}' => f.write_str("\\f")?,
            '"' if !escaped => f.write_str("\\\"")?,
            c => f.write_char(c)?,
        }
        escaped = c == '\\' && !escaped;
    }
    f.write_char('"')
}

pub(crate) fn write_char_range(f: &mut impl fmt::Write, lo: u32, hi: u32) -> fmt::Result {
    if lo == hi { write!(f, "%x{lo:04x}") } else { write!(f, "%x{lo:04x}-{hi:04x}") }
}
