//! Storage for partial parse results.
//!
//! Every result is a *sequence* of items (tokens and tree nodes). Sequences
//! are immutable and share structure: appending or splicing adds a single
//! concatenation node, however long the operands are. Everything lives in two
//! arenas and is referred to by index, which keeps values `Copy` and lets a
//! whole parse be freed at once without recursion.
//!
//! The engine must recognise results it has already seen, so sequences carry a
//! hash of their flattened content that can be combined in O(1).

use std::hash::Hasher;

use rustc_hash::{FxHashMap, FxHasher};
use smol_str::SmolStr;

use crate::compile::{Compiled, ExprId, Op, RuleId};
use crate::tree::{Element, FAILURE_TAG, Node, Span};

pub(crate) type SeqId = u32;
type ElemId = u32;

pub(crate) const EMPTY: SeqId = 0;
/// Pseudo rule for the nodes that total parsing inserts at the failure point.
pub(crate) const FAILURE: RuleId = RuleId::MAX;

#[derive(Clone, Copy)]
enum SeqKind {
    Empty,
    /// A piece of the input.
    Input {
        start: u32,
        end: u32,
    },
    /// The text of a case-insensitive literal, as spelled in the grammar.
    Literal(ExprId),
    Element(ElemId),
    Concat(SeqId, SeqId),
}

#[derive(Clone, Copy)]
struct Seq {
    kind: SeqKind,
    len: u32,
    hash: u64,
}

#[derive(Clone, Copy)]
struct Elem {
    tag: RuleId,
    content: SeqId,
    start: u32,
    end: u32,
}

pub(crate) struct Values<'t> {
    text: &'t str,
    seqs: Vec<Seq>,
    elems: Vec<Elem>,
    /// Finished nodes, shared between the trees of an ambiguous parse.
    finished: Option<FxHashMap<ElemId, Element>>,
}

// Sequence hashes are polynomials over the item hashes, modulo a Mersenne
// prime, because those can be concatenated.
const MODULUS: u64 = (1 << 61) - 1;
const BASE: u64 = 0x0b4e_0ef3_7bc3_2127;

fn mul(a: u64, b: u64) -> u64 {
    let product = u128::from(a) * u128::from(b);
    let sum = (product as u64 & MODULUS) + (product >> 61) as u64;
    if sum >= MODULUS { sum - MODULUS } else { sum }
}

fn base_pow(mut exponent: u32) -> u64 {
    let (mut result, mut base) = (1, BASE);
    while exponent > 0 {
        if exponent & 1 == 1 {
            result = mul(result, base);
        }
        base = mul(base, base);
        exponent >>= 1;
    }
    result
}

fn hash_text(s: &str) -> u64 {
    let mut hasher = FxHasher::default();
    hasher.write(s.as_bytes());
    hasher.write_u8(0xff);
    hasher.finish() % MODULUS
}

impl<'t> Values<'t> {
    pub fn new(text: &'t str) -> Self {
        let empty = Seq { kind: SeqKind::Empty, len: 0, hash: 0 };
        Self { text, seqs: vec![empty], elems: Vec::new(), finished: None }
    }

    /// Share nodes between all trees built from now on.
    pub fn share_nodes(&mut self) {
        self.finished.get_or_insert_default();
    }

    fn push(&mut self, kind: SeqKind, len: u32, hash: u64) -> SeqId {
        let id = SeqId::try_from(self.seqs.len()).expect("parse too large");
        self.seqs.push(Seq { kind, len, hash });
        id
    }

    pub fn input(&mut self, start: u32, end: u32) -> SeqId {
        let hash = hash_text(&self.text[start as usize..end as usize]);
        self.push(SeqKind::Input { start, end }, 1, hash)
    }

    pub fn literal(&mut self, expr: ExprId, s: &str) -> SeqId {
        self.push(SeqKind::Literal(expr), 1, hash_text(s))
    }

    pub fn element(&mut self, tag: RuleId, content: SeqId, start: u32, end: u32) -> SeqId {
        let id = self.elems.len() as ElemId;
        self.elems.push(Elem { tag, content, start, end });
        let mut hasher = FxHasher::default();
        hasher.write_u32(tag);
        hasher.write_u32(self.len(content));
        hasher.write_u64(self.seqs[content as usize].hash);
        self.push(SeqKind::Element(id), 1, hasher.finish() % MODULUS)
    }

    pub fn concat(&mut self, a: SeqId, b: SeqId) -> SeqId {
        let (x, y) = (self.seqs[a as usize], self.seqs[b as usize]);
        if x.len == 0 {
            return b;
        }
        if y.len == 0 {
            return a;
        }
        let shift = if y.len == 1 { BASE } else { base_pow(y.len) };
        let hash = (mul(x.hash, shift) + y.hash) % MODULUS;
        self.push(SeqKind::Concat(a, b), x.len + y.len, hash)
    }

    pub fn len(&self, seq: SeqId) -> u32 {
        self.seqs[seq as usize].len
    }

    pub fn hash(&self, seq: SeqId) -> u64 {
        self.seqs[seq as usize].hash
    }

    /// Whether two sequences have the same content, regardless of how they
    /// were put together or where in the text they came from.
    pub fn equal(&self, a: SeqId, b: SeqId, g: &Compiled) -> bool {
        let same_summary = |a: SeqId, b: SeqId| {
            let (x, y) = (&self.seqs[a as usize], &self.seqs[b as usize]);
            x.hash == y.hash && x.len == y.len
        };
        if a == b {
            return true;
        }
        if !same_summary(a, b) {
            return false;
        }
        let mut pending = vec![(self.items(a), self.items(b))];
        while let Some((xs, ys)) = pending.last_mut() {
            let (Some(x), Some(y)) = (xs.next(self), ys.next(self)) else {
                pending.pop();
                continue;
            };
            if x == y {
                continue;
            }
            match (self.seqs[x as usize].kind, self.seqs[y as usize].kind) {
                (SeqKind::Element(x), SeqKind::Element(y)) => {
                    let (x, y) = (&self.elems[x as usize], &self.elems[y as usize]);
                    if x.tag != y.tag || !same_summary(x.content, y.content) {
                        return false;
                    }
                    if x.content != y.content {
                        pending.push((self.items(x.content), self.items(y.content)));
                    }
                }
                (SeqKind::Element(_), _) | (_, SeqKind::Element(_)) => return false,
                (x, y) => {
                    if self.resolve(x, g) != self.resolve(y, g) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn resolve<'a>(&'a self, token: SeqKind, g: &'a Compiled) -> &'a str {
        match token {
            SeqKind::Input { start, end } => &self.text[start as usize..end as usize],
            SeqKind::Literal(expr) => match &g.expr(expr).op {
                Op::StringCi(s) => s,
                _ => unreachable!("only case-insensitive strings are stored as literals"),
            },
            _ => unreachable!("not a token"),
        }
    }

    fn items(&self, seq: SeqId) -> Items {
        Items { pending: if seq == EMPTY { vec![] } else { vec![seq] } }
    }

    /// Converts a sequence into tree nodes.
    pub fn build(&mut self, seq: SeqId, g: &Compiled) -> Vec<Node> {
        struct Frame {
            elem: Option<ElemId>,
            items: Items,
            nodes: Vec<Node>,
        }
        let frame = |values: &Self, elem, seq| Frame {
            elem,
            items: values.items(seq),
            nodes: Vec::with_capacity(values.len(seq) as usize),
        };
        let mut stack = vec![frame(self, None, seq)];
        loop {
            let top = stack.last_mut().expect("the outermost frame returns");
            if let Some(item) = top.items.next(self) {
                match self.seqs[item as usize].kind {
                    SeqKind::Element(id) => {
                        match self.finished.as_ref().and_then(|done| done.get(&id)) {
                            Some(element) => top.nodes.push(Node::Element(element.clone())),
                            None => {
                                let content = self.elems[id as usize].content;
                                stack.push(frame(self, Some(id), content));
                            }
                        }
                    }
                    token => top.nodes.push(Node::Text(SmolStr::new(self.resolve(token, g)))),
                }
                continue;
            }
            let Frame { elem, nodes, .. } = stack.pop().expect("just looked at it");
            let Some(id) = elem else { return nodes };
            let Elem { tag, start, end, .. } = self.elems[id as usize];
            let tag = match tag {
                FAILURE => FAILURE_TAG,
                rule => g.rules[rule as usize].name.clone(),
            };
            let span = Span { start: start as usize, end: end as usize };
            let element = Element::with_span(tag, nodes, Some(span));
            if let Some(done) = &mut self.finished {
                done.insert(id, element.clone());
            }
            stack.last_mut().expect("elements have a parent").nodes.push(Node::Element(element));
        }
    }
}

/// Iterates over the flattened items of a sequence.
struct Items {
    pending: Vec<SeqId>,
}

impl Items {
    fn next(&mut self, values: &Values<'_>) -> Option<SeqId> {
        let mut seq = self.pending.pop()?;
        while let SeqKind::Concat(a, b) = values.seqs[seq as usize].kind {
            self.pending.push(b);
            seq = a;
        }
        Some(seq)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Grammar, combinators::string};

    #[test]
    fn hashes_and_equality_ignore_how_a_sequence_was_built() {
        let g = Compiled::new(&Grammar::from_iter([("S", string("a"))])).unwrap();
        let mut v = Values::new("abcabc");
        let ids: Vec<_> = (0..6).map(|i| v.input(i, i + 1)).collect();
        let left = ids[..3].iter().fold(EMPTY, |acc, &id| v.concat(acc, id));
        let bc = v.concat(ids[4], ids[5]);
        let right = v.concat(ids[3], bc);
        assert_eq!(v.hash(left), v.hash(right));
        assert!(v.equal(left, right, &g));

        let x = v.element(0, left, 0, 3);
        let y = v.element(0, right, 3, 6);
        assert!(v.equal(x, y, &g));

        let ba = v.concat(ids[1], ids[0]);
        let ab = v.concat(ids[0], ids[1]);
        assert!(!v.equal(ab, ba, &g));
        assert!(!v.equal(x, left, &g));
    }

    #[test]
    fn long_sequences_do_not_recurse() {
        let g = Compiled::new(&Grammar::from_iter([("S", string("a"))])).unwrap();
        let mut v = Values::new("a");
        let a = v.input(0, 1);
        let mut nested = a;
        for _ in 0..200_000 {
            let seq = v.concat(nested, a);
            nested = v.element(0, seq, 0, 1);
        }
        let nodes = v.build(nested, &g);
        assert_eq!(nodes, nodes.clone());
    }
}
