# 1. Getting started

[Contents](../../README.md#learning-more) | Next: [Shaping trees](02-shaping-trees.md)

## A first parser

Add the library to your `Cargo.toml`:

```toml
[dependencies]
instaparse = { git = "https://github.com/pgdad/insta-rust" }
```

Here is a grammar as you might find it in a textbook. It describes runs of a's,
each followed by a run of b's:

```text
S = AB*
AB = A B
A = 'a'+
B = 'b'+
```

Each line is a *rule*: a name, and a description of the text it stands for.
Quoted strings stand for themselves, `*` means "any number of times", and `+`
means "at least once". Parts that follow one another are written next to each
other. The first rule describes the text as a whole.

That grammar is all it takes to make a parser:

```rust
use instaparse::Parser;

let as_and_bs = Parser::new(
    "S = AB*
     AB = A B
     A = 'a'+
     B = 'b'+",
).unwrap();

let tree = as_and_bs.parse("aabbab").unwrap();
assert_eq!(
    tree.to_string(),
    r#"[:S [:AB [:A "a" "a"] [:B "b" "b"]] [:AB [:A "a"] [:B "b"]]]"#,
);
```

The result is a tree with an *element* for every use of a rule. When printed,
an element is a pair of brackets containing its *tag* (the name of the rule)
and its children. The children are either elements or text.

This tutorial uses `unwrap` to keep the examples short. `Parser::new` returns
an error if there is something wrong with the grammar, and `parse` returns one
if the text doesn't conform to it. [Chapter 5](05-errors.md) is about errors.

## Looking at trees

Printing with `{:#}` puts elements on lines of their own, which helps with
large trees:

```rust
use instaparse::Parser;

let parser = Parser::new("S = A B; A = 'a'+; B = 'b'").unwrap();
let tree = parser.parse("aab").unwrap();
assert_eq!(format!("{tree:#}"), r#"
[:S
 [:A "a" "a"]
 [:B "b"]]"#.trim_start());
```

In code, `Tree::root` gives you the outermost element. From there, use
`children`, `elements` (children without the text), `child` (the first one with
a given tag), `descendants` and `text`:

```rust
use instaparse::{Node, Parser};

let parser = Parser::new(
    "date = year '-' month '-' day
     year = #'[0-9]{4}'
     month = #'[0-9]{2}'
     day = #'[0-9]{2}'",
).unwrap();
let tree = parser.parse("2013-04-09").unwrap();

let date = tree.root().unwrap();
assert_eq!(date.tag(), "date");
assert_eq!(date.children().len(), 5);
assert_eq!(date.children()[1], Node::from("-"));
assert_eq!(date.child("month").unwrap().text(), "04");

// All text below an element, joined together.
assert_eq!(date.text(), "2013-04-09");

// Every element knows which part of the text it covers, in bytes.
let day = tree.descendants().find(|e| e.tag() == "day").unwrap();
assert_eq!(day.span().unwrap().range(), 8..10);
```

`#'...'` is a regular expression. There is more about them in
[chapter 4](04-regexes-lookahead-ordered-choice.md).

## Notation

The library is flexible about notation, since there are many dialects of EBNF.
These grammars all mean the same:

```rust
use instaparse::Parser;

let variants = [
    "S = A B?  A = 'a'*  B = 'b'",
    "S : A [B] ; A : {'a'} ; B : 'b' ;",
    "S ::= A, [B]. A ::= {'a'}. B ::= \"b\".",
    "S := A B?
     A := 'a'* (* any number of a's *)
     B := 'b'",
];
for grammar in variants {
    // Printing a parser shows its grammar in a uniform notation.
    assert_eq!(
        Parser::new(grammar).unwrap().to_string(),
        "S = A B?\nA = \"a\"*\nB = \"b\"",
    );
}
```

Neither line breaks nor semicolons are needed between rules. The
[README](../../README.md#notation) has a table with all of the notation.

Two parts of it are worth pointing out:

- `|` separates alternatives, and binds less tightly than concatenation:
  `'a' 'b' | 'c'` matches `ab` or `c`.
- `ε`, `epsilon` or an empty string stand for nothing at all, as in
  `S = 'a' S | ε`.

### Backslashes and quotes

Regular expressions and escape sequences need backslashes, and Rust strings
process those too. It is easiest to write grammars as raw strings, `r"..."`, or
`r#"..."#` if they contain double quotes:

```rust
use instaparse::Parser;

let parser = Parser::new(r#"
    S = word (<#'\s+'> word)*
    word = #'\w+' | '"' #'[^"]*' '"' | '\'' #'[^\']*' '\''
"#).unwrap();
assert_eq!(
    parser.parse("one \"two three\"").unwrap().to_string(),
    r#"[:S [:word "one"] [:word "\"" "two three" "\""]]"#,
);
```

Strings in a grammar understand `\n`, `\r`, `\t`, `\b`, `\f`, `\\`, `\'`, `\"`,
octal escapes such as `\101` and Unicode escapes such as `\u00e9`.

## Recursion

A rule can refer to itself, directly or by way of other rules. This is what
distinguishes grammars from regular expressions. Here is a parser for nested
parentheses:

```rust
use instaparse::Parser;

let nested = Parser::new("S = '(' S ')' S | ε").unwrap();
assert!(nested.parse("(()())()").is_ok());
assert!(nested.parse("(()").is_err());
```

Many parsing tools don't allow a rule to begin with itself. Here it makes no
difference, and you can choose the kind of recursion that gives the tree you
want:

```rust
use instaparse::Parser;

let right = Parser::new("S = 'a' S | ε").unwrap();
assert_eq!(right.parse("aaa").unwrap().to_string(), r#"[:S "a" [:S "a" [:S "a" [:S]]]]"#);

let left = Parser::new("S = S 'a' | ε").unwrap();
assert_eq!(left.parse("aaa").unwrap().to_string(), r#"[:S [:S [:S [:S] "a"] "a"] "a"]"#);

// Recursion that leads nowhere is an ordinary parse error.
assert!(Parser::new("S = S").unwrap().parse("a").is_err());
```

Use `*` and `+` for simple repetition. The trees are flat, and parsing is
faster.

## Where to keep parsers

Building a parser takes much longer than parsing a short text, so don't do it
again for every text. Parsers are immutable, can be shared between threads, and
are cheap to clone. The easiest way to have one available everywhere is the
`defparser!` macro:

```rust
use instaparse::defparser;

defparser! {
    /// An amount of money.
    pub static AMOUNT = "amount = number <' '> currency
                         number = #'[0-9]+'
                         currency = 'EUR' | 'USD'";
}

assert_eq!(
    AMOUNT.parse("12 EUR").unwrap().to_string(),
    r#"[:amount [:number "12"] [:currency "EUR"]]"#,
);
```

It checks the grammar when your program is compiled. This one refers to a rule
that doesn't exist, so it doesn't compile:

```rust,compile_fail
instaparse::defparser! {
    static AMOUNT = "amount = number currency
                     number = #'[0-9]+'";
}
```

Write `file("path")` instead of the string to keep the grammar in a file. The
path is relative to the directory of `Cargo.toml`. The
[`filter`](../../crates/instaparse/examples/filter.rs) example does this.

To read a grammar from a file when the program runs, use `build_file`:

```rust,no_run
use instaparse::Parser;

let parser = Parser::builder().build_file("my-grammar.ebnf").unwrap();
```

`Parser::builder` is also the place to set options, and we will meet several.
Building doesn't use up the builder, so one set of options can serve for many
grammars.

Next: [Shaping trees](02-shaping-trees.md)
