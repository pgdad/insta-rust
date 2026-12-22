//! Explores ambiguity: prints the different ways to read the same text.
//!
//! Shows [`Parser::parses`], a way to find the exact spot where two parses
//! differ, and three ways to repair an ambiguous grammar.
//!
//! ```text
//! cargo run --example ambiguity
//! cargo run --example ambiguity -- "S = A A; A = 'a'*" aaa
//! ```

use instaparse::{Element, Node, Parser};

/// The first pair of elements, from the top, that cover the same text but
/// contain something different.
fn first_difference<'a>(a: &'a Element, b: &'a Element) -> Option<(&'a Element, &'a Element)> {
    if a == b {
        return None;
    }
    let mut pairs = a.children().iter().zip(b.children());
    let same_shape = a.children().len() == b.children().len()
        && a.children().iter().zip(b.children()).all(|pair| match pair {
            (Node::Element(x), Node::Element(y)) => x.tag() == y.tag() && x.span() == y.span(),
            (x, y) => x == y,
        });
    if !same_shape {
        return Some((a, b));
    }
    pairs.find_map(|(x, y)| first_difference(x.as_element()?, y.as_element()?))
}

fn explore(title: &str, parser: &Parser, text: &str) {
    println!("== {title}: {text:?}");
    let parses = match parser.parses(text) {
        Ok(parses) => parses,
        Err(failure) => return println!("{failure}\n"),
    };
    // There can be a huge number of parses, so don't try to see them all.
    let trees: Vec<_> = parses.take(5).collect();
    for tree in &trees {
        println!("{tree}");
    }
    if let [first, second, ..] = &trees[..]
        && let (Some(a), Some(b)) = (first.root(), second.root())
        && let Some((a, b)) = first_difference(a, b)
        && let Some(span) = a.span()
    {
        println!("The first two differ in how they read {:?}:", &text[span.range()]);
        println!("  {a}\n  {b}");
    }
    println!();
}

/// `1-2-3` can be read as `(1-2)-3` or as `1-(2-3)`.
const EXPRESSION: &str = "
    expr = expr <'-'> expr | number
    number = #'[0-9]+'";

/// Fixed by recursing only on the left.
const LEFT_ASSOCIATIVE: &str = "
    expr = expr <'-'> number | number
    number = #'[0-9]+'";

/// Every keyword also looks like a name.
const TOKENS: &str = "
    tokens = token (<' '> token)*
    <token> = keyword | name
    keyword = 'if' | 'else'
    name = #'[a-z]+'";

/// Negative lookahead rules out the unwanted parses altogether. The `\b` makes
/// sure that `iffy` remains a name.
fn exact_tokens() -> String {
    TOKENS.replace("keyword | name", r"keyword | !#'(?:if|else)\b' name")
}

fn main() -> Result<(), instaparse::GrammarError> {
    run(&std::env::args().skip(1).collect::<Vec<_>>())
}

fn run(args: &[String]) -> Result<(), instaparse::GrammarError> {
    if let [grammar, text] = args {
        explore("your grammar", &Parser::new(grammar)?, text);
        return Ok(());
    }

    explore("ambiguous expressions", &Parser::new(EXPRESSION)?, "1-2-3");
    explore("left-associative", &Parser::new(LEFT_ASSOCIATIVE)?, "1-2-3");

    explore("ambiguous tokens", &Parser::new(TOKENS)?, "if x");
    // Ordered choice puts the preferred parse first, but keeps the others.
    let preferred = TOKENS.replace("keyword | name", "keyword / name");
    explore("ordered choice", &Parser::new(&preferred)?, "if x");
    explore("negative lookahead", &Parser::new(&exact_tokens())?, "if iffy");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count(grammar: &str, text: &str) -> usize {
        Parser::new(grammar).unwrap().parses(text).unwrap().count()
    }

    #[test]
    fn number_of_parses() {
        // The Catalan numbers.
        assert_eq!(count(EXPRESSION, "1-2-3"), 2);
        assert_eq!(count(EXPRESSION, "1-2-3-4"), 5);
        assert_eq!(count(EXPRESSION, "1-2-3-4-5"), 14);
        assert_eq!(count(LEFT_ASSOCIATIVE, "1-2-3-4-5"), 1);
        assert_eq!(count(TOKENS, "if x else y"), 4);
        assert_eq!(count(&exact_tokens(), "if iffy else x"), 1);
    }

    #[test]
    fn differences() {
        let parser = Parser::new("S = 'x' (A | B); A = C 'c'; B = 'abc'; C = 'ab' | D; D = 'ab'");
        let trees: Vec<_> = parser.unwrap().parses("xabc").unwrap().collect();
        assert_eq!(trees.len(), 3);
        for (i, a) in trees.iter().enumerate() {
            for (j, b) in trees.iter().enumerate() {
                let difference = first_difference(a.root().unwrap(), b.root().unwrap());
                assert_eq!(difference.is_none(), i == j);
            }
        }
    }

    #[test]
    fn samples_run() {
        run(&[]).unwrap();
    }
}
