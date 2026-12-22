# instaparse for Rust

What if context-free grammars were as easy to use as regular expressions?

This library turns grammars written in standard notation (EBNF or ABNF) into
parsers that produce trees. It is a Rust port of the Clojure library
[instaparse](https://github.com/Engelberg/instaparse) by Mark Engelberg.

```rust
use instaparse::{Parser, Transform};

let arithmetic = Parser::new(
    "expr = add-sub
     <add-sub> = mul-div | add | sub
     add = add-sub <'+'> mul-div
     sub = add-sub <'-'> mul-div
     <mul-div> = term | mul | div
     mul = mul-div <'*'> term
     div = mul-div <'/'> term
     <term> = number | <'('> add-sub <')'>
     number = #'[0-9]+'",
).unwrap();

// The grammar decides what the tree looks like.
let tree = arithmetic.parse("1-2/(3-4)+5*6").unwrap();
assert_eq!(format!("{tree:#}"), r#"
[:expr
 [:add
  [:sub
   [:number "1"]
   [:div
    [:number "2"]
    [:sub
     [:number "3"]
     [:number "4"]]]]
  [:mul
   [:number "5"]
   [:number "6"]]]]"#.trim_start());

// Trees are easily turned into something else, such as a number.
let evaluate = Transform::<i64>::new()
    .on("number", |args| Ok(args.text().parse()?))
    .on("add", |args| { let [a, b] = args.data()?; Ok(a + b) })
    .on("sub", |args| { let [a, b] = args.data()?; Ok(a - b) })
    .on("mul", |args| { let [a, b] = args.data()?; Ok(a * b) })
    .on("div", |args| { let [a, b] = args.data()?; Ok(a / b) })
    .on("expr", |args| { let [value] = args.data()?; Ok(value) });
assert_eq!(evaluate.eval(&tree).unwrap(), 33);

// Errors say what went wrong, and where.
let failure = arithmetic.parse("1-*2").unwrap_err();
assert_eq!(failure.to_string(), r##"
Parse error at line 1, column 3:
1-*2
  ^
Expected one of:
"("
#"[0-9]+""##.trim_start());
```

## Installation

The crate is not published on crates.io. Depend on the Git repository:

```toml
[dependencies]
instaparse = { git = "https://github.com/pgdad/insta-rust" }
```

It needs Rust 1.89 or later. The `defparser!` macro is behind the feature
`macros`, which is on by default.

## Features

- **Any context-free grammar works**: left-recursive, right-recursive and
  ambiguous ones, without rewriting them to suit the parser.
- **Regular expressions, lookahead, negative lookahead and ordered choice**
  extend grammars beyond what is context-free.
- **The grammar shapes the tree.** Angle brackets hide what you don't need.
- **All parses** of an ambiguous text can be enumerated, on demand.
- **Errors** give the line, the column, and everything that was expected there.
- **Total parsing** embeds the failure in the tree instead of giving up.
- **Positions**: every element knows which part of the text it came from.
- **Transforms** convert trees into your own data types.
- **Combinators** build grammars in code, and mix with textual fragments.
- **`defparser!`** checks grammars at compile time.
- **ABNF**, the notation used in RFCs, is supported as well as EBNF.
- **Automatic whitespace**, **tracing**, and tree drawings using Graphviz.

It is a tool for flexibility rather than top speed or low memory use: the whole
text and many intermediate results are kept in memory. A hand-written parser
will do better on both counts.

## Learning more

The tutorial introduces everything step by step:

1. [Getting started](docs/tutorial/01-getting-started.md)
2. [Shaping trees](docs/tutorial/02-shaping-trees.md)
3. [Ambiguity](docs/tutorial/03-ambiguity.md)
4. [Regular expressions, lookahead and ordered choice](docs/tutorial/04-regexes-lookahead-ordered-choice.md)
5. [Errors, partial and total parsing](docs/tutorial/05-errors.md)
6. [Transforming trees](docs/tutorial/06-transforming.md)
7. [Combinators](docs/tutorial/07-combinators.md)
8. [ABNF](docs/tutorial/08-abnf.md)
9. [Automatic whitespace](docs/tutorial/09-auto-whitespace.md)
10. [Debugging and performance](docs/tutorial/10-debugging-and-performance.md)

If you know the Clojure library, start with
[Coming from Clojure](docs/from-clojure.md).

For the API reference, run `cargo doc --open -p instaparse`.

There are also complete programs, each with tests. Run them with
`cargo run --example <name>`:

| Example | What it shows |
|---|---|
| [`calculator`](crates/instaparse/examples/calculator.rs) | evaluating arithmetic with a `Transform`; a REPL |
| [`json`](crates/instaparse/examples/json.rs) | a parser that produces a Rust enum |
| [`config`](crates/instaparse/examples/config.rs) | an INI file; readable errors with line and column |
| [`uri`](crates/instaparse/examples/uri.rs) | the ABNF grammar of an RFC |
| [`lisp`](crates/instaparse/examples/lisp.rs) | an interpreter: text to tree to AST to value |
| [`filter`](crates/instaparse/examples/filter.rs) | a query language; `defparser!` with a [grammar file](crates/instaparse/examples/filter.ebnf) |
| [`commands`](crates/instaparse/examples/commands.rs) | a grammar that depends on data known at run time |
| [`ambiguity`](crates/instaparse/examples/ambiguity.rs) | finding and repairing ambiguity |
| [`debugging`](crates/instaparse/examples/debugging.rs) | tracing, statistics, drawing trees |

## Notation

| Category | Notation | Example |
|---|---|---|
| Rule | `:` `:=` `::=` `=` | `S = A` |
| End of rule (optional) | `;` `.` | `S = A;` |
| Alternation | `\|` | `A \| B` |
| Concatenation | whitespace or `,` | `A B` |
| Grouping | `()` | `(A \| B) C` |
| Optional | `?` `[]` | `A?` `[A]` |
| One or more | `+` | `A+` |
| Zero or more | `*` `{}` | `A*` `{A}` |
| String | `""` `''` | `'a'` `"a"` |
| Regular expression | `#""` `#''` | `#'[a-z]+'` `#"[a-z]+"` |
| Nothing | `Epsilon` `epsilon` `EPSILON` `eps` `ε` `""` `''` | `S = 'a' S \| ε` |
| Comment | `(* *)` | `(* like this (* or this *) *)` |
| Hide content | `<>` on the right | `S = <A> B` |
| Hide tag | `<>` on the left | `<S> = A B` |
| Lookahead | `&` | `&A` |
| Negative lookahead | `!` | `!A` |
| Ordered choice | `/` | `A / B` |

The first rule is where parsing starts. [Chapter 8](docs/tutorial/08-abnf.md)
has the corresponding table for ABNF.

## From Clojure to Rust

The essentials; [Coming from Clojure](docs/from-clojure.md) has the rest.

| Clojure | Rust |
|---|---|
| `(insta/parser "...")` | `Parser::new("...")?` |
| `(insta/parser "..." :start :A, ...)` | `Parser::builder().start("A").build("...")?` |
| `(insta/defparser p "...")` | `defparser! { static P = "..."; }` |
| `(p text)`, `(insta/parse p text)` | `p.parse(text)` |
| `(insta/parses p text)` | `p.parses(text)` |
| `(p text :start :A, :partial true)` | `p.parse_with(text, &ParseOptions::new().start("A").partial(true))` |
| `(p text :total true)` | `p.parse_total(text)` |
| `(insta/failure? result)` | `result.is_err()` |
| `(insta/transform {:A f} tree)` | `Transform::new().on("A", f).eval(&tree)` |
| `(insta/span tree)` | `tree.span()`, `element.span()` |
| `(insta/visualize tree)` | `tree.save_image("tree.png")`, `tree.to_dot()` |

### Differences

Grammars can usually be carried over as they are. What to watch out for:

- Spans and indices are byte offsets into the UTF-8 text, so they can be used
  for slicing. Columns count characters.
- Regular expressions have the syntax of the
  [fancy-regex](https://docs.rs/fancy-regex) crate. Lookaround and
  backreferences work, but `\s`, `\d` and `\w` match all of Unicode, unlike in
  Java.
- Parsing returns `Result<Tree, Failure>`. Total parsing never fails, so it has
  methods of its own: `parse_total` and `parses_total`.
- Naming a start rule in `ParseOptions` that doesn't exist causes a panic.
- There are no global defaults for formats. Share a `ParserBuilder` instead.
- `Parser::new` takes a grammar, never a file name or URL. Use
  `ParserBuilder::build_file` for files.
- Automatic whitespace reports it as an error if the grammar and the whitespace
  parser define a rule of the same name.
- There is a single type of tree. Hiccup and enlive are merely two formats for
  displaying it.
- Comparing trees ignores spans.
- Trees are drawn by running Graphviz's `dot`.

### Conformance

The test suite includes the tests of the original, and replays what the original
did with almost 20,000 combinations of grammar, text and options, most of them
generated at random. The few places where this port deliberately behaves
differently are listed in [Coming from Clojure](docs/from-clojure.md#corrections).
The script that records the results is in [tools/conformance](tools/conformance).

## License

[Eclipse Public License 1.0](LICENSE), like the original.

Instaparse was designed and written by Mark Engelberg. This port follows his
algorithm, notation and documentation closely; mistakes in it are its own.
