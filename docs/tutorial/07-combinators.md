# 7. Combinators

Previous: [Transforming trees](06-transforming.md) |
[Contents](../../README.md#learning-more) |
Next: [ABNF](08-abnf.md)

Grammars don't have to be text. The functions in the module `combinators` build
the right-hand sides of rules, and a `Grammar` collects the rules:

```rust
use instaparse::{Grammar, Parser, combinators::*};

let grammar = Grammar::from_iter([
    ("S", star(nt("AB"))),
    ("AB", cat([nt("A"), nt("B")])),
    ("A", plus(string("a"))),
    ("B", plus(string("b"))),
]);
let parser = Parser::from_grammar(grammar, "S").unwrap();
assert_eq!(parser.parse("ab").unwrap().to_string(), r#"[:S [:AB [:A "a"] [:B "b"]]]"#);

// The result is the same as from text.
assert_eq!(parser.to_string(), "S = AB*\nAB = A B\nA = \"a\"+\nB = \"b\"+");
```

The second argument of `from_grammar` is the start rule. To set other options,
use `Parser::builder()` and `build_grammar`.

| Notation | Combinator |
|---|---|
| `A` | `nt("A")` ("nonterminal") |
| `'a'` | `string("a")` |
| `'a'`, ignoring case | `string_ci("a")` |
| `#'[a-z]'` | `regex("[a-z]")` |
| `A B C` | `cat([a, b, c])` |
| `A \| B \| C` | `alt([a, b, c])` |
| `A / B / C` | `ord([a, b, c])` |
| `A?` | `opt(a)` |
| `A*` | `star(a)` |
| `A+` | `plus(a)` |
| `ε` | `epsilon()` |
| `&A` | `look(a)` |
| `!A` | `neg(a)` |
| `<A>` | `hide(a)` |
| `<A> = B` | `("A", hide_tag(b))` |
| ABNF: `2*4A` | `rep(2, 4, a)`, or `rep(2, None, a)` without a limit |
| ABNF: `%x61-7A` | `char_range('a', 'z')` |
| ABNF: `%x61` | `unicode_char('a')` |

## Mixing text and code

Most of a grammar is easier to read as text. It takes a few functions to
combine both:

- `ebnf` turns the right-hand side of a rule into a combinator;
- `ebnf_rules` turns a series of rules into a `Grammar`;
- `abnf` and `abnf_rules` do the same for [ABNF](08-abnf.md).

This is useful if part of a grammar depends on data. Here, the units come from a
list. Pasting them into the text of the grammar would go wrong as soon as one of
them contains a quote, but this doesn't:

```rust
use instaparse::{Parser, combinators::*};

let units = ["m", "kg", "'"];

let mut grammar = ebnf_rules(
    "quantity = number <' '?> unit
     number = #'[0-9]+'",
).unwrap();
grammar.insert("unit", alt(units.map(string)));

let parser = Parser::from_grammar(grammar, "quantity").unwrap();
assert_eq!(
    parser.parse("6'").unwrap().to_string(),
    r#"[:quantity [:number "6"] [:unit "'"]]"#,
);
```

`ebnf_rules` doesn't mind that `unit` is undefined. References are only checked
when the parser is built.

The [`commands`](../../crates/instaparse/examples/commands.rs) example expands on
this.

## Combining grammars

`Grammar` implements `Extend`, so rules can be shared between grammars. A rule
replaces an earlier one of the same name:

```rust
use instaparse::{Parser, combinators::ebnf_rules};

let tokens = ebnf_rules("number = #'[0-9]+'; name = #'[a-z]+'").unwrap();

let mut assignment = ebnf_rules("assignment = name <'='> number").unwrap();
assignment.extend(tokens);

let parser = Parser::from_grammar(assignment.clone(), "assignment").unwrap();
assert_eq!(
    parser.parse("x=1").unwrap().to_string(),
    r#"[:assignment [:name "x"] [:number "1"]]"#,
);

assignment.extend(ebnf_rules("number = #'0x[0-9a-f]+'").unwrap());
let hexadecimal = Parser::from_grammar(assignment, "assignment").unwrap();
assert!(hexadecimal.parse("x=0xff").is_ok());
assert!(hexadecimal.parse("x=1").is_err());
```

`Parser::grammar` gives access to the rules of an existing parser.

## Case-insensitive strings

There are three ways to ignore case:

```rust
use instaparse::{Parser, combinators::*};

// For all strings in the grammar.
let parser = Parser::builder().string_ci(true).build("S = 'Select' ' ' 'x'").unwrap();
assert!(parser.parse("SELECT X").is_ok());

// For some of the rules.
let mut grammar = ebnf_rules("S = keyword ' ' 'x'").unwrap();
grammar.insert("keyword", string_ci("Select"));
let parser = Parser::from_grammar(grammar, "S").unwrap();
let tree = parser.parse("SELECT x").unwrap();
assert!(parser.parse("SELECT X").is_err());

// The tree contains the string as spelled in the grammar.
assert_eq!(tree.to_string(), r#"[:S [:keyword "Select"] " " "x"]"#);

// With a regular expression, it is as spelled in the text.
let parser = Parser::new("S = #'(?i)select'").unwrap();
assert_eq!(parser.parse("SELECT").unwrap().to_string(), r#"[:S "SELECT"]"#);
```

Next: [ABNF](08-abnf.md)
