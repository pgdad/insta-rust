# 8. ABNF

Previous: [Combinators](07-combinators.md) |
[Contents](../../README.md#learning-more) |
Next: [Automatic whitespace](09-auto-whitespace.md)

Augmented Backus-Naur form is the notation used by RFCs to specify protocols
([RFC 5234](https://www.rfc-editor.org/rfc/rfc5234)). It can't do more than
EBNF, so you only need this chapter if you have a grammar that is written in it.
Such grammars often work as they are, or nearly so:

```rust
use instaparse::{InputFormat, Parser};

let parser = Parser::builder()
    .input_format(InputFormat::Abnf)
    .build(r#"
        request-line = method SP path SP version CRLF
        method       = "GET" / "HEAD"
        method       =/ "POST"            ; adds an alternative
        path         = 1*("/" *(ALPHA / DIGIT))
        version      = "HTTP/" DIGIT "." DIGIT
    "#)
    .unwrap();
assert_eq!(parser.parse("GET /a1 HTTP/1.1\r\n").unwrap().to_string(), concat!(
    r#"[:request-line [:method "GET"] [:SP " "] "#,
    r#"[:path "/" [:ALPHA "a"] [:DIGIT "1"]] [:SP " "] "#,
    r#"[:version "HTTP/" [:DIGIT "1"] "." [:DIGIT "1"]] [:CRLF "\r\n"]]"#,
));
```

With `defparser!`, add the option `input_format = abnf`.

## Notation

| Category | Notation | Example |
|---|---|---|
| Rule | `=` | `S = A` |
| Another alternative for a rule | `=/` | `S =/ B` |
| Alternation | `/` | `A / B` |
| Concatenation | whitespace | `A B` |
| Grouping | `()` | `(A / B) C` |
| Optional | `[]` or `*1` | `[A]` `*1A` |
| Zero or more | `*` | `*A` |
| One or more | `1*` | `1*A` |
| Other repetition | `n*m`, `n*`, `*m`, `n` | `2*4A` `2*A` `*4A` `3A` |
| String | `""` | `"a"` |
| Character by its code | `%x` `%d` `%b` | `%x41` `%d65` `%b1000001` |
| Several characters | `.` | `%x0D.0A` |
| Range of characters | `-` | `%x30-39` |
| Comment | `;` | `; until the end of the line` |

Mind these differences from EBNF:

- `/` is *unordered* choice. There is no ordered choice.
- Repetition is written in front of the element.
- Strings ignore case, and have no escape sequences. As mentioned in the
  [previous chapter](07-combinators.md#case-insensitive-strings), the tree
  contains them as spelled in the grammar. The builder option
  `string_ci(false)` makes them case-sensitive.
- Concatenation needs whitespace: `(A B) C` rather than `(A B)C`.

These extensions aren't part of the standard, but work the same as in EBNF:

| Category | Notation | Example |
|---|---|---|
| String | `''` | `'a'` |
| Regular expression | `#""` `#''` | `#'[a-z]+'` |
| Lookahead | `&` | `&A` |
| Negative lookahead | `!` | `!A` |
| Hide content or tags | `<>` | `S = <A> B` |

In RFCs, angle brackets may enclose a description in prose, as in
`<a prime number>`. Look out for these when you copy a grammar, and replace them
by something that a parser can understand.

## Predefined rules

The core rules of the standard are available in every ABNF grammar, unless it
defines them itself:

| Rule | Meaning |
|---|---|
| `ALPHA` | an ASCII letter |
| `BIT` | `0` or `1` |
| `CHAR` | any ASCII character except NUL |
| `CR`, `LF`, `CRLF` | carriage return, line feed, or both |
| `CTL` | a control character |
| `DIGIT` | `0` to `9` |
| `DQUOTE` | a double quote |
| `HEXDIG` | a hexadecimal digit |
| `HTAB`, `SP` | tab, space |
| `WSP` | tab or space |
| `LWSP` | whitespace across lines, as used in e-mail headers |
| `OCTET` | any character up to code 255 |
| `VCHAR` | a visible ASCII character |

They add an element for each character. That gets out of hand quickly, so it can
be worthwhile to define them yourself with a hidden tag:

```rust
use instaparse::{InputFormat, Parser};

let abnf = Parser::builder().input_format(InputFormat::Abnf);

let parser = abnf.build("year = 4DIGIT").unwrap();
assert_eq!(
    parser.parse("2013").unwrap().to_string(),
    r#"[:year [:DIGIT "2"] [:DIGIT "0"] [:DIGIT "1"] [:DIGIT "3"]]"#,
);

let parser = abnf.build("year = 4DIGIT\n<DIGIT> = %x30-39").unwrap();
let tree = parser.parse("2013").unwrap();
assert_eq!(tree.to_string(), r#"[:year "2" "0" "1" "3"]"#);
assert_eq!(tree.text(), "2013");
```

As shown, `text` puts the characters back together.

## Names of rules

By the standard, the names of rules ignore case as well. Hardly any grammar
makes use of that, so here case matters by default. If a grammar isn't
consistent, use the option `abnf_case_insensitive`. It converts all names to
upper case, which then also shows in the tree:

```rust
use instaparse::{InputFormat, Parser};

let abnf = Parser::builder().input_format(InputFormat::Abnf);
let grammar = "Greeting = \"hi \" NAME\nname = 1*%x61-7A";
assert!(abnf.build(grammar).is_err());

let parser = abnf.abnf_case_insensitive(true).build(grammar).unwrap();
assert_eq!(
    parser.parse("hi bo").unwrap().to_string(),
    r#"[:GREETING "hi " [:NAME "b" "o"]]"#,
);
```

## Fragments of ABNF

The combinators `abnf` and `abnf_rules` bring ABNF into a grammar that is
otherwise written in EBNF or in code. It has a notation for limited repetition,
for instance, which EBNF lacks:

```rust
use instaparse::{Parser, combinators::{abnf, ebnf_rules}};

let mut grammar = ebnf_rules("version = number ('.' number)*").unwrap();
grammar.insert("number", abnf("1*3%x30-39").unwrap());
let parser = Parser::from_grammar(grammar, "version").unwrap();
assert!(parser.parse("1.22.333").is_ok());
assert!(parser.parse("4444").is_err());
```

`abnf_rules` includes the predefined rules that are used. `abnf` returns a
single right-hand side and can't do that, so if it refers to `DIGIT`, say, you
have to add the rule yourself.

The [`uri`](../../crates/instaparse/examples/uri.rs) example is based on the
grammar in RFC 3986.

Next: [Automatic whitespace](09-auto-whitespace.md)
