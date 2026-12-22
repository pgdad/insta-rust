//! Observing the parser at work.

use std::fmt;

/// A callback that receives [`TraceEvent`]s.
pub(crate) type Tracer = dyn Fn(&TraceEvent) + Send + Sync;

/// How many characters of upcoming text to show in a trace.
const LOOKAHEAD: usize = 10;

/// A step taken by the parser. Its `Display` form is a one-line description.
///
/// See [`ParseOptions::trace`](crate::ParseOptions::trace).
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TraceEvent {
    /// Work on an expression begins.
    Parse {
        /// What is being parsed, and where.
        at: Location,
        /// Whether it must extend to the end of the text.
        full: bool,
    },
    /// An expression matched.
    Result {
        /// What was being parsed, and where.
        at: Location,
        /// The printed result.
        result: String,
    },
    /// A token didn't match, or a lookahead was contradicted.
    NoResult(Location),
    /// Nothing more can be found for the subject of an ordered choice or a
    /// negative lookahead.
    Exhausted(Location),
    /// A negative lookahead succeeded.
    NegationSatisfied(Location),
    /// A complete parse was found.
    Success(Stats),
}

/// An expression at a position in the text.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Location {
    /// The expression, in EBNF notation.
    pub expression: String,
    /// Byte offset into the text.
    pub index: usize,
    /// The next few characters of the text.
    pub upcoming: String,
}

/// Counts of the work done during a parse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
#[allow(missing_docs)]
pub struct Stats {
    pub push_message: u64,
    pub push_result: u64,
    pub push_listener: u64,
    pub push_stack: u64,
    pub push_full_listener: u64,
    pub create_node: u64,
}

impl Location {
    pub(crate) fn new(expression: String, index: usize, text: &str) -> Self {
        let rest = &text[index..];
        let upcoming = match rest.char_indices().nth(LOOKAHEAD) {
            Some((end, _)) => format!("{}...", &rest[..end]),
            None => rest.to_owned(),
        };
        Self { expression, index, upcoming }
    }
}

impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} at index {} ({})", self.expression, self.index, self.upcoming)
    }
}

impl fmt::Display for TraceEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Parse { at, full: false } => write!(f, "Initiating parse: {at}"),
            Self::Parse { at, full: true } => write!(f, "Initiating full parse: {at}"),
            Self::Result { at, result } => write!(f, "Result for {at} => {result}"),
            Self::NoResult(at) => write!(f, "No result for {at}"),
            Self::Exhausted(at) => write!(f, "Exhausted results for {at}"),
            Self::NegationSatisfied(at) => write!(f, "Negation satisfied: {at}"),
            Self::Success(stats) => write!(f, "Successful parse.\nProfile: {stats}"),
        }
    }
}

impl fmt::Display for Stats {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{{:push-message {}, :push-result {}, :push-listener {}, :push-stack {}, \
             :push-full-listener {}, :create-node {}}}",
            self.push_message,
            self.push_result,
            self.push_listener,
            self.push_stack,
            self.push_full_listener,
            self.create_node
        )
    }
}
