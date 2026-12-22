//! Parsers and their options.

use std::fmt;
use std::path::Path;
use std::str::FromStr;
use std::sync::{Arc, LazyLock, OnceLock};

use smol_str::SmolStr;

use crate::combinators::Combinator;
use crate::compile::{Compiled, Op, Reduction, Rule};
use crate::engine::{Engine, Outcome};
use crate::failure::Failure;
use crate::grammar::{Grammar, GrammarError};
use crate::trace::{TraceEvent, Tracer};
use crate::tree::{Element, FAILURE_TAG, Node, OutputFormat, Span, Tree};
use crate::{abnf, cfg};

/// The notation a textual grammar is written in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum InputFormat {
    /// Extended Backus-Naur form, in instaparse's flexible dialect.
    #[default]
    Ebnf,
    /// Augmented Backus-Naur form, as used by RFCs, with instaparse's extensions.
    Abnf,
}

/// What counts as whitespace for [`ParserBuilder::auto_whitespace`].
#[derive(Clone, Debug)]
pub enum AutoWhitespace {
    /// `whitespace = #'\s+'`
    Standard,
    /// `whitespace = #'[,\s]+'`
    Comma,
    /// Anything the given parser accepts. It should not accept the empty
    /// string, and should consume all adjacent whitespace at once.
    Custom(Parser),
}

impl From<Parser> for AutoWhitespace {
    fn from(parser: Parser) -> Self {
        Self::Custom(parser)
    }
}

impl From<&Parser> for AutoWhitespace {
    fn from(parser: &Parser) -> Self {
        Self::Custom(parser.clone())
    }
}

static STANDARD_WHITESPACE: LazyLock<Parser> =
    LazyLock::new(|| Parser::new(r"whitespace = #'\s+'").expect("grammar is valid"));
static COMMA_WHITESPACE: LazyLock<Parser> =
    LazyLock::new(|| Parser::new(r"whitespace = #'[,\s]+'").expect("grammar is valid"));

/// Configures how a [`Parser`] is built. Obtained from [`Parser::builder`].
///
/// Building doesn't consume the builder, so one configuration can serve
/// several grammars.
#[derive(Clone, Debug, Default)]
pub struct ParserBuilder {
    input_format: InputFormat,
    output_format: OutputFormat,
    start: Option<SmolStr>,
    string_ci: Option<bool>,
    auto_whitespace: Option<AutoWhitespace>,
    allow_namespaced_nts: bool,
    abnf_case_insensitive: bool,
}

impl ParserBuilder {
    /// Sets the notation of the grammar. The default is EBNF.
    pub fn input_format(mut self, format: InputFormat) -> Self {
        self.input_format = format;
        self
    }

    /// Sets how trees are printed. The default is hiccup.
    pub fn output_format(mut self, format: OutputFormat) -> Self {
        self.output_format = format;
        self
    }

    /// Sets the start rule. The default is the first rule of the grammar.
    pub fn start(mut self, rule: impl Into<SmolStr>) -> Self {
        self.start = Some(rule.into());
        self
    }

    /// Makes all string literals in the grammar case-insensitive, or all of
    /// them case-sensitive. By default they are case-sensitive in EBNF and
    /// case-insensitive in ABNF.
    pub fn string_ci(mut self, case_insensitive: bool) -> Self {
        self.string_ci = Some(case_insensitive);
        self
    }

    /// Allows optional, hidden whitespace before every token and at the end.
    pub fn auto_whitespace(mut self, whitespace: impl Into<AutoWhitespace>) -> Self {
        self.auto_whitespace = Some(whitespace.into());
        self
    }

    /// Allows slashes in the names of rules, as in `keyword/if`. Ordered
    /// choice must then have a space in front of the slash. EBNF only.
    pub fn allow_namespaced_nts(mut self, allow: bool) -> Self {
        self.allow_namespaced_nts = allow;
        self
    }

    /// Treats rule names as case-insensitive by converting them to upper
    /// case, as the ABNF standard demands. ABNF only.
    pub fn abnf_case_insensitive(mut self, case_insensitive: bool) -> Self {
        self.abnf_case_insensitive = case_insensitive;
        self
    }

    /// Builds a parser from the text of a grammar.
    ///
    /// # Errors
    ///
    /// Fails if the grammar is malformed or inconsistent.
    pub fn build(&self, grammar: &str) -> Result<Parser, GrammarError> {
        let grammar = match self.input_format {
            InputFormat::Ebnf => {
                let ci = self.string_ci.unwrap_or(false);
                cfg::parse_grammar(grammar, ci, self.allow_namespaced_nts)?
            }
            InputFormat::Abnf => {
                let ci = self.string_ci.unwrap_or(true);
                abnf::parse_grammar(grammar, ci, self.abnf_case_insensitive)?
            }
        };
        self.finish(grammar.rules, grammar.start)
    }

    /// Builds a parser from the text of a grammar in a file.
    ///
    /// # Errors
    ///
    /// Fails if the file can't be read, or if the grammar is malformed or
    /// inconsistent.
    pub fn build_file(&self, path: impl AsRef<Path>) -> Result<Parser, GrammarError> {
        self.build(&std::fs::read_to_string(path)?)
    }

    /// Builds a parser from combinators. Options concerning the notation of
    /// the grammar have no effect.
    ///
    /// # Errors
    ///
    /// Fails if the grammar is inconsistent.
    pub fn build_grammar(&self, grammar: Grammar) -> Result<Parser, GrammarError> {
        let start = grammar.rules.first().map(|(name, _)| name.clone()).unwrap_or_default();
        self.finish(grammar, start)
    }

    fn finish(&self, mut grammar: Grammar, first: SmolStr) -> Result<Parser, GrammarError> {
        grammar.check()?;
        let start = self.start.clone().unwrap_or(first);
        if !grammar.contains(&start) {
            return Err(GrammarError::UnknownStart(start.into()));
        }
        let whitespace = match &self.auto_whitespace {
            None => None,
            Some(AutoWhitespace::Standard) => Some(&*STANDARD_WHITESPACE),
            Some(AutoWhitespace::Comma) => Some(&*COMMA_WHITESPACE),
            Some(AutoWhitespace::Custom(parser)) => Some(parser),
        };
        if let Some(ws) = whitespace {
            grammar = grammar.auto_whitespace(&start, &ws.0.grammar, &ws.0.start)?;
        }
        let compiled = Compiled::new(&grammar)?;
        let format = self.output_format;
        let unhidden = Default::default();
        Ok(Parser(Arc::new(Shared { grammar, start, format, compiled, unhidden })))
    }
}

/// Which hidden parts of the grammar to show anyway.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Unhide {
    /// Content hidden on the right-hand side of rules: `S = <'a'>`.
    Content,
    /// Tags hidden on the left-hand side of rules: `<S> = 'a'`.
    Tags,
    /// Both.
    All,
}

/// Options for a single parse.
///
/// ```
/// # use instaparse::{Parser, ParseOptions, Unhide};
/// let parser = Parser::new("S = <'('> A <')'>; A = 'a'*").unwrap();
/// let options = ParseOptions::new().unhide(Unhide::Content);
/// assert_eq!(
///     parser.parse_with("(a)", &options).unwrap().to_string(),
///     r#"[:S "(" [:A "a"] ")"]"#,
/// );
/// ```
#[derive(Clone, Default)]
pub struct ParseOptions {
    start: Option<SmolStr>,
    partial: bool,
    unhide: Option<Unhide>,
    optimize_memory: bool,
    tracer: Option<Arc<Tracer>>,
}

/// For iterators, which need to borrow their options.
static DEFAULT_OPTIONS: ParseOptions = ParseOptions {
    start: None,
    partial: false,
    unhide: None,
    optimize_memory: false,
    tracer: None,
};

impl ParseOptions {
    /// The default options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts from the given rule rather than the parser's start rule.
    ///
    /// Parsing panics if there is no such rule.
    pub fn start(mut self, rule: impl Into<SmolStr>) -> Self {
        self.start = Some(rule.into());
        self
    }

    /// Accepts parses that don't consume the whole text.
    pub fn partial(mut self, partial: bool) -> Self {
        self.partial = partial;
        self
    }

    /// Shows parts of the tree that the grammar hides.
    pub fn unhide(mut self, unhide: Unhide) -> Self {
        self.unhide = Some(unhide);
        self
    }

    /// Tries to use less memory, for texts made up of many independent chunks.
    ///
    /// This applies if the start rule has the form `chunk*`, `chunk+`,
    /// `header chunk*` or `header chunk+`. Each chunk is then parsed on its
    /// own. If that doesn't work out, the parser starts over with the normal
    /// strategy. [`Tree::used_memory_optimization`] tells which one was used.
    ///
    /// Only affects [`Parser::parse_with`], and not in combination with
    /// [`partial`](Self::partial).
    pub fn optimize_memory(mut self, optimize: bool) -> Self {
        self.optimize_memory = optimize;
        self
    }

    /// Calls `tracer` for every step the parser takes.
    ///
    /// ```
    /// # use instaparse::{Parser, ParseOptions};
    /// let parser = Parser::new("S = 'a'").unwrap();
    /// let options = ParseOptions::new().trace(|event| println!("{event}"));
    /// parser.parse_with("a", &options).unwrap();
    /// ```
    pub fn trace(mut self, tracer: impl Fn(&TraceEvent) + Send + Sync + 'static) -> Self {
        self.tracer = Some(Arc::new(tracer));
        self
    }
}

impl fmt::Debug for ParseOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ParseOptions")
            .field("start", &self.start)
            .field("partial", &self.partial)
            .field("unhide", &self.unhide)
            .field("optimize_memory", &self.optimize_memory)
            .field("trace", &self.tracer.is_some())
            .finish()
    }
}

/// A parser for a context-free grammar.
///
/// Any context-free grammar works, including left-recursive, right-recursive
/// and ambiguous ones. Parsers are immutable, can be shared between threads,
/// and are cheap to clone.
///
/// ```
/// use instaparse::Parser;
///
/// let as_and_bs = Parser::new(
///     "S = AB*
///      AB = A B
///      A = 'a'+
///      B = 'b'+",
/// )?;
/// let tree = as_and_bs.parse("aabbab").unwrap();
/// assert_eq!(
///     tree.to_string(),
///     r#"[:S [:AB [:A "a" "a"] [:B "b" "b"]] [:AB [:A "a"] [:B "b"]]]"#,
/// );
/// # Ok::<(), instaparse::GrammarError>(())
/// ```
///
/// Displaying a parser prints its grammar in EBNF.
#[derive(Clone)]
pub struct Parser(Arc<Shared>);

struct Shared {
    grammar: Grammar,
    start: SmolStr,
    format: OutputFormat,
    compiled: Compiled,
    /// Variants of `compiled` for each kind of [`Unhide`], made on demand.
    unhidden: [OnceLock<Compiled>; 3],
}

impl Parser {
    /// Builds a parser from an EBNF grammar with default options. The first
    /// rule is the start rule.
    ///
    /// # Errors
    ///
    /// Fails if the grammar is malformed or inconsistent.
    pub fn new(grammar: &str) -> Result<Self, GrammarError> {
        Self::builder().build(grammar)
    }

    /// Builds a parser from combinators, starting at the rule `start`.
    ///
    /// # Errors
    ///
    /// Fails if the grammar is inconsistent.
    pub fn from_grammar(grammar: Grammar, start: impl Into<SmolStr>) -> Result<Self, GrammarError> {
        Self::builder().start(start).build_grammar(grammar)
    }

    /// Returns a builder for setting options.
    pub fn builder() -> ParserBuilder {
        ParserBuilder::default()
    }

    /// The parser's grammar.
    pub fn grammar(&self) -> &Grammar {
        &self.0.grammar
    }

    /// The name of the start rule.
    pub fn start(&self) -> &str {
        &self.0.start
    }

    /// The format of the trees made by this parser.
    pub fn output_format(&self) -> OutputFormat {
        self.0.format
    }

    /// Parses `text`, returning the first parse tree found.
    ///
    /// # Errors
    ///
    /// Fails if the text as a whole doesn't conform to the grammar.
    pub fn parse(&self, text: &str) -> Result<Tree, Failure> {
        self.parse_with(text, &ParseOptions::default())
    }

    /// Like [`parse`](Self::parse), with options.
    ///
    /// # Errors
    ///
    /// Fails if the text doesn't conform to the grammar.
    ///
    /// # Panics
    ///
    /// Panics if the options name a start rule that doesn't exist.
    pub fn parse_with(&self, text: &str, options: &ParseOptions) -> Result<Tree, Failure> {
        let run = Run::new(self, text, options);
        if options.optimize_memory
            && !options.partial
            && let Some(tree) = run.parse_chunks()
        {
            return Ok(tree);
        }
        let mut engine = run.engine();
        match engine.next_outcome() {
            Some(outcome) => Ok(run.tree(&mut engine, outcome)),
            None => Err(engine.failure()),
        }
    }

    /// Finds all ways to parse `text`.
    ///
    /// The returned iterator computes parses on demand, and yields at least
    /// one. Beware that ambiguous grammars can have astronomically many, or
    /// even infinitely many, parses.
    ///
    /// The search goes in rounds of increasing ambiguity, and ends after a
    /// round without a new parse. For some unusual grammars, mostly those with
    /// repetitions inside recursive rules, it therefore misses parses. The
    /// original works like this too: going on could take forever.
    ///
    /// ```
    /// # use instaparse::Parser;
    /// let ambiguous = Parser::new("S = A A; A = 'a'*").unwrap();
    /// assert_eq!(ambiguous.parses("aaa").unwrap().count(), 4);
    /// ```
    ///
    /// # Errors
    ///
    /// Fails if the text as a whole doesn't conform to the grammar.
    pub fn parses<'a>(&'a self, text: &'a str) -> Result<Parses<'a>, Failure> {
        self.parses_with(text, &DEFAULT_OPTIONS)
    }

    /// Like [`parses`](Self::parses), with options.
    ///
    /// # Errors
    ///
    /// Fails if the text doesn't conform to the grammar.
    ///
    /// # Panics
    ///
    /// Panics if the options name a start rule that doesn't exist.
    pub fn parses_with<'a>(
        &'a self,
        text: &'a str,
        options: &'a ParseOptions,
    ) -> Result<Parses<'a>, Failure> {
        let run = Run::new(self, text, options);
        let mut engine = run.engine();
        engine.share_nodes();
        match engine.next_outcome() {
            Some(first) => {
                Ok(Parses { run, engine, first: Some(first), failure: None, hopeless: false })
            }
            None => Err(engine.failure()),
        }
    }

    /// Parses `text`, embedding a failure node in the tree if necessary.
    ///
    /// The failure node has the tag [`FAILURE_TAG`] and contains the rest of
    /// the text from the point of failure. [`Tree::failure`] has the details.
    ///
    /// ```
    /// # use instaparse::Parser;
    /// let parser = Parser::new("S = 'a'+").unwrap();
    /// let tree = parser.parse_total("aab");
    /// assert_eq!(tree.to_string(), r#"[:S "a" "a" [:instaparse/failure "b"]]"#);
    /// assert_eq!(tree.failure().unwrap().column(), 3);
    /// ```
    pub fn parse_total(&self, text: &str) -> Tree {
        self.parse_total_with(text, &ParseOptions::default())
    }

    /// Like [`parse_total`](Self::parse_total), with options.
    ///
    /// # Panics
    ///
    /// Panics if the options name a start rule that doesn't exist.
    pub fn parse_total_with(&self, text: &str, options: &ParseOptions) -> Tree {
        self.parses_total_with(text, options).next().expect("total parses are never empty")
    }

    /// Finds all ways to parse `text`, embedding failure nodes if there are none.
    pub fn parses_total<'a>(&'a self, text: &'a str) -> Parses<'a> {
        self.parses_total_with(text, &DEFAULT_OPTIONS)
    }

    /// Like [`parses_total`](Self::parses_total), with options.
    ///
    /// # Panics
    ///
    /// Panics if the options name a start rule that doesn't exist.
    pub fn parses_total_with<'a>(&'a self, text: &'a str, options: &'a ParseOptions) -> Parses<'a> {
        match self.parses_with(text, options) {
            Ok(parses) => parses,
            Err(failure) => Parses::after_failure(Run::new(self, text, options), failure),
        }
    }

    fn compiled(&self, unhide: Option<Unhide>) -> &Compiled {
        let Some(unhide) = unhide else { return &self.0.compiled };
        self.0.unhidden[unhide as usize].get_or_init(|| {
            let grammar = self.0.grammar.map_rules(|rule| {
                let mut rule = match unhide {
                    Unhide::Content | Unhide::All => rule.unhide_content(),
                    Unhide::Tags => rule,
                };
                if unhide != Unhide::Content {
                    rule = Combinator { hide_tag: false, ..rule };
                }
                rule
            });
            Compiled::new(&grammar).expect("the original grammar compiled")
        })
    }
}

impl FromStr for Parser {
    type Err = GrammarError;

    fn from_str(grammar: &str) -> Result<Self, GrammarError> {
        Self::new(grammar)
    }
}

/// Prints the grammar in EBNF notation, beginning with the start rule.
impl fmt::Display for Parser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.grammar.fmt_starting_with(f, &self.0.start)
    }
}

impl fmt::Debug for Parser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Parser({:?})", self.to_string())
    }
}

/// Everything that stays the same during a parse.
struct Run<'a> {
    g: &'a Compiled,
    text: &'a str,
    rule: &'a Rule,
    partial: bool,
    format: OutputFormat,
    tracer: Option<&'a Tracer>,
}

impl<'a> Run<'a> {
    fn new(parser: &'a Parser, text: &'a str, options: &'a ParseOptions) -> Self {
        let g = parser.compiled(options.unhide);
        let start = options.start.as_ref().unwrap_or(&parser.0.start);
        let rule = g.rule(start).unwrap_or_else(|| panic!("there is no rule called `{start}`"));
        let (partial, format) = (options.partial, parser.0.format);
        Self { g, text, rule, partial, format, tracer: options.tracer.as_deref() }
    }

    fn engine(&self) -> Engine<'a> {
        self.started(Engine::new(self.g, self.text, self.tracer))
    }

    fn started(&self, mut engine: Engine<'a>) -> Engine<'a> {
        engine.start(self.rule.reference, 0, self.partial);
        engine
    }

    fn is_rooted(&self) -> bool {
        matches!(self.g.expr(self.rule.body).reduction, Some(Reduction::Tag(_)))
    }

    fn tree(&self, engine: &mut Engine<'a>, outcome: Outcome) -> Tree {
        let span = Span { start: 0, end: outcome.end as usize };
        Tree::new(engine.build(outcome), self.is_rooted(), self.format, span)
    }

    /// The tree for a total parse in which nothing at all could be salvaged.
    fn failure_tree(&self) -> Tree {
        let span = Span { start: 0, end: self.text.len() };
        let element = |tag, child| Element::with_span(tag, vec![child], Some(span)).into();
        let failure = element(FAILURE_TAG, Node::from(self.text));
        let root = element(self.rule.name.clone(), failure);
        Tree::new(vec![root], true, self.format, span)
    }

    /// The memory-saving strategy: parse one chunk at a time, forgetting how.
    ///
    /// Returns `None` if the grammar isn't suitable, or if parsing gets stuck.
    fn parse_chunks(&self) -> Option<Tree> {
        let visible = |id| Some(self.g.expr(id)).filter(|expr| !expr.hide);
        let body = visible(self.rule.body)?;
        let (header, repetition) = match &body.op {
            Op::Cat(parts) => (Some(self.rule.header?), visible(*parts.last()?)?),
            _ => (None, body),
        };
        let (Op::Star(chunk) | Op::Plus(chunk)) = repetition.op else { return None };
        visible(chunk)?;

        let mut nodes = Vec::new();
        let mut index = 0;
        if let Some(header) = header {
            visible(header)?;
            // If in doubt, the longest header is most likely the right one.
            let mut engine = self.engine_at(header, 0);
            let mut longest: Option<Outcome> = None;
            while let Some(outcome) = engine.next_outcome() {
                if longest.is_none_or(|longest| longest.end < outcome.end) {
                    longest = Some(outcome);
                }
            }
            let longest = longest?;
            nodes = engine.build(longest);
            index = longest.end;
        }

        let end = self.text.len() as u32;
        let mut engine = self.engine_at(chunk, index);
        let mut candidate = engine.next_outcome()?;
        loop {
            if candidate.end == index {
                return None;
            }
            if candidate.end == end {
                nodes.append(&mut engine.build(candidate));
                break;
            }
            // Only accept a chunk if another one can follow it.
            let mut next_engine = self.engine_at(chunk, candidate.end);
            match next_engine.next_outcome() {
                Some(next) => {
                    nodes.append(&mut engine.build(candidate));
                    index = candidate.end;
                    (engine, candidate) = (next_engine, next);
                }
                None => candidate = engine.next_outcome()?,
            }
        }

        let span = Span { start: 0, end: self.text.len() };
        let rooted = self.is_rooted();
        if rooted {
            let tag = self.rule.name.clone();
            nodes = vec![Element::with_span(tag, nodes, Some(span)).into()];
        }
        Some(Tree::new(nodes, rooted, self.format, span).memory_optimized())
    }

    fn engine_at(&self, expr: u32, index: u32) -> Engine<'a> {
        // Whether the rest of the text can be parsed only depends on where it starts.
        let mut engine = Engine::new(self.g, self.text, self.tracer).with_distinct_ends();
        engine.start(expr, index as usize, true);
        engine
    }
}

/// An iterator over the parses of a text.
///
/// Returned by [`Parser::parses`] and its variants. Each step does just enough
/// work to find the next parse.
pub struct Parses<'a> {
    run: Run<'a>,
    engine: Engine<'a>,
    first: Option<Outcome>,
    failure: Option<Arc<Failure>>,
    /// Yield one tree that consists of nothing but failure.
    hopeless: bool,
}

impl<'a> Parses<'a> {
    /// Starts over, this time allowing for the failure.
    fn after_failure(run: Run<'a>, failure: Failure) -> Self {
        let engine = Engine::new(run.g, run.text, run.tracer).with_fail_index(failure.index());
        let mut engine = run.started(engine);
        engine.share_nodes();
        let first = engine.next_outcome();
        Self { run, engine, first, failure: Some(Arc::new(failure)), hopeless: first.is_none() }
    }

    /// The failure that these parses work around, in case of a total parse.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_deref()
    }
}

impl Iterator for Parses<'_> {
    type Item = Tree;

    fn next(&mut self) -> Option<Tree> {
        let tree = if std::mem::take(&mut self.hopeless) {
            self.run.failure_tree()
        } else {
            let outcome = self.first.take().or_else(|| self.engine.next_outcome())?;
            self.run.tree(&mut self.engine, outcome)
        };
        Some(match &self.failure {
            Some(failure) => tree.with_failure(failure.clone()),
            None => tree,
        })
    }
}

impl std::iter::FusedIterator for Parses<'_> {}

impl fmt::Debug for Parses<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Parses").field("failure", &self.failure).finish_non_exhaustive()
    }
}
