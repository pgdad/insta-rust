//! What if context-free grammars were as easy to use as regular expressions?
//!
//! This crate turns grammars written in standard notation (EBNF or ABNF) into
//! parsers that produce trees. It is a Rust port of the Clojure library
//! [instaparse](https://github.com/Engelberg/instaparse).
//!
//! ```
//! use instaparse::Parser;
//!
//! let arithmetic = Parser::new(
//!     "expr = add-sub
//!      <add-sub> = mul-div | add | sub
//!      add = add-sub <'+'> mul-div
//!      sub = add-sub <'-'> mul-div
//!      <mul-div> = term | mul | div
//!      mul = mul-div <'*'> term
//!      div = mul-div <'/'> term
//!      <term> = number | <'('> add-sub <')'>
//!      number = #'[0-9]+'",
//! )?;
//! let tree = arithmetic.parse("1-2/(3-4)").unwrap();
//! assert_eq!(
//!     tree.to_string(),
//!     r#"[:expr [:sub [:number "1"] [:div [:number "2"] [:sub [:number "3"] [:number "4"]]]]]"#,
//! );
//! # Ok::<(), instaparse::GrammarError>(())
//! ```
//!
//! * Any context-free grammar works: left-recursive, right-recursive, ambiguous.
//! * Regular expressions, lookahead, negative lookahead and ordered choice
//!   extend the power of grammars beyond context-free languages.
//! * [`Parser::parses`] enumerates all parses of an ambiguous text.
//! * [`Failure`] tells precisely where and why parsing failed, and
//!   [`Parser::parse_total`] parses as much as possible anyway.
//! * [`Transform`] turns trees into your own data types.
//! * [`combinators`] build grammars in code.
#![cfg_attr(feature = "macros", doc = "* [`defparser!`] checks grammars at compile time.")]
//!
//! # Grammar notation
//!
//! | Category | Notation | Example |
//! |---|---|---|
//! | Rule | `:` `:=` `::=` `=` | `S = A` |
//! | End of rule (optional) | `;` `.` | `S = A;` |
//! | Alternation | `\|` | `A \| B` |
//! | Concatenation | whitespace or `,` | `A B` |
//! | Grouping | `()` | `(A \| B) C` |
//! | Optional | `?` `[]` | `A?` `[A]` |
//! | One or more | `+` | `A+` |
//! | Zero or more | `*` `{}` | `A*` `{A}` |
//! | String | `""` `''` | `'a'` `"a"` |
//! | Regular expression | `#""` `#''` | `#'[a-z]+'` |
//! | Epsilon | `Epsilon` `epsilon` `EPSILON` `eps` `ε` `""` `''` | `S = 'a' S \| ε` |
//! | Comment | `(* *)` | `(* like this *)` |
//! | Hide content | `<>` | `S = <A> B` |
//! | Hide tag | `<>` on the left | `<S> = A B` |
//! | Lookahead | `&` | `&A` |
//! | Negative lookahead | `!` | `!A` |
//! | Ordered choice | `/` | `A / B` |

#[cfg(doctest)]
mod doctests;

#[doc(inline)]
pub use instaparse_core::*;

/// Defines a static [`Parser`], checking its grammar at compile time.
///
/// Mistakes in the grammar become compiler errors, and the program doesn't
/// have to parse the grammar when it runs. The parser is built when first used.
///
/// ```
/// use instaparse::defparser;
///
/// defparser! {
///     /// Matches some a's followed by as many b's.
///     pub static BALANCED = "S = 'a' S 'b' | ε", output_format = enlive;
/// }
///
/// assert!(BALANCED.parse("aabb").is_ok());
/// assert!(BALANCED.parse("aab").is_err());
/// ```
///
/// To read the grammar from a file, write `file("path")` instead of the string.
/// The path is relative to the directory of the crate's `Cargo.toml`.
///
/// Any number of parsers can be defined at once. Each accepts these options,
/// which work like the methods of [`ParserBuilder`]:
///
/// | Option | Value |
/// |---|---|
/// | `input_format` | `ebnf` or `abnf` |
/// | `output_format` | `hiccup` or `enlive` |
/// | `start` | name of a rule, as a string |
/// | `string_ci` | `true` or `false` |
/// | `allow_namespaced_nts` | `true` or `false` |
/// | `abnf_case_insensitive` | `true` or `false` |
/// | `auto_whitespace` | `standard`, `comma`, or an expression of type `Parser` or `&Parser` |
///
/// This doesn't compile, because `B` is not defined:
///
/// ```compile_fail
/// instaparse::defparser! { static BROKEN = "S = 'a' B"; }
/// ```
#[cfg(feature = "macros")]
pub use instaparse_macros::defparser;
