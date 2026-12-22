# 2. Shaping trees

Previous: [Getting started](01-getting-started.md) |
[Contents](../../README.md#learning-more) |
Next: [Ambiguity](03-ambiguity.md)

A parse tree is most useful if it contains what you care about and nothing
else. Consider sentences in parentheses:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "S = '(' words ')'
     words = word (space word)*
     space = ' '+
     word = letter+
     letter = #'[a-z]'",
).unwrap();
assert_eq!(format!("{:#}", parser.parse("(hi you)").unwrap()), r#"
[:S "("
 [:words
  [:word
   [:letter "h"]
   [:letter "i"]]
  [:space " "]
  [:word
   [:letter "y"]
   [:letter "o"]
   [:letter "u"]]] ")"]"#.trim_start());
```

That is a faithful account of the grammar, but tedious to work with.

## Hiding content

Angle brackets on the right-hand side hide whatever is inside them. The text
must still be there, but it doesn't show up in the tree. Parentheses and spaces
are good candidates:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "S = <'('> words <')'>
     words = word (<space> word)*
     space = ' '+
     word = #'[a-z]+'",
).unwrap();
assert_eq!(
    parser.parse("(hi you)").unwrap().to_string(),
    r#"[:S [:words [:word "hi"] [:word "you"]]]"#,
);
```

The brackets can go around anything: a string, the name of a rule, or a longer
expression such as `<',' space?>`.

Note the other change: a regular expression now matches entire words, which got
rid of the letters.

## Hiding tags

Angle brackets around the name on the left-hand side of a rule do something
different. The content stays, but there is no element for it. The children go
directly into the parent:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "S = <'('> words <')'>
     <words> = word (<space> word)*
     space = ' '+
     word = #'[a-z]+'",
).unwrap();
assert_eq!(
    parser.parse("(hi you)").unwrap().to_string(),
    r#"[:S [:word "hi"] [:word "you"]]"#,
);
```

To summarise:

| Grammar | Text | Tree |
|---|---|---|
| `S = A 'b'; A = 'a'` | `ab` | `[:S [:A "a"] "b"]` |
| `S = <A> 'b'; A = 'a'` | `ab` | `[:S "b"]` |
| `S = A 'b'; <A> = 'a'` | `ab` | `[:S "a" "b"]` |

A good habit is to hide the tags of rules that exist only to organise the
grammar. In this grammar of additions, `term` merely says what can be added, so
the tree is better off without it:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "sum = term (<'+'> term)*
     <term> = number | <'('> sum <')'>
     number = #'[0-9]+'",
).unwrap();
assert_eq!(
    parser.parse("1+(2+3)").unwrap().to_string(),
    r#"[:sum [:number "1"] [:sum [:number "2"] [:number "3"]]]"#,
);
```

If the tag of the *start rule* is hidden, the tree has no root, but consists of
a series of nodes. They are printed in parentheses:

```rust
use instaparse::Parser;

let parser = Parser::new("<S> = A 'b' A; A = 'a'").unwrap();
let tree = parser.parse("aba").unwrap();
assert_eq!(tree.to_string(), r#"([:A "a"] "b" [:A "a"])"#);
assert!(tree.root().is_none());
assert_eq!(tree.nodes().len(), 3);
```

`Tree::nodes` works either way; for a tree with a root, that is the only node.

## Showing hidden parts

While working on a grammar, it can help to see everything. You don't need to
edit the grammar for that. `ParseOptions` holds the settings for a single
parse, and is passed to `parse_with`:

```rust
use instaparse::{ParseOptions, Parser, Unhide};

let parser = Parser::new("S = <'('> words <')'>; <words> = #'[a-z ]+'").unwrap();
let parse = |unhide| {
    let options = ParseOptions::new().unhide(unhide);
    parser.parse_with("(hi you)", &options).unwrap().to_string()
};
assert_eq!(parse(Unhide::Content), r#"[:S "(" "hi you" ")"]"#);
assert_eq!(parse(Unhide::Tags), r#"[:S [:words "hi you"]]"#);
assert_eq!(parse(Unhide::All), r#"[:S "(" [:words "hi you"] ")"]"#);
```

## Output formats

There are two formats for printing trees, named after the Clojure libraries
they come from. The difference is purely cosmetic:

```rust
use instaparse::{OutputFormat, Parser};

let hiccup = Parser::new("S = 'a' B; B = 'b'").unwrap();
let enlive = Parser::builder()
    .output_format(OutputFormat::Enlive)
    .build("S = 'a' B; B = 'b'")
    .unwrap();
let (a, b) = (hiccup.parse("ab").unwrap(), enlive.parse("ab").unwrap());

assert_eq!(a.to_string(), r#"[:S "a" [:B "b"]]"#);
assert_eq!(b.to_string(), r#"{:tag :S, :content ("a" {:tag :B, :content ("b")})}"#);
assert_eq!(a, b);
```

Next: [Ambiguity](03-ambiguity.md)
