# Coming from Clojure

This page is for those who know
[instaparse](https://github.com/Engelberg/instaparse) and want to use this port,
or translate a program. The notation for grammars is the same, so grammars can
usually be copied. Take a look at the
[regular expressions](#regular-expressions), though.

## API

### Building parsers

| Clojure | Rust |
|---|---|
| `(insta/parser "S = 'a'")` | `Parser::new("S = 'a'")?` |
| `(insta/parser "S = 'a'" :k v ...)` | `Parser::builder().k(v).build("S = 'a'")?` |
| `(insta/parser "file.bnf")`, a URL, or a resource | `Parser::builder().build_file("file.bnf")?` |
| `(insta/parser grammar-map :start :S)` | `Parser::from_grammar(grammar, "S")?` |
| `(insta/defparser p "S = 'a'" :k v)` | `defparser! { static P = "S = 'a'", k = v; }` |
| `:input-format :abnf` | `.input_format(InputFormat::Abnf)` |
| `:output-format :enlive` | `.output_format(OutputFormat::Enlive)` |
| `:start :A` | `.start("A")` |
| `:string-ci true` | `.string_ci(true)` |
| `:auto-whitespace :standard` or `:comma` | `.auto_whitespace(AutoWhitespace::Standard)` or `Comma` |
| `:auto-whitespace ws-parser` | `.auto_whitespace(&ws_parser)` |
| `:allow-namespaced-nts true` | `.allow_namespaced_nts(true)` |
| `(binding [abnf/*case-insensitive* true] ...)` | `.abnf_case_insensitive(true)` |
| `(insta/set-default-input-format! ...)` | none; share a `ParserBuilder` |
| `(insta/set-default-output-format! ...)` | none; share a `ParserBuilder` |
| printing a parser | `println!("{parser}")` |

### Parsing

| Clojure | Rust |
|---|---|
| `(p text)`, `(insta/parse p text)` | `p.parse(text)` |
| `(insta/parses p text)` | `p.parses(text)` |
| `(insta/parse p text :k v ...)` | `p.parse_with(text, &ParseOptions::new().k(v))` |
| `(insta/parses p text :k v ...)` | `p.parses_with(text, &options)` |
| `:start :A` | `.start("A")` |
| `:partial true` | `.partial(true)` |
| `:unhide :content`, `:tags` or `:all` | `.unhide(Unhide::Content)`, `Tags` or `All` |
| `:optimize :memory` | `.optimize_memory(true)` |
| `:trace true` | `.trace(\|event\| println!("{event}"))` |
| `:total true` | `p.parse_total(text)`, `p.parses_total(text)` and `..._with` |

### Results

| Clojure | Rust |
|---|---|
| `(insta/failure? result)` | `result.is_err()`; for total parsing, `tree.failure().is_some()` |
| `(insta/get-failure result)` | `result.unwrap_err()`; for total parsing, `tree.failure()` |
| `(insta/span tree)` | `tree.span()`, `element.span()` |
| `(insta/add-line-and-column-info-to-metadata text tree)` | `tree.with_line_col(text)`, then `element.line_col()` |
| the same with a starting line and column | `tree.with_line_col_from(text, LineCol { line, column })` |
| `(insta/transform {:A f} tree)` | `Transform::new().on("A", f).eval(&tree)?`, or `apply` |
| `(insta/visualize tree :output-file "t.png")` | `tree.save_image("t.png")?` |
| `(first tree)`, `(:tag tree)` | `element.tag()` |
| `(rest tree)`, `(:content tree)` | `element.children()` |

### Combinators

These are in the module `instaparse::combinators`. Those that take any number of
arguments in Clojure take an array or another iterable.

| Clojure | Rust |
|---|---|
| `Epsilon` | `epsilon()` |
| `(cat a b)`, `(alt a b)`, `(ord a b)` | `cat([a, b])`, `alt([a, b])`, `ord([a, b])` |
| `(opt a)`, `(star a)`, `(plus a)`, `(look a)`, `(neg a)` | the same |
| `(rep m n a)` | `rep(m, n, a)`; `None` for no upper limit |
| `(string s)`, `(string-ci s)` | `string(s)`, `string_ci(s)` |
| `(regexp r)` | `regex(r)` |
| `(unicode-char c)`, `(unicode-char lo hi)` | `unicode_char(c)`, `char_range(lo, hi)` |
| `(nt :A)` | `nt("A")` |
| `(hide a)`, `(hide-tag a)` | `hide(a)`, `hide_tag(a)` |
| `(ebnf "...")`, `(abnf "...")` of a right-hand side | `ebnf("...")?`, `abnf("...")?` |
| `(ebnf "...")`, `(abnf "...")` of rules | `ebnf_rules("...")?`, `abnf_rules("...")?` |
| a map of rules | `Grammar::from_iter([("A", a), ("B", b)])` |
| `(merge g1 g2)` | `g1.extend(g2)` |

## Differences

### Results and failures

Parsing returns `Result<Tree, Failure>`. `parses` returns a `Result` as well, and
if that is `Ok`, there is at least one tree. A total parse can't fail, so it has
its own methods, which return trees directly:

```rust
use instaparse::Parser;

let parser = Parser::new("S = 'a'+").unwrap();
assert!(parser.parse("ab").is_err());
assert!(parser.parses("ab").is_err());

let tree = parser.parse_total("ab");
assert_eq!(tree.to_string(), r#"[:S "a" [:instaparse/failure "b"]]"#);
assert!(tree.failure().is_some());
```

Naming a start rule in `ParseOptions` that doesn't exist is considered a bug in
the program, and causes a panic:

```rust,should_panic
use instaparse::{ParseOptions, Parser};

let parser = Parser::new("S = 'a'+").unwrap();
let _ = parser.parse_with("a", &ParseOptions::new().start("X"));
```

### Trees

There is one type of tree. Hiccup and enlive are only formats for printing it.
Tags are strings, without a colon, and positions are part of the tree rather than
metadata. They are ignored in comparisons:

```rust
use instaparse::{Element, Node, OutputFormat, Parser};

let parser = Parser::new("S = 'a' B; B = 'b'").unwrap();
let tree = parser.parse("ab").unwrap();
let by_hand = Element::new("S", [
    Node::from("a"),
    Element::new("B", [Node::from("b")]).into(),
]);
assert_eq!(tree.root(), Some(&by_hand));
assert_eq!(tree.clone().with_format(OutputFormat::Enlive), tree);
```

### Positions

Spans and the index of a failure are offsets in bytes, unlike the indices of
Java strings. They can be used directly to slice the text. Columns count characters:

```rust
use instaparse::Parser;

let parser = Parser::new("S = 'é' B; B = 'b'").unwrap();
let text = "éb";
let tree = parser.parse(text).unwrap().with_line_col(text);
let b = tree.root().unwrap().child("B").unwrap();
assert_eq!(b.span().unwrap().range(), 2..3);
assert_eq!(&text[b.span().unwrap().range()], "b");
assert_eq!(b.line_col().unwrap().start.column, 2);
```

### Regular expressions

They have the syntax of the [fancy-regex](https://docs.rs/fancy-regex) crate.
Lookaround and backreferences are supported. The most important difference from
Java is that `\s`, `\d` and `\w` match all of Unicode. Write out the characters to
get the behaviour of Java (`(?-u)`, known from the regex crate, isn't supported):

```rust
use instaparse::Parser;

let matches = |grammar, text| Parser::new(grammar).unwrap().parse(text).is_ok();
assert!(matches(r"S = #'\w+'", "é"));
assert!(!matches(r"S = #'[a-zA-Z0-9_]+'", "é"));
```

### Building parsers

`Parser::new` always takes its argument to be a grammar. It never opens a file or
a URL. Use `build_file` for files.

There are no global default formats, as they would affect code elsewhere that
doesn't expect it. Use the same builder several times instead:

```rust
use instaparse::{InputFormat, OutputFormat, Parser};

let builder = Parser::builder()
    .input_format(InputFormat::Abnf)
    .output_format(OutputFormat::Enlive);
let a = builder.build("S = 2\"a\"").unwrap();
let b = builder.build("S = *\"b\"").unwrap();
assert_eq!(a.parse("aa").unwrap().to_string(), r#"{:tag :S, :content ("a" "a")}"#);
assert_eq!(b.parse("").unwrap().to_string(), "{:tag :S, :content nil}");
```

If a grammar and its whitespace parser both define a rule of the same name, that
is an error, `GrammarError::WhitespaceConflict`.

### Transforms

`transform` in Clojure can put anything in the place of an element. In Rust, the
results of a `Transform` all have the same type, `T`. Text and elements for which
there is no function remain, so in general you get a `Value<T>`. `eval` is for
the usual case where only a `T` is left at the end.

Functions receive a single argument, `Args`, from which they take what they need.
They can return an error. See [chapter 6](tutorial/06-transforming.md).

A failure can't be passed to a transform. Use `?` or `and_then`. For several
parses, use `map`.

### Tracing

There is no switch to turn tracing on globally. The `trace` option takes a
function that receives the events. Printing them gives the messages you know.

### Visualization

`save_image` runs Graphviz's `dot`, which must be installed. No other library is
involved. `to_dot` returns the description of the graph.

### Corrections

In a few corner cases, this port doesn't reproduce what the original does:

- Printed grammars have all the parentheses they need, also inside `<...>` and
  around lookahead, so they can be read again.
- Failure messages never list `nil` as a reason. For a negative lookahead they
  say `NOT ...`, and they mention `end-of-string` more consistently.
- In ABNF, repetitions with a minimum, such as `2*x`, can end with empty ones at
  the end of the text.
- The ABNF core rule `CTL` doesn't match `|`.
- Memory optimization knows where chunks end, instead of guessing in some cases.
- Automatic whitespace also works with the character ranges of ABNF.
