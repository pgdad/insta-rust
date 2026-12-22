# 9. Automatic whitespace

Previous: [ABNF](08-abnf.md) |
[Contents](../../README.md#learning-more) |
Next: [Debugging and performance](10-debugging-and-performance.md)

Most languages allow whitespace between tokens. Unlike tools with a separate
tokenizer, a grammar has to say so, and mentioning whitespace everywhere makes
it hard to read:

```rust
use instaparse::Parser;

let parser = Parser::new(r"
    list = <ws> <'('> <ws> (word <ws>)* <')'> <ws>
    word = #'[a-z]+'
    ws = #'\s*'
").unwrap();
assert_eq!(parser.parse(" ( a b )").unwrap().to_string(), r#"[:list [:word "a"] [:word "b"]]"#);
```

The option `auto_whitespace` does it for you:

```rust
use instaparse::{AutoWhitespace, Parser};

let parser = Parser::builder()
    .auto_whitespace(AutoWhitespace::Standard)
    .build("list = <'('> word* <')'>; word = #'[a-z]+'")
    .unwrap();
assert_eq!(parser.parse(" ( a b )").unwrap().to_string(), r#"[:list [:word "a"] [:word "b"]]"#);
```

It is nothing more than a change to the grammar. Hidden, optional whitespace is
inserted before every string and regular expression, and at the end of the start
rule:

```rust
use instaparse::{AutoWhitespace, Parser};

let parser = Parser::builder()
    .auto_whitespace(AutoWhitespace::Standard)
    .build("list = <'('> word* <')'>; word = #'[a-z]+'")
    .unwrap();
assert_eq!(parser.to_string(), r##"
list = <whitespace?> <"("> word* <whitespace?> <")"> <whitespace?>
word = <whitespace?> #"[a-z]+"
<whitespace> = #"\s+""##.trim_start());
```

This explains two effects that may surprise you:

- Whitespace becomes possible everywhere, but *mandatory* nowhere. In the
  grammar above, `ab` is one word because the regular expression takes as much
  as it can. But strings such as `'let'` match regardless of what follows, so
  `letx` would be read as `let x`. See below for a remedy.
- An element's span includes the whitespace in front of its first token. Trim
  the text if you use a span to quote it.

```rust
use instaparse::{AutoWhitespace, Parser};

let text = "a   b";
let parser = Parser::builder()
    .auto_whitespace(AutoWhitespace::Standard)
    .build("S = A B; A = 'a'; B = 'b'")
    .unwrap();
let tree = parser.parse(text).unwrap();
let b = tree.descendants().last().unwrap();
assert_eq!(b.text(), "b");
assert_eq!(&text[b.span().unwrap().range()], "   b");
```

## Keywords

To make sure that a keyword isn't directly followed by more letters, match it by
a regular expression that ends in `\b`. Conversely, use negative lookahead to
keep names from being keywords:

```rust
use instaparse::{AutoWhitespace, Parser};

let builder = Parser::builder().auto_whitespace(AutoWhitespace::Standard);

let sloppy = builder.build("S = 'let' name; name = #'[a-z]+'").unwrap();
assert_eq!(sloppy.parse("letter").unwrap().to_string(), r#"[:S "let" [:name "ter"]]"#);

let strict = builder.build(r"
    S = <LET> name
    name = !LET #'[a-z]+'
    LET = #'let\b'
").unwrap();
assert!(strict.parse("letter").is_err());
assert!(strict.parse("let let").is_err());
assert_eq!(strict.parse("let letter").unwrap().to_string(), r#"[:S [:name "letter"]]"#);
```

## Tokens made of parts

Whitespace also gets inserted inside of what you may think of as a single token,
if the grammar assembles it from parts. Use a regular expression for the token as
a whole:

```rust
use instaparse::{AutoWhitespace, Parser};

let builder = Parser::builder().auto_whitespace(AutoWhitespace::Standard);
let parts = builder.build("decimal = #'[0-9]+' '.' #'[0-9]+'").unwrap();
assert!(parts.parse("1 . 5").is_ok());

let whole = builder.build("decimal = #'[0-9]+[.][0-9]+'").unwrap();
assert!(whole.parse("1 . 5").is_err());
```

The same goes for quoted strings. With separate parts, as in
`<'"'> #'[^"]*' <'"'>`, spaces right after the opening quote would be lost.

## Commas and comments

`AutoWhitespace::Comma` treats commas like whitespace, as Clojure does.

For anything else, supply a parser. This one skips comments:

```rust
use instaparse::Parser;

let whitespace = Parser::new(r"ws = #'(?:\s|//.*)+'").unwrap();
let parser = Parser::builder()
    .auto_whitespace(&whitespace)
    .build("S = 'a'+")
    .unwrap();
let text = "a // the first
            a // the second";
assert_eq!(parser.parse(text).unwrap().to_string(), r#"[:S "a" "a"]"#);
```

And this one allows for nested comments, which a regular expression can't
describe:

```rust
use instaparse::Parser;

let whitespace = Parser::new(r"
    ws = (#'\s+' | comment)+
    comment = '(*' (comment | !('(*' | '*)') #'(?s).')* '*)'
").unwrap();
let parser = Parser::builder()
    .auto_whitespace(&whitespace)
    .build("S = 'a'+")
    .unwrap();
assert!(parser.parse("a (* one (* two *) *) a").is_ok());
assert!(parser.parse("a (* one (* two *) a").is_err());
```

A whitespace parser should follow two rules:

- It must not match the empty string, as the whitespace is optional already.
- It should match all adjacent whitespace at once, including comments. Only one
  match is allowed between two tokens.

Its rules become part of the grammar. If both define a rule of the same name,
that is reported as an error:

```rust
use instaparse::{AutoWhitespace, GrammarError, Parser};

let error = Parser::builder()
    .auto_whitespace(AutoWhitespace::Standard)
    .build("S = whitespace; whitespace = '_'")
    .unwrap_err();
assert!(matches!(error, GrammarError::WhitespaceConflict(name) if name == "whitespace"));
```

In `defparser!`, the option takes `standard`, `comma`, or a parser, which can be
another one that is defined the same way:

```rust
use instaparse::defparser;

defparser! {
    static WHITESPACE = r"ws = #'(?:\s|#.*)+'";
    static LIST = "list = item+; item = #'[a-z]+'", auto_whitespace = &*WHITESPACE;
}
assert_eq!(
    LIST.parse("a b # c\n d").unwrap().to_string(),
    r#"[:list [:item "a"] [:item "b"] [:item "d"]]"#,
);
```

Next: [Debugging and performance](10-debugging-and-performance.md)
