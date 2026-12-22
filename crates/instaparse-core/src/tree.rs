//! Parse trees.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use smol_str::SmolStr;

use crate::combinators::write_quoted;
use crate::failure::Failure;

/// Tag of the nodes that [`Parser::parse_total`](crate::Parser::parse_total)
/// inserts where parsing failed.
pub const FAILURE_TAG: SmolStr = SmolStr::new_static("instaparse/failure");

/// The notation used to print trees.
///
/// Both show the same information; the names come from the Clojure libraries
/// that popularised these formats.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum OutputFormat {
    /// `[:S [:A "a"]]`
    #[default]
    Hiccup,
    /// `{:tag :S, :content ({:tag :A, :content ("a")})}`
    Enlive,
}

/// The half-open range of byte offsets covered by a piece of a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    /// Offset of the first byte.
    pub start: usize,
    /// Offset after the last byte.
    pub end: usize,
}

impl Span {
    /// The span as a range, for slicing the parsed text.
    pub fn range(self) -> std::ops::Range<usize> {
        self.start..self.end
    }
}

impl From<Span> for std::ops::Range<usize> {
    fn from(span: Span) -> Self {
        span.range()
    }
}

/// A line and column, both counting from 1. Columns are measured in characters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[allow(missing_docs)]
pub struct LineCol {
    pub line: usize,
    pub column: usize,
}

/// The lines and columns covered by a piece of a tree; `end` is exclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(missing_docs)]
pub struct LineColSpan {
    pub start: LineCol,
    pub end: LineCol,
}

/// An item in a parse tree.
#[derive(Clone, PartialEq, Eq)]
pub enum Node {
    /// The result of a rule.
    Element(Element),
    /// Text matched by a string, character range or regular expression.
    Text(SmolStr),
}

/// The result of parsing with a rule: a tag (the rule's name) and children.
///
/// Elements are immutable and cheap to clone. Comparing two elements compares
/// tags and children, but **not** spans, so trees can be compared with trees
/// from other texts or built by hand.
#[derive(Clone)]
pub struct Element(Arc<Inner>);

struct Inner {
    tag: SmolStr,
    children: Vec<Node>,
    span: Option<Span>,
    line_col: Option<LineColSpan>,
}

/// Trees can be arbitrarily deep, so they must not be dropped recursively.
impl Drop for Inner {
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.children);
        while let Some(node) = pending.pop() {
            if let Node::Element(Element(arc)) = node
                && let Some(mut inner) = Arc::into_inner(arc)
            {
                pending.append(&mut inner.children);
            }
        }
    }
}

impl Element {
    /// Creates an element without position information.
    pub fn new(tag: impl Into<SmolStr>, children: impl IntoIterator<Item = Node>) -> Self {
        Self::with_span(tag.into(), children.into_iter().collect(), None)
    }

    pub(crate) fn with_span(tag: SmolStr, children: Vec<Node>, span: Option<Span>) -> Self {
        Self(Arc::new(Inner { tag, children, span, line_col: None }))
    }

    /// The name of the rule that produced this element.
    pub fn tag(&self) -> &str {
        &self.0.tag
    }

    pub(crate) fn tag_owned(&self) -> SmolStr {
        self.0.tag.clone()
    }

    /// The element's content.
    pub fn children(&self) -> &[Node] {
        &self.0.children
    }

    /// The part of the text this element covers, including hidden content.
    pub fn span(&self) -> Option<Span> {
        self.0.span
    }

    /// Line and column information, if it was added with [`Tree::with_line_col`].
    pub fn line_col(&self) -> Option<LineColSpan> {
        self.0.line_col
    }

    /// Whether this element marks the spot where a total parse failed.
    pub fn is_failure(&self) -> bool {
        self.0.tag == FAILURE_TAG
    }

    /// The child elements, skipping text.
    pub fn elements(&self) -> impl DoubleEndedIterator<Item = &Element> {
        self.children().iter().filter_map(Node::as_element)
    }

    /// The first child element with the given tag.
    pub fn child(&self, tag: &str) -> Option<&Element> {
        self.elements().find(|e| e.tag() == tag)
    }

    /// This element and all elements below it, in document order.
    pub fn descendants(&self) -> Descendants<'_> {
        Descendants { pending: vec![self] }
    }

    /// All text in this element, concatenated. Hidden content is not included.
    pub fn text(&self) -> Cow<'_, str> {
        text_of(self.children())
    }
}

fn text_of(nodes: &[Node]) -> Cow<'_, str> {
    if let [Node::Text(text)] = nodes {
        return Cow::Borrowed(text);
    }
    let mut result = String::new();
    let mut pending: Vec<_> = nodes.iter().rev().collect();
    while let Some(node) = pending.pop() {
        match node {
            Node::Text(text) => result.push_str(text),
            Node::Element(e) => pending.extend(e.children().iter().rev()),
        }
    }
    Cow::Owned(result)
}

/// Iterator returned by [`Element::descendants`] and [`Tree::descendants`].
pub struct Descendants<'a> {
    pending: Vec<&'a Element>,
}

impl<'a> Iterator for Descendants<'a> {
    type Item = &'a Element;

    fn next(&mut self) -> Option<&'a Element> {
        let element = self.pending.pop()?;
        self.pending.extend(element.elements().rev());
        Some(element)
    }
}

impl PartialEq for Element {
    fn eq(&self, other: &Self) -> bool {
        let mut pending = vec![(self, other)];
        while let Some((Element(a), Element(b))) = pending.pop() {
            if Arc::ptr_eq(a, b) {
                continue;
            }
            if a.tag != b.tag || a.children.len() != b.children.len() {
                return false;
            }
            for pair in a.children.iter().zip(&b.children) {
                match pair {
                    (Node::Text(x), Node::Text(y)) if x == y => {}
                    (Node::Element(x), Node::Element(y)) => pending.push((x, y)),
                    _ => return false,
                }
            }
        }
        true
    }
}

impl Eq for Element {}

impl Node {
    /// The element, unless this is text.
    pub fn as_element(&self) -> Option<&Element> {
        match self {
            Self::Element(e) => Some(e),
            Self::Text(_) => None,
        }
    }

    /// The text, unless this is an element.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Element(_) => None,
            Self::Text(text) => Some(text),
        }
    }
}

impl From<Element> for Node {
    fn from(element: Element) -> Self {
        Self::Element(element)
    }
}

impl From<&str> for Node {
    fn from(text: &str) -> Self {
        Self::Text(text.into())
    }
}

/// The result of a successful parse.
///
/// Usually this is a single element for the start rule. If the start rule's
/// tag is hidden (`<S> = ...`), it is a sequence of nodes instead.
///
/// As with [`Element`], comparing trees ignores positions and other metadata.
#[derive(Clone)]
pub struct Tree {
    nodes: Vec<Node>,
    /// Whether `nodes` is a single element made by the start rule.
    rooted: bool,
    format: OutputFormat,
    span: Span,
    line_col: Option<LineColSpan>,
    failure: Option<Arc<Failure>>,
    memory_optimized: bool,
}

impl Tree {
    pub(crate) fn new(nodes: Vec<Node>, rooted: bool, format: OutputFormat, span: Span) -> Self {
        debug_assert!(!rooted || nodes.len() == 1);
        let (line_col, failure) = (None, None);
        Self { nodes, rooted, format, span, line_col, failure, memory_optimized: false }
    }

    pub(crate) fn with_failure(mut self, failure: Arc<Failure>) -> Self {
        self.failure = Some(failure);
        self
    }

    pub(crate) fn memory_optimized(mut self) -> Self {
        self.memory_optimized = true;
        self
    }

    /// The element for the start rule, or `None` if its tag is hidden.
    pub fn root(&self) -> Option<&Element> {
        if self.rooted { self.nodes[0].as_element() } else { None }
    }

    /// The top-level nodes: just the root, or everything directly below a
    /// hidden root.
    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    /// The content of the start rule, whether or not its tag is hidden.
    pub fn children(&self) -> &[Node] {
        self.root().map_or(&self.nodes, Element::children)
    }

    /// All elements in the tree, in document order.
    pub fn descendants(&self) -> Descendants<'_> {
        Descendants { pending: self.nodes.iter().rev().filter_map(Node::as_element).collect() }
    }

    /// All text in the tree, concatenated. Hidden content is not included.
    pub fn text(&self) -> Cow<'_, str> {
        text_of(&self.nodes)
    }

    /// The part of the text covered by the tree.
    pub fn span(&self) -> Span {
        self.span
    }

    /// Line and column information, if added by [`with_line_col`](Self::with_line_col).
    pub fn line_col(&self) -> Option<LineColSpan> {
        self.line_col
    }

    /// The failure that a total parse had to work around, if any.
    pub fn failure(&self) -> Option<&Failure> {
        self.failure.as_deref()
    }

    /// Whether the memory-saving strategy was used to produce this tree. See
    /// [`ParseOptions::optimize_memory`](crate::ParseOptions::optimize_memory).
    pub fn used_memory_optimization(&self) -> bool {
        self.memory_optimized
    }

    /// The format this tree is displayed in.
    pub fn format(&self) -> OutputFormat {
        self.format
    }

    /// Changes the format this tree is displayed in.
    pub fn with_format(mut self, format: OutputFormat) -> Self {
        self.format = format;
        self
    }

    /// Adds line and column information to every element.
    ///
    /// `text` must be the text that was parsed.
    ///
    /// ```
    /// # use instaparse::Parser;
    /// let parser = Parser::new("S = (W <'\n'?>)*; W = #'[a-z]+'").unwrap();
    /// let text = "ab\ncd";
    /// let tree = parser.parse(text).unwrap().with_line_col(text);
    /// let second = tree.descendants().last().unwrap().line_col().unwrap();
    /// assert_eq!((second.start.line, second.start.column), (2, 1));
    /// assert_eq!((second.end.line, second.end.column), (2, 3));
    /// ```
    ///
    /// # Panics
    ///
    /// May panic if `text` is not the text that was parsed.
    pub fn with_line_col(self, text: &str) -> Self {
        self.with_line_col_from(text, LineCol { line: 1, column: 1 })
    }

    /// Like [`with_line_col`](Self::with_line_col), for a text that is part of
    /// a larger document and starts at `origin` there.
    pub fn with_line_col_from(mut self, text: &str, origin: LineCol) -> Self {
        struct Frame<'a> {
            element: &'a Element,
            start: LineCol,
            children: Vec<Node>,
        }
        let mut cursor = Cursor { text, index: 0, origin, position: origin };
        let start = cursor.locate(self.span.start);
        let mut result = Vec::with_capacity(self.nodes.len());
        for node in &self.nodes {
            let Node::Element(root) = node else {
                result.push(node.clone());
                continue;
            };
            let start = root.span().map_or(origin, |span| cursor.locate(span.start));
            let mut stack = vec![Frame { element: root, start, children: Vec::new() }];
            while let Some(top) = stack.last_mut() {
                match top.element.children().get(top.children.len()) {
                    Some(Node::Element(element)) => {
                        let start = element.span().map_or(origin, |span| cursor.locate(span.start));
                        stack.push(Frame { element, start, children: Vec::new() });
                    }
                    Some(text) => top.children.push(text.clone()),
                    None => {
                        let Some(Frame { element, start, children }) = stack.pop() else { break };
                        let span = element.span();
                        let line_col =
                            span.map(|span| LineColSpan { start, end: cursor.locate(span.end) });
                        let tag = element.tag_owned();
                        let done =
                            Element(Arc::new(Inner { tag, children, span, line_col })).into();
                        match stack.last_mut() {
                            Some(parent) => parent.children.push(done),
                            None => result.push(done),
                        }
                    }
                }
            }
        }
        self.line_col = Some(LineColSpan { start, end: cursor.locate(self.span.end) });
        self.nodes = result;
        self
    }
}

/// Translates offsets to positions; efficient if they mostly increase.
struct Cursor<'t> {
    text: &'t str,
    index: usize,
    origin: LineCol,
    position: LineCol,
}

impl Cursor<'_> {
    fn locate(&mut self, index: usize) -> LineCol {
        if index < self.index {
            (self.index, self.position) = (0, self.origin);
        }
        for c in self.text[self.index..index].chars() {
            if c == '\n' {
                self.position = LineCol { line: self.position.line + 1, column: 1 };
            } else {
                self.position.column += 1;
            }
        }
        self.index = index;
        self.position
    }
}

impl PartialEq for Tree {
    fn eq(&self, other: &Self) -> bool {
        self.rooted == other.rooted && self.nodes == other.nodes
    }
}

impl Eq for Tree {}

// ---------------------------------------------------------------------------
// Printing

/// Something still to be written.
enum Piece<'a> {
    Node(&'a Node, usize),
    Str(&'static str),
    Newline(usize),
}

/// Prints `nodes`, without recursion. With `{:#}`, elements go on lines of their own.
fn write_nodes(
    f: &mut fmt::Formatter<'_>,
    nodes: &[Node],
    rooted: bool,
    format: OutputFormat,
) -> fmt::Result {
    let pretty = f.alternate();
    let mut pending = Vec::new();
    if !rooted {
        f.write_str("(")?;
        pending.push(Piece::Str(")"));
    }
    push_children(&mut pending, nodes, false, pretty, usize::from(!rooted));
    while let Some(piece) = pending.pop() {
        let (element, depth) = match piece {
            Piece::Str(s) => {
                f.write_str(s)?;
                continue;
            }
            Piece::Newline(depth) => {
                write!(f, "\n{:depth$}", "")?;
                continue;
            }
            Piece::Node(Node::Text(text), _) => {
                write_quoted(f, text)?;
                continue;
            }
            Piece::Node(Node::Element(element), depth) => (element, depth),
        };
        match format {
            OutputFormat::Hiccup => {
                write!(f, "[:{}", element.tag())?;
                pending.push(Piece::Str("]"));
                push_children(&mut pending, element.children(), true, pretty, depth + 1);
            }
            OutputFormat::Enlive if element.children().is_empty() => {
                write!(f, "{{:tag :{}, :content nil}}", element.tag())?;
            }
            OutputFormat::Enlive => {
                write!(f, "{{:tag :{},", element.tag())?;
                pending.push(Piece::Str(")}"));
                push_children(&mut pending, element.children(), false, pretty, depth + 2);
                pending.push(Piece::Str(":content ("));
                pending.push(if pretty { Piece::Newline(depth + 1) } else { Piece::Str(" ") });
            }
        }
    }
    Ok(())
}

/// Schedules `nodes` for printing. `pending` is a stack, so the last goes first.
fn push_children<'a>(
    pending: &mut Vec<Piece<'a>>,
    nodes: &'a [Node],
    lead: bool,
    pretty: bool,
    depth: usize,
) {
    for (i, node) in nodes.iter().enumerate().rev() {
        pending.push(Piece::Node(node, depth));
        if i > 0 || lead {
            let break_line = pretty && node.as_element().is_some();
            pending.push(if break_line { Piece::Newline(depth) } else { Piece::Str(" ") });
        }
    }
}

/// Prints the tree in its [`format`](Tree::format). Use `{:#}` for indented output.
impl fmt::Display for Tree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_nodes(f, &self.nodes, self.rooted, self.format)
    }
}

/// Prints the element in hiccup format. Use `{:#}` for indented output.
impl fmt::Display for Element {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_nodes(f, &[Node::Element(self.clone())], true, OutputFormat::Hiccup)
    }
}

/// Prints the node in hiccup format. Use `{:#}` for indented output.
impl fmt::Display for Node {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write_nodes(f, std::slice::from_ref(self), true, OutputFormat::Hiccup)
    }
}

macro_rules! debug_like_display {
    ($($type:ty),*) => {$(
        impl fmt::Debug for $type {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                fmt::Display::fmt(self, f)
            }
        }
    )*};
}
debug_like_display!(Tree, Element, Node);
