//! Helpers for tests ported from instaparse's own test suite.
#![allow(dead_code)]

use instaparse::{InputFormat, OutputFormat, Parser};

pub fn ebnf(grammar: &str) -> Parser {
    Parser::new(grammar).unwrap_or_else(|e| panic!("{grammar}\n{e}"))
}

pub fn abnf(grammar: &str) -> Parser {
    Parser::builder().input_format(InputFormat::Abnf).build(grammar).unwrap()
}

pub fn enlive(grammar: &str) -> Parser {
    Parser::builder().output_format(OutputFormat::Enlive).build(grammar).unwrap()
}

/// Joins the lines of an expected tree the way Clojure would print it.
pub fn squish(tree: &str) -> String {
    tree.lines().map(str::trim).collect::<Vec<_>>().join(" ").trim().to_owned()
}

pub fn parse(parser: &Parser, text: &str) -> String {
    parser.parse(text).unwrap_or_else(|failure| panic!("{failure}")).to_string()
}

/// All parses, sorted, as the order among them is not always defined.
pub fn parses(parser: &Parser, text: &str) -> Vec<String> {
    let mut trees: Vec<_> = match parser.parses(text) {
        Ok(parses) => parses.map(|tree| tree.to_string()).collect(),
        Err(_) => Vec::new(),
    };
    trees.sort();
    trees
}

#[track_caller]
pub fn check_parses(parser: &Parser, text: &str, expected: &[&str]) {
    let mut expected: Vec<_> = expected.iter().map(|tree| squish(tree)).collect();
    expected.sort();
    assert_eq!(parses(parser, text), expected, "{parser}\n{text}");
}
