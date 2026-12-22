# 3. Ambiguity

Previous: [Shaping trees](02-shaping-trees.md) |
[Contents](../../README.md#learning-more) |
Next: [Regular expressions, lookahead and ordered choice](04-regexes-lookahead-ordered-choice.md)

A grammar is *ambiguous* if there is a text with more than one parse tree. This
one splits a run of a's in two, but doesn't say where:

```text
S = A A
A = 'a'*
```

`parse` returns one of the possible trees. `parses` finds them all:

```rust
use instaparse::Parser;

let ambiguous = Parser::new("S = A A; A = 'a'*").unwrap();
let mut trees: Vec<_> =
    ambiguous.parses("aaa").unwrap().map(|tree| tree.to_string()).collect();
trees.sort();
assert_eq!(trees, [
    r#"[:S [:A "a" "a" "a"] [:A]]"#,
    r#"[:S [:A "a" "a"] [:A "a"]]"#,
    r#"[:S [:A "a"] [:A "a" "a"]]"#,
    r#"[:S [:A] [:A "a" "a" "a"]]"#,
]);
```

The trees are sorted here because the order in which they are found isn't
specified. Don't rely on `parse` to return any particular one of them, either.

## Infinitely many parses

`parses` returns an iterator that looks for the next tree only when you ask for
it. That matters, as the number of trees can grow exponentially with the length
of the text, and may even be infinite:

```rust
use instaparse::Parser;

let endless = Parser::new("S = S | 'a'").unwrap();
assert_eq!(endless.parses("a").unwrap().take(100).count(), 100);
```

So use `take` unless you are sure about the grammar.

## What it is good for

Sometimes ambiguity is harmless, because any of the trees will do. Then there
is no need to do anything about it.

More often, ambiguity is a mistake, and the text isn't understood the way you
intended. Here, nothing says whether `1-2-3` means `(1-2)-3` or `1-(2-3)`:

```rust
use instaparse::Parser;

let parser = Parser::new("expr = expr <'-'> expr | #'[0-9]+'").unwrap();
let mut trees: Vec<_> =
    parser.parses("1-2-3").unwrap().map(|tree| tree.to_string()).collect();
trees.sort();
assert_eq!(trees, [
    r#"[:expr [:expr "1"] [:expr [:expr "2"] [:expr "3"]]]"#,
    r#"[:expr [:expr [:expr "1"] [:expr "2"]] [:expr "3"]]"#,
]);
```

Recursing only on the left settles the matter:

```rust
use instaparse::Parser;

let parser = Parser::new("expr = expr <'-'> num | num; num = #'[0-9]+'").unwrap();
let mut trees = parser.parses("1-2-3").unwrap();
assert_eq!(
    trees.next().unwrap().to_string(),
    r#"[:expr [:expr [:expr [:num "1"]] [:num "2"]] [:num "3"]]"#,
);
assert!(trees.next().is_none());
```

It pays to test a grammar for ambiguity with typical texts. A helper for unit
tests might look like this:

```rust
use instaparse::{Parser, Tree};

/// Parses `text`, and makes sure that there is only one way to do so.
fn parse_unambiguously(parser: &Parser, text: &str) -> Tree {
    let mut parses = parser.parses(text).unwrap_or_else(|failure| panic!("{failure}"));
    let first = parses.next().unwrap();
    if let Some(second) = parses.next() {
        panic!("{text:?} is ambiguous:\n{first}\n{second}");
    }
    first
}

let parser = Parser::new("S = A 'b'; A = 'a'*").unwrap();
assert_eq!(parse_unambiguously(&parser, "ab").to_string(), r#"[:S [:A "a"] "b"]"#);
```

## Hidden ambiguity

`parses` doesn't tell you about ambiguity in hidden parts of the grammar. Trees
that differ only in what is hidden count as one. The parser may still have a lot
of extra work because of it. A common cause is whitespace that can be divided up
in different ways. To find such problems, reveal what is hidden:

```rust
use instaparse::{ParseOptions, Parser, Unhide};

let parser = Parser::new("S = 'a' <ws> <ws> 'b'; ws = ' '*").unwrap();
assert_eq!(parser.parses("a  b").unwrap().count(), 1);

let options = ParseOptions::new().unhide(Unhide::All);
let mut trees: Vec<_> =
    parser.parses_with("a  b", &options).unwrap().map(|tree| tree.to_string()).collect();
trees.sort();
assert_eq!(trees, [
    r#"[:S "a" [:ws " " " "] [:ws] "b"]"#,
    r#"[:S "a" [:ws " "] [:ws " "] "b"]"#,
    r#"[:S "a" [:ws] [:ws " " " "] "b"]"#,
]);
```

The next chapter has more ways to deal with ambiguity. The
[`ambiguity`](../../crates/instaparse/examples/ambiguity.rs) example finds the
spot where two trees differ.

Next: [Regular expressions, lookahead and ordered choice](04-regexes-lookahead-ordered-choice.md)
