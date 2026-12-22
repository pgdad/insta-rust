//! Turning parse trees into other data.

use std::collections::HashMap;
use std::fmt;

use smol_str::SmolStr;

use crate::tree::{Element, Node, Span, Tree};

/// Any error, as returned by the functions of a [`Transform`].
pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

type Function<'f, T> = Box<dyn Fn(Args<T>) -> Result<Value<T>, BoxError> + 'f>;

/// Rewrites parse trees bottom-up, replacing elements by the results of
/// functions chosen by tag.
///
/// Each function receives the already transformed children of an element.
/// Elements without a function are kept, with their children transformed.
///
/// ```
/// use instaparse::{Parser, Transform};
///
/// let parser = Parser::new(
///     "<sum> = add | num
///      add = sum <'+'> num
///      num = #'[0-9]+'",
/// )?;
/// let evaluate = Transform::<i64>::new()
///     .on("num", |args| Ok(args.text().parse()?))
///     .on("add", |args| {
///         let [a, b] = args.data()?;
///         Ok(a + b)
///     });
/// assert_eq!(evaluate.eval(&parser.parse("1+20+300").unwrap())?, 321);
/// # Ok::<(), Box<dyn std::error::Error + Send + Sync>>(())
/// ```
pub struct Transform<'f, T> {
    functions: HashMap<SmolStr, Function<'f, T>>,
}

/// A transformed tree, or a part of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value<T> {
    /// Text from the tree.
    Text(SmolStr),
    /// An element for which there was no function.
    Element(ValueElement<T>),
    /// The result of a function.
    Data(T),
    /// The nodes of a tree with a hidden root.
    Sequence(Vec<Value<T>>),
}

/// An element that was left in place by a [`Transform`].
#[derive(Clone, Debug)]
pub struct ValueElement<T> {
    tag: SmolStr,
    children: Vec<Value<T>>,
    span: Option<Span>,
}

impl<T> ValueElement<T> {
    /// Creates an element, for functions given to [`Transform::on_value`].
    pub fn new(tag: impl Into<SmolStr>, children: impl IntoIterator<Item = Value<T>>) -> Self {
        Self { tag: tag.into(), children: children.into_iter().collect(), span: None }
    }

    /// Sets the part of the text the element covers.
    pub fn with_span(mut self, span: Option<Span>) -> Self {
        self.span = span;
        self
    }

    /// The element's tag.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// The transformed children.
    pub fn children(&self) -> &[Value<T>] {
        &self.children
    }

    /// The transformed children, by value.
    pub fn into_children(mut self) -> Vec<Value<T>> {
        std::mem::take(&mut self.children)
    }

    /// The part of the text the element covers.
    pub fn span(&self) -> Option<Span> {
        self.span
    }
}

/// Like trees, values can be too deep for dropping them recursively.
impl<T> Drop for ValueElement<T> {
    fn drop(&mut self) {
        let mut pending = std::mem::take(&mut self.children);
        while let Some(value) = pending.pop() {
            match value {
                Value::Element(mut element) => pending.append(&mut element.children),
                Value::Sequence(mut values) => pending.append(&mut values),
                Value::Text(_) | Value::Data(_) => {}
            }
        }
    }
}

/// As with [`Element`], comparisons ignore the span.
impl<T: PartialEq> PartialEq for ValueElement<T> {
    fn eq(&self, other: &Self) -> bool {
        self.tag == other.tag && self.children == other.children
    }
}

impl<T: Eq> Eq for ValueElement<T> {}

/// The arguments of a transform function: the children of the element, after
/// transforming them.
#[derive(Clone, Debug)]
pub struct Args<T> {
    element: Element,
    values: Vec<Value<T>>,
}

impl<T> Args<T> {
    /// The tag of the element.
    pub fn tag(&self) -> &str {
        self.element.tag()
    }

    /// The part of the text the element covers.
    pub fn span(&self) -> Option<Span> {
        self.element.span()
    }

    /// The original element.
    pub fn element(&self) -> &Element {
        &self.element
    }

    /// The transformed children.
    pub fn values(&self) -> &[Value<T>] {
        &self.values
    }

    /// The transformed children, by value.
    pub fn into_values(self) -> Vec<Value<T>> {
        self.values
    }

    /// The text of the original element, including that of its descendants.
    pub fn text(&self) -> String {
        self.element.text().into_owned()
    }

    /// Exactly `N` pieces of data.
    ///
    /// # Errors
    ///
    /// Fails if the number of children differs, or if they aren't all data.
    pub fn data<const N: usize>(self) -> Result<[T; N], TransformError> {
        let element = self.element.clone();
        self.into_data()?.try_into().map_err(|data: Vec<T>| {
            TransformError::new(
                &element,
                format!("expected {N} values, but there are {}", data.len()).into(),
            )
        })
    }

    /// Any number of pieces of data.
    ///
    /// # Errors
    ///
    /// Fails if any child is not data.
    pub fn into_data(self) -> Result<Vec<T>, TransformError> {
        let element = self.element;
        self.values
            .into_iter()
            .map(|value| value.into_data().map_err(|e| TransformError::new(&element, e.into())))
            .collect()
    }
}

impl<T> IntoIterator for Args<T> {
    type Item = Value<T>;
    type IntoIter = std::vec::IntoIter<Value<T>>;

    fn into_iter(self) -> Self::IntoIter {
        self.values.into_iter()
    }
}

impl<T> Value<T> {
    /// The data, if this is the result of a function.
    ///
    /// # Errors
    ///
    /// Fails if this is something else.
    pub fn into_data(self) -> Result<T, NotData> {
        Err(NotData(match self {
            Self::Data(data) => return Ok(data),
            Self::Text(text) => format!("text {text:?}"),
            Self::Element(e) => format!("untransformed element `{}`", e.tag()),
            Self::Sequence(values) => format!("sequence of {} values", values.len()),
        }))
    }

    /// The data, if this is the result of a function.
    pub fn as_data(&self) -> Option<&T> {
        if let Self::Data(data) = self { Some(data) } else { None }
    }

    /// The text, if this is text.
    pub fn as_text(&self) -> Option<&str> {
        if let Self::Text(text) = self { Some(text) } else { None }
    }

    /// The element, if this is an element.
    pub fn as_element(&self) -> Option<&ValueElement<T>> {
        if let Self::Element(element) = self { Some(element) } else { None }
    }
}

/// Error for a [`Value`] that was expected to be data, but isn't.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotData(String);

impl fmt::Display for NotData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "expected data, but found {}", self.0)
    }
}

impl std::error::Error for NotData {}

/// An error from transforming a tree, and the element where it occurred.
#[derive(Debug)]
pub struct TransformError {
    tag: SmolStr,
    span: Option<Span>,
    source: BoxError,
}

impl TransformError {
    fn new(element: &Element, source: BoxError) -> Self {
        Self { tag: element.tag_owned(), span: element.span(), source }
    }

    /// Tag of the element that couldn't be transformed. Empty if the elements
    /// were fine, but the final result was not.
    pub fn tag(&self) -> &str {
        &self.tag
    }

    /// Where in the text that element is.
    pub fn span(&self) -> Option<Span> {
        self.span
    }

    /// The underlying error.
    pub fn into_source(self) -> BoxError {
        self.source
    }
}

impl fmt::Display for TransformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.tag.is_empty() {
            return write!(f, "cannot transform tree: {}", self.source);
        }
        write!(f, "cannot transform `{}`", self.tag)?;
        if let Some(Span { start, end }) = self.span {
            write!(f, " at {start}..{end}")?;
        }
        write!(f, ": {}", self.source)
    }
}

impl std::error::Error for TransformError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&*self.source)
    }
}

impl<'f, T> Transform<'f, T> {
    /// Creates a transform without any functions.
    pub fn new() -> Self {
        Self { functions: HashMap::new() }
    }

    /// Replaces elements tagged `tag` by the data returned from `function`.
    pub fn on(
        self,
        tag: impl Into<SmolStr>,
        function: impl Fn(Args<T>) -> Result<T, BoxError> + 'f,
    ) -> Self {
        self.on_value(tag, move |args| function(args).map(Value::Data))
    }

    /// Replaces elements tagged `tag` by the value returned from `function`,
    /// which may be text or another element.
    pub fn on_value(
        mut self,
        tag: impl Into<SmolStr>,
        function: impl Fn(Args<T>) -> Result<Value<T>, BoxError> + 'f,
    ) -> Self {
        self.functions.insert(tag.into(), Box::new(function));
        self
    }

    /// Transforms a tree.
    ///
    /// # Errors
    ///
    /// Fails if any of the functions does.
    pub fn apply(&self, tree: &Tree) -> Result<Value<T>, TransformError> {
        if let Some(root) = tree.root() {
            return self.apply_element(root);
        }
        let nodes = tree.nodes().iter().map(|node| match node {
            Node::Element(element) => self.apply_element(element),
            Node::Text(text) => Ok(Value::Text(text.clone())),
        });
        nodes.collect::<Result<_, _>>().map(Value::Sequence)
    }

    /// Transforms a tree that is expected to become a single piece of data.
    ///
    /// # Errors
    ///
    /// Fails if any of the functions does, or if the result is not data.
    pub fn eval(&self, tree: &Tree) -> Result<T, TransformError> {
        let value = match self.apply(tree)? {
            // `<S> = A` has a hidden root, but still just a single result.
            Value::Sequence(mut values) if values.len() == 1 => values.remove(0),
            value => value,
        };
        value.into_data().map_err(|error| TransformError {
            tag: SmolStr::default(),
            span: Some(tree.span()),
            source: error.into(),
        })
    }

    /// Transforms an element and everything below it.
    ///
    /// # Errors
    ///
    /// Fails if any of the functions does.
    pub fn apply_element(&self, element: &Element) -> Result<Value<T>, TransformError> {
        // Not recursive, as trees can be very deep.
        let mut stack = vec![(element, Vec::with_capacity(element.children().len()))];
        loop {
            let (element, values) = stack.last_mut().expect("the outermost element returns");
            match element.children().get(values.len()) {
                Some(Node::Text(text)) => values.push(Value::Text(text.clone())),
                Some(Node::Element(child)) => {
                    stack.push((child, Vec::with_capacity(child.children().len())));
                }
                None => {
                    let (element, values) = stack.pop().expect("just looked at it");
                    let value = self.finish(element, values)?;
                    match stack.last_mut() {
                        Some((_, siblings)) => siblings.push(value),
                        None => return Ok(value),
                    }
                }
            }
        }
    }

    fn finish(&self, element: &Element, values: Vec<Value<T>>) -> Result<Value<T>, TransformError> {
        let Some(function) = self.functions.get(element.tag()) else {
            let (tag, span) = (element.tag_owned(), element.span());
            return Ok(Value::Element(ValueElement { tag, children: values, span }));
        };
        function(Args { element: element.clone(), values }).map_err(|error| {
            // Don't wrap errors that already say where they come from.
            match error.downcast::<TransformError>() {
                Ok(error) => *error,
                Err(error) => TransformError::new(element, error),
            }
        })
    }
}

impl<T> Default for Transform<'_, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> fmt::Debug for Transform<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Transform").field(&self.functions.keys()).finish()
    }
}
