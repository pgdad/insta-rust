//! Lowers a [`Grammar`] to a compact, index-based form for the engine.
//!
//! Structurally equal expressions share one [`ExprId`], so the engine never
//! does the same work twice for the same position. Expressions with regular
//! expressions are the exception, as in the original. If they were shared,
//! `#'a*' #'a*'` would wait for the same result twice, without ever noticing
//! that the second one fails to reach the end of the text.

use std::sync::Arc;

use fancy_regex::{Regex, RegexBuilder};
use rustc_hash::FxHashMap;
use smol_str::SmolStr;

use crate::combinators::{self as c, Combinator, Expr};
use crate::grammar::{Grammar, GrammarError};

pub(crate) type ExprId = u32;
pub(crate) type RuleId = u32;

#[derive(Debug)]
pub(crate) struct Compiled {
    pub exprs: Vec<Node>,
    pub rules: Vec<Rule>,
    names: FxHashMap<SmolStr, RuleId>,
}

#[derive(Debug)]
pub(crate) struct Node {
    pub op: Op,
    pub hide: bool,
    pub reduction: Option<Reduction>,
}

/// What to do with the result of a rule's right-hand side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Reduction {
    /// Splice the content into the parent.
    Raw,
    /// Wrap the content in a node named after the rule.
    Tag(RuleId),
}

#[derive(Debug)]
pub(crate) struct Rule {
    pub name: SmolStr,
    /// The rule's right-hand side.
    pub body: ExprId,
    /// A reference to this rule.
    pub reference: ExprId,
    /// For `header chunk*` and `header chunk+`: everything but the last part.
    pub header: Option<ExprId>,
}

#[derive(Debug)]
pub(crate) enum Op {
    Epsilon,
    String(SmolStr),
    StringCi(SmolStr),
    Char { lo: u32, hi: u32 },
    Regex { source: SmolStr, matcher: Arc<Regex> },
    Nt(RuleId),
    Opt(ExprId),
    Plus(ExprId),
    Star(ExprId),
    Rep { min: u32, max: Option<u32>, inner: ExprId },
    Alt(Box<[ExprId]>),
    Ord(ExprId, ExprId),
    Cat(Box<[ExprId]>),
    Look(ExprId),
    Neg(ExprId),
}

impl Compiled {
    pub fn new(grammar: &Grammar) -> Result<Self, GrammarError> {
        grammar.check()?;
        let names = (0..).zip(grammar.rules.keys()).map(|(i, name)| (name.clone(), i)).collect();
        let mut builder = Builder {
            compiled: Compiled { exprs: Vec::new(), rules: Vec::new(), names },
            interned: FxHashMap::default(),
            matchers: FxHashMap::default(),
        };
        for (id, (name, rule)) in (0..).zip(&grammar.rules) {
            let reduction = if rule.hide_tag { Reduction::Raw } else { Reduction::Tag(id) };
            let body = builder.add(rule, Some(reduction))?;
            let reference = builder.add(&c::nt(name.clone()), None)?;
            let header = match &rule.expr {
                Expr::Cat(parts) => {
                    Some(builder.add(&c::cat(parts[..parts.len() - 1].iter().cloned()), None)?)
                }
                _ => None,
            };
            builder.compiled.rules.push(Rule { name: name.clone(), body, reference, header });
        }
        Ok(builder.compiled)
    }

    pub fn rule(&self, name: &str) -> Option<&Rule> {
        self.names.get(name).map(|&id| &self.rules[id as usize])
    }

    pub fn expr(&self, id: ExprId) -> &Node {
        &self.exprs[id as usize]
    }

    /// Rebuilds the combinator for `id`, for printing.
    pub fn decompile(&self, id: ExprId) -> Combinator {
        let node = self.expr(id);
        let boxed = |id: &ExprId| Box::new(self.decompile(*id));
        let list = |ids: &[ExprId]| ids.iter().map(|&id| self.decompile(id)).collect();
        let expr = match &node.op {
            Op::Epsilon => Expr::Epsilon,
            Op::String(s) => Expr::String(s.clone()),
            Op::StringCi(s) => Expr::StringCi(s.clone()),
            Op::Char { lo, hi } => Expr::Char { lo: *lo, hi: *hi },
            Op::Regex { source, .. } => Expr::Regex(source.clone()),
            Op::Nt(rule) => Expr::Nt(self.rules[*rule as usize].name.clone()),
            Op::Opt(e) => Expr::Opt(boxed(e)),
            Op::Plus(e) => Expr::Plus(boxed(e)),
            Op::Star(e) => Expr::Star(boxed(e)),
            Op::Rep { min, max, inner } => Expr::Rep { min: *min, max: *max, inner: boxed(inner) },
            Op::Alt(es) => Expr::Alt(list(es)),
            Op::Ord(a, b) => Expr::Ord(boxed(a), boxed(b)),
            Op::Cat(es) => Expr::Cat(list(es)),
            Op::Look(e) => Expr::Look(boxed(e)),
            Op::Neg(e) => Expr::Neg(boxed(e)),
        };
        Combinator { hide: node.hide, ..expr.into() }
    }
}

struct Builder {
    compiled: Compiled,
    interned: FxHashMap<(Combinator, Option<Reduction>), ExprId>,
    matchers: FxHashMap<SmolStr, Arc<Regex>>,
}

impl Builder {
    fn add(
        &mut self,
        c: &Combinator,
        reduction: Option<Reduction>,
    ) -> Result<ExprId, GrammarError> {
        let key = (!c.has_regex()).then(|| (c.clone(), reduction));
        if let Some(&id) = key.as_ref().and_then(|key| self.interned.get(key)) {
            return Ok(id);
        }
        let op = match &c.expr {
            Expr::Epsilon => Op::Epsilon,
            Expr::String(s) => Op::String(s.clone()),
            Expr::StringCi(s) => Op::StringCi(s.clone()),
            Expr::Char { lo, hi } => Op::Char { lo: *lo, hi: *hi },
            Expr::Regex(p) => Op::Regex { source: p.clone(), matcher: self.matcher(p)? },
            Expr::Nt(name) => Op::Nt(self.compiled.names[name]),
            Expr::Opt(e) => Op::Opt(self.add(e, None)?),
            Expr::Plus(e) => Op::Plus(self.add(e, None)?),
            Expr::Star(e) => Op::Star(self.add(e, None)?),
            Expr::Rep { min, max, inner } => {
                Op::Rep { min: *min, max: *max, inner: self.add(inner, None)? }
            }
            Expr::Alt(cs) => Op::Alt(self.add_all(cs)?),
            Expr::Cat(cs) => Op::Cat(self.add_all(cs)?),
            Expr::Ord(a, b) => Op::Ord(self.add(a, None)?, self.add(b, None)?),
            Expr::Look(e) => Op::Look(self.add(e, None)?),
            Expr::Neg(e) => Op::Neg(self.add(e, None)?),
        };
        let id = self.compiled.exprs.len() as ExprId;
        self.compiled.exprs.push(Node { op, hide: c.hide, reduction });
        if let Some(key) = key {
            self.interned.insert(key, id);
        }
        Ok(id)
    }

    fn matcher(&mut self, pattern: &SmolStr) -> Result<Arc<Regex>, GrammarError> {
        if let Some(matcher) = self.matchers.get(pattern) {
            return Ok(matcher.clone());
        }
        let matcher = Arc::new(compile_regex(pattern)?);
        self.matchers.insert(pattern.clone(), matcher.clone());
        Ok(matcher)
    }

    fn add_all(&mut self, cs: &[Combinator]) -> Result<Box<[ExprId]>, GrammarError> {
        cs.iter().map(|c| self.add(c, None)).collect()
    }
}

/// Compiles `pattern` so that it only matches at the start of its input.
fn compile_regex(pattern: &str) -> Result<Regex, GrammarError> {
    let error = |source| GrammarError::InvalidRegex {
        pattern: pattern.to_owned(),
        source: Box::new(source),
    };
    let compile = |pattern: &str| RegexBuilder::new(pattern).backtrack_limit(usize::MAX).build();
    // Check it on its own first: `a)(b` must not become valid by being wrapped.
    compile(pattern).map_err(error)?;
    compile(&format!(r"\A(?:{pattern})"))
        // A trailing `(?x) # comment` swallows the closing parenthesis.
        .or_else(|_| compile(&format!("\\A(?:{pattern}\n)")))
        .map_err(error)
}
