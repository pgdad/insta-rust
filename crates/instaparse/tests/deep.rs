//! Trees much deeper than the stack of a test thread.

mod common;

use common::ebnf;
use instaparse::{
    Element, LineCol, Node, OutputFormat, ParseOptions, Transform, Tree, Unhide, Value,
};

const DEPTH: usize = 120_000;

/// `[:S "a" [:S "a" ... [:S]]]`
fn deep() -> (String, Tree) {
    let text = "a".repeat(DEPTH);
    let tree = ebnf("S = 'a' S | ''").parse(&text).unwrap();
    (text, tree)
}

fn depth(mut element: &Element) -> usize {
    let mut depth = 1;
    while let Some(child) = element.elements().next() {
        element = child;
        depth += 1;
    }
    depth
}

#[test]
fn right_and_left_recursion() {
    assert_eq!(depth(deep().1.root().unwrap()), DEPTH + 1);
    let text = "a".repeat(DEPTH);
    let tree = ebnf("S = S 'a' | ''").parse(&text).unwrap();
    assert_eq!(depth(tree.root().unwrap()), DEPTH + 1);
}

#[test]
fn nested_parentheses() {
    let parser = ebnf("<S> = P | 'x'; P = <'('> S <')'>");
    let text = format!("{}x{}", "(".repeat(DEPTH), ")".repeat(DEPTH));
    let tree = parser.parse(&text).unwrap();
    assert_eq!(tree.text(), "x");
    assert_eq!(depth(tree.descendants().next().unwrap()), DEPTH);
    let options = ParseOptions::new().unhide(Unhide::All);
    assert_eq!(parser.parse_with(&text, &options).unwrap().text(), text);

    let unbalanced = &text[..text.len() - 1];
    assert_eq!(parser.parse(unbalanced).unwrap_err().index(), unbalanced.len());
    assert!(parser.parse_total(unbalanced).failure().is_some());
}

#[test]
fn hidden_tags_and_repetitions() {
    let text = "a".repeat(DEPTH);
    let tree = ebnf("S = A; <A> = 'a' A | ''").parse(&text).unwrap();
    assert_eq!(tree.children().len(), DEPTH);
    let tree = ebnf("S = 'a'* / 'a' S").parse(&text).unwrap();
    assert_eq!(tree.children().len(), DEPTH);
}

#[test]
fn compare_and_clone() {
    let (text, tree) = deep();
    let clone = tree.clone();
    assert!(tree == clone);
    let same = ebnf("S = 'a' S | ''").parse(&text).unwrap();
    assert!(tree == same);
    let shorter = ebnf("S = 'a' S | ''").parse(&text[1..]).unwrap();
    assert!(tree != shorter);
    let different = ebnf("S = 'a' S | 'b'").parse(&format!("{}b", &text[1..])).unwrap();
    assert!(tree != different);
    drop(tree);
    assert_eq!(depth(clone.root().unwrap()), DEPTH + 1);
}

#[test]
fn display() {
    let (_, tree) = deep();
    let printed = tree.to_string();
    assert_eq!(printed, format!("{}[:S]{}", "[:S \"a\" ".repeat(DEPTH), "]".repeat(DEPTH)));
    let enlive = tree.with_format(OutputFormat::Enlive).to_string();
    assert!(enlive.ends_with(&format!("{{:tag :S, :content nil}}{}", ")}".repeat(DEPTH))));
}

#[test]
fn visit() {
    let (text, tree) = deep();
    assert_eq!(tree.text(), text);
    assert_eq!(tree.descendants().count(), DEPTH + 1);
    let last = tree.descendants().last().unwrap().span().unwrap();
    assert_eq!((last.start, last.end), (DEPTH, DEPTH));

    let tree = tree.with_line_col(&text);
    let last = tree.descendants().last().unwrap().line_col().unwrap();
    assert_eq!(last.start, LineCol { line: 1, column: DEPTH + 1 });

    let dot = tree.to_dot();
    assert_eq!(dot.matches(" -> ").count(), 2 * DEPTH);
}

#[test]
fn transform() {
    let (_, tree) = deep();
    let count = Transform::<usize>::new()
        .on("S", |args| Ok(1 + args.values().iter().filter_map(Value::as_data).sum::<usize>()));
    assert_eq!(count.eval(&tree).unwrap(), DEPTH + 1);
}

/// The result is as deep as the tree if there is no function for the tag.
#[test]
#[ignore = "known bug: dropping a deep `Value` overflows the stack"]
fn untouched_transform() {
    let (_, tree) = deep();
    let value = Transform::<()>::new().apply(&tree).unwrap();
    let Value::Element(element) = &value else { panic!("not an element") };
    assert_eq!(element.children.len(), 2);
    drop(value);
}

#[test]
fn build_by_hand() {
    let mut element = Element::new("x", []);
    for _ in 0..DEPTH {
        element = Element::new("x", [Node::from("a"), Node::from(element)]);
    }
    assert_eq!(element.text().len(), DEPTH);
    assert_eq!(depth(&element.clone()), DEPTH + 1);
}
