# 5. Errors, partial and total parsing

Previous: [Regular expressions, lookahead and ordered choice](04-regexes-lookahead-ordered-choice.md) |
[Contents](../../README.md#learning-more) |
Next: [Transforming trees](06-transforming.md)

## When a text doesn't parse

`parse` returns a `Failure` if the text doesn't conform to the grammar. It
describes the furthest point the parser got to, and everything that would have
allowed it to go on:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "list = <'['> number (<','> number)* <']'>
     number = #'[0-9]+'",
).unwrap();
let failure = parser.parse("[1,2;3]").unwrap_err();
assert_eq!(failure.to_string(), r#"
Parse error at line 1, column 5:
[1,2;3]
    ^
Expected one of:
"]" (followed by end-of-string)
",""#.trim_start());
```

`Failure` implements `std::error::Error`, so it works with `?`. For error
messages of your own, there are methods to get at the parts:

```rust
use instaparse::{Expected, Parser};

let parser = Parser::new("S = 'é' 'b' 'c'").unwrap();
let failure = parser.parse("éx").unwrap_err();

assert_eq!((failure.line(), failure.column()), (1, 2));
assert_eq!(failure.index(), 2); // in bytes: `é` takes up two
assert_eq!(failure.text(), "éx");
assert_eq!(failure.reasons().len(), 1);
assert_eq!(failure.reasons()[0].expected, Expected::String("b".into()));
```

Regular expressions are listed as they are written in the grammar, which won't
mean much to people who don't know it. The
[`config`](../../crates/instaparse/examples/config.rs) example translates them
into words.

## When the grammar is wrong

`Parser::new` returns a `GrammarError` for grammars it can't make sense of:

```rust
use instaparse::{GrammarError, Parser};

let error = Parser::new("S = 'a' B").unwrap_err();
assert!(matches!(&error, GrammarError::UndefinedRule(name) if name == "B"));
assert_eq!(
    error.to_string(),
    "`B` occurs on the right-hand side of the grammar, but not on the left",
);

// A mistake in the notation is a parse error, too.
let error = Parser::new("S = 'a' )").unwrap_err();
let GrammarError::Syntax(failure) = error else { panic!() };
assert_eq!(failure.column(), 9);
```

Asking for a start rule that doesn't exist is an error when building a parser,
but a panic when it is done with `ParseOptions::start`.

## Trying out single rules

To find out which part of a grammar is to blame, test the rules one at a time.
Any rule can serve as the start rule:

```rust
use instaparse::{ParseOptions, Parser};

let parser = Parser::new("S = AB*; AB = A B; A = 'a'+; B = 'b'+").unwrap();
let options = ParseOptions::new().start("A");
assert_eq!(parser.parse_with("aaa", &options).unwrap().to_string(), r#"[:A "a" "a" "a"]"#);
assert!(parser.parse_with("aab", &options).is_err());
```

`Parser::builder().start("A")` sets the start rule for good.

## Partial parsing

Normally, a tree has to cover the text from beginning to end. With the `partial`
option, it may stop earlier:

```rust
use instaparse::{ParseOptions, Parser};

let parser = Parser::new("S = 'a'+").unwrap();
let options = ParseOptions::new().partial(true);

let mut trees: Vec<_> =
    parser.parses_with("aaab", &options).unwrap().map(|tree| tree.to_string()).collect();
trees.sort_by_key(String::len);
assert_eq!(trees, [r#"[:S "a"]"#, r#"[:S "a" "a"]"#, r#"[:S "a" "a" "a"]"#]);
```

`parse_with` then returns just one of these, and not necessarily the longest.
`Tree::span` says how far a tree goes, so you can choose:

```rust
use instaparse::{ParseOptions, Parser};

let parser = Parser::new("S = 'a'+").unwrap();
let options = ParseOptions::new().partial(true);
let text = "aaab";
let longest =
    parser.parses_with(text, &options).unwrap().max_by_key(|tree| tree.span().end).unwrap();
assert_eq!(&text[longest.span().end..], "b");
```

## Total parsing

The place where the parser gives up may be far from the actual mistake. In such
cases it helps to see the tree as far as it had been built. `parse_total` always
returns a tree, and puts the rest of the text in an element with the tag
`instaparse/failure`:

```rust
use instaparse::{Element, Parser};

let parser = Parser::new("S = 'a'+").unwrap();
let tree = parser.parse_total("aaba");
assert_eq!(tree.to_string(), r#"[:S "a" "a" [:instaparse/failure "ba"]]"#);

// The details are the same as for `parse`.
let failure = tree.failure().unwrap();
assert_eq!(failure.column(), 3);

// Code that walks the tree can recognise the spot.
assert!(tree.descendants().any(Element::is_failure));
```

The failure appears where the missing token would have been. If that token is
hidden by the grammar, then so is the failure! To check whether parsing
succeeded, always use `Tree::failure`, and unhide the content if you want to see
the spot. Here, `two` lacks its closing quote. The parser takes the one before
`three` for it, and then trips over what follows:

```rust
use instaparse::{ParseOptions, Parser, Unhide};

let parser = Parser::new(
    "S = (phrase <' '?>)*
     phrase = <'\"'> #'[^\"]*' <'\"'>",
).unwrap();
let text = r#""one" "two "three""#;

let tree = parser.parse_total(text);
assert_eq!(tree.to_string(), r#"[:S [:phrase "one"] [:phrase "two "]]"#);
assert_eq!(tree.failure().unwrap().column(), 13);

let options = ParseOptions::new().unhide(Unhide::Content);
let tree = parser.parse_total_with(text, &options);
let rest = tree.descendants().find(|e| e.is_failure()).unwrap();
assert_eq!(rest.text(), "three\"");
```

If there is nothing wrong with the text, the tree is the same as that from
`parse`, and `failure` returns `None`.

There is also `parses_total`. It gives all parses, or, if there are none, all
the ways to parse the text up to the failure.

## Lines and columns

Elements know their position in the text as a range of byte offsets. To get
lines and columns, call `with_line_col` with the original text. It takes another
pass over the tree, which is why it isn't done automatically:

```rust
use instaparse::Parser;

let parser = Parser::new(r"S = word (<#'\s+'> word)*; word = #'\w+'").unwrap();
let text = "one two\nthree";
let tree = parser.parse(text).unwrap().with_line_col(text);

let three = tree.descendants().last().unwrap();
assert_eq!(three.span().unwrap().range(), 8..13);

let position = three.line_col().unwrap();
assert_eq!((position.start.line, position.start.column), (2, 1));
assert_eq!((position.end.line, position.end.column), (2, 6));
```

Lines and columns count from 1, and columns count characters. The end is
exclusive. If the text is only part of a file, use `with_line_col_from` to say
where it begins.

Use this for mistakes that only become apparent after parsing, such as a
reference to something that isn't defined. The
[`config`](../../crates/instaparse/examples/config.rs) example does.

Next: [Transforming trees](06-transforming.md)
