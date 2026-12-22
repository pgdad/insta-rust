# 4. Regular expressions, lookahead and ordered choice

Previous: [Ambiguity](03-ambiguity.md) |
[Contents](../../README.md#learning-more) |
Next: [Errors, partial and total parsing](05-errors.md)

## Regular expressions

A regular expression matches in a single way: the one the regex engine prefers,
which usually means as much as possible. The parser doesn't try any others.
Compare this to the grammar at the beginning of the previous chapter, in which
the `*` was outside:

```rust
use instaparse::Parser;

let greedy = Parser::new("S = A A; A = #'a*'").unwrap();
let trees: Vec<_> = greedy.parses("aaa").unwrap().map(|t| t.to_string()).collect();
assert_eq!(trees, [r#"[:S [:A "aaa"] [:A ""]]"#]);

// The regular expression doesn't leave anything for the 'a' at the end.
assert!(Parser::new("S = #'a*' 'a'").unwrap().parse("aaa").is_err());
assert!(Parser::new("S = 'a'* 'a'").unwrap().parse("aaa").is_ok());
```

This makes regular expressions a good fit for the smallest units of a text,
such as names and numbers, and for whitespace. They are fast, and don't cause
ambiguity. Leave everything above that level to the grammar:

```rust
use instaparse::Parser;

let parser = Parser::new(r"
    sentence = token (<whitespace> token)*
    <token> = word | number
    whitespace = #'\s+'
    word = #'[a-zA-Z]+'
    number = #'[0-9]+'
").unwrap();
assert_eq!(
    parser.parse("abc 123 def").unwrap().to_string(),
    r#"[:sentence [:word "abc"] [:number "123"] [:word "def"]]"#,
);
```

The syntax is that of the [fancy-regex](https://docs.rs/fancy-regex) crate: that
of the [regex](https://docs.rs/regex/latest/regex/#syntax) crate, plus lookaround
and backreferences. Some details:

- `\d`, `\s` and `\w` match Unicode characters. Write `[0-9]` if you only want
  ASCII digits.
- `.` doesn't match a line break, unless you write `(?s)` first.
- A regular expression sees only the text from its position onwards. Lookahead
  works, but lookbehind can't see what came before, and `\b` at the beginning is
  no use, as it takes that for the start of the text.

```rust
use instaparse::Parser;

let matches = |grammar, text| Parser::new(grammar).unwrap().parse(text).is_ok();

assert!(matches(r"S = #'\d+'", "٣٤"));
assert!(!matches(r"S = #'[0-9]+'", "٣٤"));

// A here-document, which ends with the word that it starts with.
assert!(matches(r"S = #'(?s)<<(\w+)\n.*\n\1'", "<<END\nHello\nEND"));

// Lookahead, but not lookbehind.
assert!(matches(r"S = #'a(?=b)' 'b'", "ab"));
assert!(!matches(r"S = 'a' #'(?<=a)b'", "ab"));
```

## Lookahead

`&A` checks that `A` could match at this point, without consuming any text.
What comes after it starts from the same place:

```rust
use instaparse::Parser;

let parser = Parser::new("S = &'ab' ('a' | 'b')+").unwrap();
assert_eq!(parser.parse("abaa").unwrap().to_string(), r#"[:S "a" "b" "a" "a"]"#);
assert!(parser.parse("bbaa").is_err());
```

Lookahead can express things that no context-free grammar can. The classic
example is a number of a's, followed by the same number of b's, and again of
c's:

```rust
use instaparse::Parser;

let abc = Parser::new(
    "S = &(A 'c') 'a'+ B
     A = 'a' A? 'b'
     <B> = 'b' B? 'c'",
).unwrap();
assert!(abc.parse("aabbcc").is_ok());
assert!(abc.parse("aabbc").is_err());
assert!(abc.parse("aabcc").is_err());
```

`A` makes sure that there are as many b's as a's, and `B` that there are as many
c's as b's.

## Negative lookahead

`!A` is the opposite. It succeeds, without consuming text, if `A` does *not*
match here:

```rust
use instaparse::Parser;

let parser = Parser::new("S = !'ab' ('a' | 'b')+").unwrap();
assert!(parser.parse("bbaa").is_ok());
assert_eq!(parser.parse("abaa").unwrap_err().to_string(), r#"
Parse error at line 1, column 1:
abaa
^
Expected:
NOT "ab""#.trim_start());
```

Both operators apply to all of the factor behind them: `!'a'+` means `!('a'+)`.

It is the tool of choice for telling keywords from other names. In this grammar,
`if` is both, so there are several parses:

```rust
use instaparse::Parser;

let ambiguous = Parser::new(r"
    sentence = token (<' '> token)*
    <token> = keyword | name
    keyword = 'if' | 'else'
    name = #'[a-z]+'
").unwrap();
assert_eq!(ambiguous.parses("if x").unwrap().count(), 2);

let exact = Parser::new(r"
    sentence = token (<' '> token)*
    <token> = keyword | !keyword name
    keyword = #'(?:if|else)\b'
    name = #'[a-z]+'
").unwrap();
let trees: Vec<_> = exact.parses("if iffy").unwrap().map(|t| t.to_string()).collect();
assert_eq!(trees, [r#"[:sentence [:keyword "if"] [:name "iffy"]]"#]);
```

The `\b` in `keyword` matters. Without it, `!keyword name` would reject `iffy`
for beginning with a keyword.

Negative lookahead also allows for paradoxes, such as `S = !S 'a'`. Parsing will
come to an end, but don't expect a meaningful result.

## Ordered choice

`A / B` accepts the same texts as `A | B`, but prefers `A`:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "sentence = token (<' '> token)*
     <token> = keyword / name
     keyword = 'if' | 'else'
     name = #'[a-z]+'",
).unwrap();
let trees: Vec<_> = parser.parses("if x").unwrap().map(|t| t.to_string()).collect();
assert_eq!(trees, [
    r#"[:sentence [:keyword "if"] [:name "x"]]"#,
    r#"[:sentence [:name "if"] [:name "x"]]"#,
]);
```

If you know parsing expression grammars (PEGs), note that this is a preference
and not a commitment. The parser still turns to the other alternatives if the
first one leads nowhere, and `parses` includes them:

```rust
use instaparse::Parser;

// A PEG would settle for 'a', and then fail to find 'c'.
let parser = Parser::new("S = ('a' / 'ab') 'c'").unwrap();
assert!(parser.parse("abc").is_ok());
```

Once ordered choice gets mixed with recursion and repetition, it becomes hard to
predict which parse comes first. Where you can, remove the ambiguity instead.

Next: [Errors, partial and total parsing](05-errors.md)
