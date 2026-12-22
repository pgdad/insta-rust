//! The GLL parsing engine.
//!
//! Parsing is driven by a graph of *nodes*. A node stands for one expression at
//! one position in the text, and collects the distinct results of parsing that
//! expression there. *Listeners* wait at nodes for results; most of them are
//! continuations that go on to parse the next thing. As all listeners at a node
//! share its results, each piece of work is done once, and left recursion
//! simply becomes a cycle in the graph.
//!
//! Pending work sits on an explicit stack, so the depth of a parse is limited
//! by memory rather than by the thread's stack.
//!
//! Nodes come in two flavours. A "full" parse is only interested in results
//! that extend to the end of the text, which prunes much of the search.

use std::collections::BTreeMap;

use rustc_hash::FxHashMap;

use crate::compile::{Compiled, ExprId, Op, Reduction};
use crate::failure::{Expected, Failure, Reason};
use crate::trace::{Stats, TraceEvent, Tracer};
use crate::tree::Node as TreeNode;
use crate::values::{EMPTY, FAILURE, SeqId, Values};

type NodeId = u32;
type ListenerId = u32;

/// A successful parse of some expression.
#[derive(Clone, Copy)]
pub(crate) struct Outcome {
    pub seq: SeqId,
    /// Position after the matched text.
    pub end: u32,
    shape: Shape,
}

/// How to display a result in a trace. Irrelevant for parsing itself.
#[derive(Clone, Copy)]
enum Shape {
    Nothing,
    Single,
    Sequence,
}

struct Node {
    index: u32,
    expr: ExprId,
    listeners: Vec<ListenerId>,
    /// Listeners that only want results reaching the end of the text.
    full_listeners: Vec<ListenerId>,
    results: ResultSet,
    full_results: ResultSet,
}

/// Distinct results, in order of discovery.
#[derive(Default)]
struct ResultSet {
    items: Vec<Outcome>,
    /// Positions in `items` by hash. Only used for larger sets.
    by_hash: FxHashMap<u64, Vec<u32>>,
}

const SMALL_SET: usize = 8;

impl ResultSet {
    /// Adds `new`, unless an equal result is already present.
    fn insert(&mut self, new: Outcome, values: &Values<'_>, g: &Compiled) -> bool {
        let same = |old: &Outcome| old.end == new.end && values.equal(old.seq, new.seq, g);
        let key = |o: &Outcome| values.hash(o.seq) ^ u64::from(o.end).rotate_left(32);
        if self.items.len() < SMALL_SET {
            if self.items.iter().any(same) {
                return false;
            }
        } else {
            if self.by_hash.is_empty() {
                for (i, old) in (0..).zip(&self.items) {
                    self.by_hash.entry(key(old)).or_default().push(i);
                }
            }
            let bucket = self.by_hash.entry(key(&new)).or_default();
            if bucket.iter().any(|&i| same(&self.items[i as usize])) {
                return false;
            }
            bucket.push(self.items.len() as u32);
        }
        self.items.push(new);
        true
    }
}

/// Something waiting for the results of a node.
#[derive(Clone, Copy)]
enum Listener {
    /// Passes results on to `target` unchanged.
    Forward { target: NodeId },
    /// Positive lookahead.
    Look { target: NodeId },
    /// Negative lookahead: a result means `target` fails.
    Neg { target: NodeId },
    /// Waits for item `position` of the concatenation parsed by `target`.
    Cat { target: NodeId, position: u32, so_far: SeqId, full: bool },
    /// Waits for the next of one or more repetitions.
    Plus { target: NodeId, inner: ExprId, previous: u32, so_far: SeqId, full: bool },
    /// Waits for repetition number `count + 1`.
    Rep {
        target: NodeId,
        inner: ExprId,
        previous: u32,
        so_far: SeqId,
        count: u32,
        min: u32,
        max: Option<u32>,
        full: bool,
    },
    /// Receives results of the whole parse.
    Top,
}

enum Task {
    Parse(NodeId),
    FullParse(NodeId),
    Message(ListenerId, Outcome),
}

/// What to do once a node is known to have no (more) results.
#[derive(Clone, Copy)]
enum Exhausted {
    /// Ordered choice: try the second alternative.
    TryNext { watched: NodeId, next: ExprId, listener: ListenerId, full: bool },
    /// Negative lookahead: `target` succeeds if there were no results at all.
    Negate { watched: NodeId, target: NodeId },
}

pub(crate) struct Engine<'t> {
    g: &'t Compiled,
    text: &'t str,
    end: u32,
    /// In a total parse, failing here yields a failure node instead.
    fail_index: Option<u32>,
    values: Values<'t>,
    nodes: Vec<Node>,
    node_ids: FxHashMap<(u32, ExprId), NodeId>,
    listeners: Vec<Listener>,
    stack: Vec<Task>,
    /// Work that only matters for finding further parses.
    next_stack: Vec<Task>,
    generation: u32,
    /// How many results each listener has been sent, by end position.
    messages: FxHashMap<(ListenerId, u32), u32>,
    /// By position. The rightmost ones are resolved first.
    exhausted: BTreeMap<u32, Vec<Exhausted>>,
    success: Option<Outcome>,
    found: bool,
    /// Stop when no more parses with a new end position can be found.
    distinct_ends: bool,
    furthest: u32,
    reasons: Vec<(ExprId, Missing)>,
    stats: Stats,
    tracer: Option<&'t Tracer>,
}

/// Why an expression didn't match.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Missing {
    /// The terminal itself.
    Token {
        full: bool,
    },
    EndOfString,
    /// A negative lookahead matched.
    Not,
}

impl<'t> Engine<'t> {
    pub fn new(g: &'t Compiled, text: &'t str, tracer: Option<&'t Tracer>) -> Self {
        let end = u32::try_from(text.len()).expect("texts of 4 GiB or more are not supported");
        Self {
            g,
            text,
            end,
            fail_index: None,
            values: Values::new(text),
            nodes: Vec::new(),
            node_ids: FxHashMap::default(),
            listeners: Vec::new(),
            stack: Vec::new(),
            next_stack: Vec::new(),
            generation: 0,
            messages: FxHashMap::default(),
            exhausted: BTreeMap::new(),
            success: None,
            found: false,
            distinct_ends: false,
            furthest: 0,
            reasons: Vec::new(),
            stats: Stats::default(),
            tracer,
        }
    }

    pub fn with_fail_index(mut self, index: usize) -> Self {
        self.fail_index = Some(index as u32);
        self
    }

    /// Yield just one parse for each end position. As there are finitely many,
    /// this terminates even if there are infinitely many parses.
    pub fn with_distinct_ends(mut self) -> Self {
        self.distinct_ends = true;
        self
    }

    /// Starts parsing `expr` at `index`. Unless `partial`, only parses that
    /// extend to the end of the text count.
    pub fn start(&mut self, expr: ExprId, index: usize, partial: bool) {
        let node = self.node(index as u32, expr);
        let top = self.listener(Listener::Top);
        if partial {
            self.listen(node, top);
        } else {
            self.listen_full(node, top);
        }
    }

    /// Finds the next parse.
    pub fn next_outcome(&mut self) -> Option<Outcome> {
        loop {
            if let Some(success) = self.success.take() {
                self.found = true;
                self.trace(|e| TraceEvent::Success(e.stats));
                return Some(success);
            }
            if let Some(task) = self.stack.pop() {
                match task {
                    Task::Parse(node) => self.parse(node),
                    Task::FullParse(node) => self.full_parse(node),
                    Task::Message(listener, outcome) => self.deliver(listener, outcome),
                }
            } else if let Some(mut entry) = self.exhausted.last_entry() {
                let callback = entry.get_mut().pop().expect("entries are never empty");
                if entry.get().is_empty() {
                    entry.remove();
                }
                self.resolve_exhausted(callback);
            } else if self.found && !self.distinct_ends {
                std::mem::swap(&mut self.stack, &mut self.next_stack);
                self.generation += 1;
                self.found = false;
            } else {
                return None;
            }
        }
    }

    pub fn build(&mut self, outcome: Outcome) -> Vec<TreeNode> {
        self.values.build(outcome.seq, self.g)
    }

    pub fn share_nodes(&mut self) {
        self.values.share_nodes();
    }

    /// Describes the furthest point at which parsing got stuck.
    pub fn failure(&self) -> Failure {
        let reason = |&(expr, missing): &(ExprId, Missing)| match missing {
            Missing::EndOfString => Reason { expected: Expected::EndOfString, full: false },
            Missing::Not => {
                Reason { expected: Expected::Not(self.g.decompile(expr).to_string()), full: false }
            }
            Missing::Token { full } => {
                let expected = match &self.g.expr(expr).op {
                    Op::String(s) | Op::StringCi(s) => Expected::String(s.clone()),
                    Op::Regex { source, .. } => Expected::Regex(source.clone()),
                    Op::Char { lo, hi } => Expected::CharRange(*lo, *hi),
                    _ => unreachable!("not a terminal"),
                };
                Reason { expected, full }
            }
        };
        let mut reasons = Vec::new();
        for reason in self.reasons.iter().map(reason) {
            if !reasons.contains(&reason) {
                reasons.push(reason);
            }
        }
        Failure::new(self.text, self.furthest as usize, reasons)
    }

    // -- Graph --------------------------------------------------------------

    fn node(&mut self, index: u32, expr: ExprId) -> NodeId {
        *self.node_ids.entry((index, expr)).or_insert_with(|| {
            self.stats.create_node += 1;
            self.nodes.push(Node {
                index,
                expr,
                listeners: Vec::new(),
                full_listeners: Vec::new(),
                results: ResultSet::default(),
                full_results: ResultSet::default(),
            });
            (self.nodes.len() - 1) as NodeId
        })
    }

    fn listener(&mut self, listener: Listener) -> ListenerId {
        self.listeners.push(listener);
        (self.listeners.len() - 1) as ListenerId
    }

    /// Registers `listener` for all results of `node`, and starts parsing the
    /// node if nobody has done so yet.
    fn listen(&mut self, node: NodeId, listener: ListenerId) {
        self.stats.push_listener += 1;
        let n = &mut self.nodes[node as usize];
        let is_first = n.listeners.is_empty();
        n.listeners.push(listener);
        for i in 0..self.nodes[node as usize].results.items.len() {
            self.send(listener, self.nodes[node as usize].results.items[i]);
        }
        self.send_full_results(node, listener);
        if is_first {
            self.push(Task::Parse(node));
        }
    }

    /// Like [`listen`](Self::listen), but only for results reaching the end.
    fn listen_full(&mut self, node: NodeId, listener: ListenerId) {
        self.stats.push_full_listener += 1;
        let n = &mut self.nodes[node as usize];
        let is_first = n.listeners.is_empty() && n.full_listeners.is_empty();
        n.full_listeners.push(listener);
        self.send_full_results(node, listener);
        if is_first {
            self.push(Task::FullParse(node));
        }
    }

    fn listen_at(&mut self, index: u32, expr: ExprId, listener: Listener) {
        let node = self.node(index, expr);
        let listener = self.listener(listener);
        self.listen(node, listener);
    }

    fn listen_full_at(&mut self, index: u32, expr: ExprId, listener: Listener) {
        let node = self.node(index, expr);
        let listener = self.listener(listener);
        self.listen_full(node, listener);
    }

    fn send_full_results(&mut self, node: NodeId, listener: ListenerId) {
        for i in 0..self.nodes[node as usize].full_results.items.len() {
            self.send(listener, self.nodes[node as usize].full_results.items[i]);
        }
    }

    fn push(&mut self, task: Task) {
        self.stats.push_stack += 1;
        self.stack.push(task);
    }

    fn send(&mut self, listener: ListenerId, outcome: Outcome) {
        self.stats.push_message += 1;
        let count = self.messages.entry((listener, outcome.end)).or_insert(0);
        let task = Task::Message(listener, outcome);
        // A second result covering the same text can't affect whether the
        // parse succeeds. It is only needed to find more parses, so put it off.
        if *count > self.generation {
            self.next_stack.push(task);
        } else {
            self.stack.push(task);
        }
        *count += 1;
    }

    fn has_results(&self, node: NodeId) -> bool {
        let node = &self.nodes[node as usize];
        !(node.results.items.is_empty() && node.full_results.items.is_empty())
    }

    /// Records a result for `node` and notifies its listeners.
    fn succeed(&mut self, node: NodeId, outcome: Outcome) {
        self.trace(|e| {
            let n = &e.nodes[node as usize];
            if let Op::Neg(_) = e.g.expr(n.expr).op {
                e.trace_event(node, TraceEvent::NegationSatisfied)
            } else {
                let result = e.show(outcome);
                e.trace_event(node, |at| TraceEvent::Result { at, result })
            }
        });
        let Node { index, expr, .. } = self.nodes[node as usize];
        let expr = self.g.expr(expr);
        let mut outcome = outcome;
        if expr.hide {
            (outcome.seq, outcome.shape) = (EMPTY, Shape::Nothing);
        }
        match expr.reduction {
            None => {}
            Some(Reduction::Raw) => outcome.shape = Shape::Sequence,
            Some(Reduction::Tag(rule)) => {
                outcome.seq = self.values.element(rule, outcome.seq, index, outcome.end);
                outcome.shape = Shape::Single;
            }
        }
        let is_full = outcome.end == self.end;
        let n = &mut self.nodes[node as usize];
        let results = if is_full { &mut n.full_results } else { &mut n.results };
        if !results.insert(outcome, &self.values, self.g) {
            return;
        }
        self.stats.push_result += 1;
        for i in 0..self.nodes[node as usize].listeners.len() {
            self.send(self.nodes[node as usize].listeners[i], outcome);
        }
        if is_full {
            for i in 0..self.nodes[node as usize].full_listeners.len() {
                self.send(self.nodes[node as usize].full_listeners[i], outcome);
            }
        }
    }

    fn succeed_empty(&mut self, node: NodeId) {
        let end = self.nodes[node as usize].index;
        self.succeed(node, Outcome { seq: EMPTY, end, shape: Shape::Nothing });
    }

    fn fail(&mut self, node: NodeId, missing: Missing) {
        self.trace(|e| e.trace_event(node, TraceEvent::NoResult));
        let Node { index, expr, .. } = self.nodes[node as usize];
        let culprit = match (missing, &self.g.expr(expr).op) {
            (Missing::Not, Op::Neg(inner)) => *inner,
            _ => expr,
        };
        if index > self.furthest {
            self.furthest = index;
            self.reasons.clear();
        }
        if index == self.furthest && !self.reasons.contains(&(culprit, missing)) {
            self.reasons.push((culprit, missing));
        }
        if self.fail_index == Some(index) {
            let rest = self.values.input(index, self.end);
            let seq = self.values.element(FAILURE, rest, index, self.end);
            self.succeed(node, Outcome { seq, end: self.end, shape: Shape::Single });
        }
    }

    // -- Listeners ----------------------------------------------------------

    fn deliver(&mut self, listener: ListenerId, result: Outcome) {
        let Outcome { seq, end, .. } = result;
        match self.listeners[listener as usize] {
            Listener::Top => self.success = Some(result),
            Listener::Forward { target } => self.succeed(target, result),
            Listener::Look { target } => self.succeed_empty(target),
            Listener::Neg { target } => self.fail(target, Missing::Not),
            Listener::Cat { target, position, so_far, full } => {
                let so_far = self.values.concat(so_far, seq);
                let Op::Cat(parts) = &self.g.expr(self.nodes[target as usize].expr).op else {
                    unreachable!("the target of a Cat listener is a concatenation")
                };
                let next = position as usize + 1;
                let Some(&part) = parts.get(next) else {
                    return self
                        .succeed(target, Outcome { seq: so_far, end, shape: Shape::Sequence });
                };
                let listener = Listener::Cat { target, position: position + 1, so_far, full };
                if full && next + 1 == parts.len() {
                    self.listen_full_at(end, part, listener);
                } else {
                    self.listen_at(end, part, listener);
                }
            }
            Listener::Plus { target, inner, previous, so_far, full } => {
                if end == previous {
                    // An empty repetition adds nothing, except if it's the only one.
                    if self.values.len(so_far) == 0 {
                        self.succeed(target, Outcome { seq: EMPTY, end, shape: Shape::Nothing });
                    }
                    return;
                }
                let so_far = self.values.concat(so_far, seq);
                let outcome = Outcome { seq: so_far, end, shape: Shape::Sequence };
                if full && end == self.end {
                    return self.succeed(target, outcome);
                }
                self.listen_at(
                    end,
                    inner,
                    Listener::Plus { target, inner, previous: end, so_far, full },
                );
                if !full {
                    self.succeed(target, outcome);
                }
            }
            Listener::Rep { target, inner, previous, so_far, count, min, max, full } => {
                let so_far = self.values.concat(so_far, seq);
                let count = count + 1;
                if count >= min && (!full || end == self.end) {
                    self.succeed(target, Outcome { seq: so_far, end, shape: Shape::Sequence });
                }
                let wants_more = max.is_none_or(|max| count < max);
                // At the end of the text only empty repetitions can follow, and
                // they're only of use to reach the minimum. The same goes for
                // unbounded repetition of something empty, which must stop.
                let is_stuck = (full && end == self.end) || (max.is_none() && end == previous);
                if wants_more && !(is_stuck && count >= min) {
                    let previous = end;
                    self.listen_at(
                        end,
                        inner,
                        Listener::Rep { target, inner, previous, so_far, count, min, max, full },
                    );
                }
            }
        }
    }

    fn resolve_exhausted(&mut self, callback: Exhausted) {
        self.trace(|e| {
            let (Exhausted::TryNext { watched, .. } | Exhausted::Negate { watched, .. }) = callback;
            e.trace_event(watched, TraceEvent::Exhausted)
        });
        match callback {
            Exhausted::TryNext { watched, next, listener, full } => {
                let node = self.node(self.nodes[watched as usize].index, next);
                if full { self.listen_full(node, listener) } else { self.listen(node, listener) }
            }
            Exhausted::Negate { watched, target } => {
                if !self.has_results(watched) {
                    self.succeed_empty(target);
                }
            }
        }
    }

    // -- Expressions --------------------------------------------------------

    fn parse(&mut self, node: NodeId) {
        self.trace(|e| e.trace_event(node, |at| TraceEvent::Parse { at, full: false }));
        let Node { index, expr, .. } = self.nodes[node as usize];
        let g = self.g;
        match &g.expr(expr).op {
            Op::Epsilon => self.succeed_empty(node),
            Op::String(_) | Op::StringCi(_) | Op::Char { .. } | Op::Regex { .. } => {
                self.parse_token(node, false);
            }
            Op::Nt(rule) => {
                let body = g.rules[*rule as usize].body;
                self.listen_at(index, body, Listener::Forward { target: node });
            }
            Op::Opt(inner) => {
                self.listen_at(index, *inner, Listener::Forward { target: node });
                self.succeed_empty(node);
            }
            Op::Plus(inner) => self.parse_plus(node, *inner, false),
            Op::Star(inner) => {
                self.parse_plus(node, *inner, false);
                self.succeed_empty(node);
            }
            Op::Rep { min, max, inner } => self.parse_rep(node, *inner, *min, *max, false),
            Op::Alt(choices) => {
                for &choice in choices {
                    self.listen_at(index, choice, Listener::Forward { target: node });
                }
            }
            Op::Ord(first, second) => self.parse_ord(node, *first, *second, false),
            Op::Cat(parts) => self.parse_cat(node, parts[0], false),
            Op::Look(inner) => self.listen_at(index, *inner, Listener::Look { target: node }),
            Op::Neg(inner) => self.parse_neg(node, *inner),
        }
    }

    fn full_parse(&mut self, node: NodeId) {
        self.trace(|e| e.trace_event(node, |at| TraceEvent::Parse { at, full: true }));
        let Node { index, expr, .. } = self.nodes[node as usize];
        let at_end = index == self.end;
        let g = self.g;
        match &g.expr(expr).op {
            Op::Epsilon if at_end => self.succeed_empty(node),
            Op::Epsilon => self.fail(node, Missing::EndOfString),
            Op::String(_) | Op::StringCi(_) | Op::Char { .. } | Op::Regex { .. } => {
                self.parse_token(node, true);
            }
            Op::Nt(rule) => {
                let body = g.rules[*rule as usize].body;
                self.listen_full_at(index, body, Listener::Forward { target: node });
            }
            Op::Opt(inner) => {
                self.listen_full_at(index, *inner, Listener::Forward { target: node });
                if at_end {
                    self.succeed_empty(node);
                } else {
                    self.fail(node, Missing::EndOfString);
                }
            }
            Op::Star(_) if at_end => self.succeed_empty(node),
            Op::Plus(inner) | Op::Star(inner) => self.parse_plus(node, *inner, true),
            Op::Rep { min, max, inner } => self.parse_rep(node, *inner, *min, *max, true),
            Op::Alt(choices) => {
                for &choice in choices {
                    self.listen_full_at(index, choice, Listener::Forward { target: node });
                }
            }
            Op::Ord(first, second) => self.parse_ord(node, *first, *second, true),
            Op::Cat(parts) => self.parse_cat(node, parts[0], true),
            Op::Look(inner) if at_end => {
                self.listen_at(index, *inner, Listener::Look { target: node });
            }
            Op::Look(_) => self.fail(node, Missing::EndOfString),
            Op::Neg(inner) => self.parse_neg(node, *inner),
        }
    }

    fn parse_token(&mut self, node: NodeId, full: bool) {
        let Node { index, expr, .. } = self.nodes[node as usize];
        let rest = &self.text[index as usize..];
        let op = &self.g.expr(expr).op;
        let matched = match op {
            Op::String(s) => rest.starts_with(s.as_str()).then_some(s.len()),
            Op::StringCi(s) => match_ignoring_case(s, rest),
            Op::Char { lo, hi } => rest
                .chars()
                .next()
                .filter(|&c| (*lo..=*hi).contains(&u32::from(c)))
                .map(char::len_utf8),
            // The only possible error is running out of backtracking stack.
            Op::Regex { matcher, .. } => matcher.find(rest).ok().flatten().map(|m| m.end()),
            _ => unreachable!("not a terminal"),
        };
        match matched {
            Some(len) if !full || len == rest.len() => {
                let end = index + len as u32;
                let seq = match op {
                    Op::StringCi(s) => self.values.literal(expr, s),
                    _ => self.values.input(index, end),
                };
                self.succeed(node, Outcome { seq, end, shape: Shape::Single });
            }
            _ => self.fail(node, Missing::Token { full }),
        }
    }

    fn parse_cat(&mut self, node: NodeId, first: ExprId, full: bool) {
        let index = self.nodes[node as usize].index;
        let listener = Listener::Cat { target: node, position: 0, so_far: EMPTY, full };
        self.listen_at(index, first, listener);
    }

    fn parse_plus(&mut self, node: NodeId, inner: ExprId, full: bool) {
        let index = self.nodes[node as usize].index;
        let listener = Listener::Plus { target: node, inner, previous: index, so_far: EMPTY, full };
        self.listen_at(index, inner, listener);
    }

    fn parse_rep(&mut self, node: NodeId, inner: ExprId, min: u32, max: Option<u32>, full: bool) {
        let index = self.nodes[node as usize].index;
        if min == 0 {
            if !full || index == self.end {
                self.succeed_empty(node);
            }
            if max == Some(0) {
                if full && index != self.end {
                    self.fail(node, Missing::EndOfString);
                }
                return;
            }
        }
        let listener = Listener::Rep {
            target: node,
            inner,
            previous: index,
            so_far: EMPTY,
            count: 0,
            min: min.max(1),
            max,
            full,
        };
        self.listen_at(index, inner, listener);
    }

    fn parse_ord(&mut self, node: NodeId, first: ExprId, second: ExprId, full: bool) {
        let index = self.nodes[node as usize].index;
        let watched = self.node(index, first);
        let listener = self.listener(Listener::Forward { target: node });
        if full {
            self.listen_full(watched, listener)
        } else {
            self.listen(watched, listener)
        }
        let callback = Exhausted::TryNext { watched, next: second, listener, full };
        self.exhausted.entry(index).or_default().push(callback);
    }

    fn parse_neg(&mut self, node: NodeId, inner: ExprId) {
        let index = self.nodes[node as usize].index;
        let watched = self.node(index, inner);
        if self.has_results(watched) {
            return self.fail(node, Missing::Not);
        }
        let listener = self.listener(Listener::Neg { target: node });
        self.listen(watched, listener);
        let callback = Exhausted::Negate { watched, target: node };
        self.exhausted.entry(index).or_default().push(callback);
    }

    // -- Tracing ------------------------------------------------------------

    fn trace(&mut self, event: impl FnOnce(&mut Self) -> TraceEvent) {
        if let Some(tracer) = self.tracer {
            let event = event(self);
            tracer(&event);
        }
    }

    fn trace_event(
        &self,
        node: NodeId,
        event: impl FnOnce(crate::trace::Location) -> TraceEvent,
    ) -> TraceEvent {
        let Node { index, expr, .. } = self.nodes[node as usize];
        let index = index as usize;
        event(crate::trace::Location::new(self.g.decompile(expr).to_string(), index, self.text))
    }

    fn show(&mut self, outcome: Outcome) -> String {
        let nodes = self.values.build(outcome.seq, self.g);
        match (outcome.shape, nodes.as_slice()) {
            (Shape::Nothing, _) => "nil".into(),
            (Shape::Single, [node]) => node.to_string(),
            _ => {
                let nodes: Vec<_> = nodes.iter().map(ToString::to_string).collect();
                format!("({})", nodes.join(" "))
            }
        }
    }
}

/// Length of the prefix of `text` that equals `pattern` up to case.
fn match_ignoring_case(pattern: &str, text: &str) -> Option<usize> {
    let mut rest = text.chars();
    for p in pattern.chars() {
        let c = rest.next()?;
        if p != c
            && !p.to_lowercase().eq(c.to_lowercase())
            && !p.to_uppercase().eq(c.to_uppercase())
        {
            return None;
        }
    }
    Some(text.len() - rest.as_str().len())
}
