//! A calculator: evaluates arithmetic directly on the parse tree with
//! [`Transform`].
//!
//! Shows left recursion (for left-associative operators), right recursion (for
//! powers), automatic whitespace, and errors raised by transform functions.
//!
//! ```text
//! cargo run --example calculator                  # some sample expressions
//! cargo run --example calculator -- '2 * (3 + 4)' # your own
//! cargo run --example calculator -- --repl        # read lines from stdin
//! ```

use std::io::BufRead as _;
use std::sync::LazyLock;

use instaparse::{AutoWhitespace, BoxError, Parser, Transform, TransformError};

/// One rule per level of precedence. Tags are hidden where a rule only exists
/// to express precedence, so that the tree contains nothing but operations.
const GRAMMAR: &str = r"
    <expr>    = sum
    <sum>     = product | add | sub
    add       = sum <'+'> product
    sub       = sum <'-'> product
    <product> = unary | mul | div
    mul       = product <'*'> unary
    div       = product <'/'> unary
    <unary>   = power | neg
    neg       = <'-'> unary
    <power>   = atom | pow
    pow       = atom <'^'> unary
    <atom>    = number | <'('> sum <')'>
    number    = #'[0-9]+(\.[0-9]+)?'
";

static PARSER: LazyLock<Parser> = LazyLock::new(|| {
    let builder = Parser::builder().auto_whitespace(AutoWhitespace::Standard);
    builder.build(GRAMMAR).expect("the grammar is valid")
});

fn evaluator() -> Transform<'static, f64> {
    Transform::new()
        // `args.data()` turns the operands into an array of the right size.
        .on("add", |args| args.data().map(|[a, b]| a + b).map_err(BoxError::from))
        .on("sub", |args| args.data().map(|[a, b]| a - b).map_err(BoxError::from))
        .on("mul", |args| args.data().map(|[a, b]| a * b).map_err(BoxError::from))
        .on("pow", |args| args.data().map(|[a, b]| f64::powf(a, b)).map_err(BoxError::from))
        .on("neg", |args| args.data().map(|[a]| -a).map_err(BoxError::from))
        .on("div", |args| {
            let [a, b] = args.data()?;
            if b == 0.0 { Err("division by zero".into()) } else { Ok(a / b) }
        })
        .on("number", |args| Ok(args.text().parse()?))
}

fn calculate(text: &str) -> Result<f64, String> {
    let tree = PARSER.parse(text).map_err(|failure| failure.to_string())?;
    evaluator().eval(&tree).map_err(|error| describe(text, error))
}

/// Quotes the part of the input that the error is about.
fn describe(text: &str, error: TransformError) -> String {
    // Spans include the whitespace in front of the first token.
    let culprit = error.span().map_or("", |span| text[span.range()].trim());
    format!("Error in `{culprit}`: {}", error.into_source())
}

fn report(text: &str) {
    match calculate(text) {
        Ok(result) => println!("{text} = {result}"),
        Err(message) => println!("{message}"),
    }
}

fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.is_empty() {
        for text in ["1 - 2 - 3", "2 ^ 3 ^ 2", "-(1.5 + 2) * 4", "1 + 2 / (3 - 3)", "1 + * 2"] {
            report(text);
        }
    } else if args[0] == "--repl" {
        for line in std::io::stdin().lock().lines() {
            report(&line?);
        }
    } else {
        report(&args.join(" "));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn associativity_and_precedence() {
        assert_eq!(calculate("1 - 2 - 3"), Ok(-4.0));
        assert_eq!(calculate("2 ^ 3 ^ 2"), Ok(512.0));
        assert_eq!(calculate("-2 ^ 2"), Ok(-4.0));
        assert_eq!(calculate(" 1+2*(3-4) / 0.5 "), Ok(-3.0));
    }

    #[test]
    fn the_grammar_is_unambiguous() {
        assert_eq!(PARSER.parses("1 - -2 * 3 ^ -4 + (5)").unwrap().count(), 1);
    }

    #[test]
    fn errors_say_where() {
        assert_eq!(
            calculate("1 + 2 / (3 - 3)"),
            Err("Error in `2 / (3 - 3)`: division by zero".into())
        );
        assert!(calculate("1 + * 2").unwrap_err().starts_with("Parse error at line 1, column 5:"));
    }
}
