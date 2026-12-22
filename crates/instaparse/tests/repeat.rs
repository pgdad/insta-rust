//! The memory-saving parsing strategy. The table comes from instaparse's `repeat_test`.

mod common;

use common::{ebnf, enlive};
use instaparse::ParseOptions;

/// Grammar, text, and whether the strategy applies.
const CASES: &[(&str, &str, bool)] = &[
    ("S = 'ab'*", "ababab", true),
    ("S = 'ab'*", "abababd", false),
    ("S = 'ab'*", "", false),
    ("<S> = 'ab'*", "ababab", true),
    ("<S> = 'ab'*", "abababd", false),
    ("<S> = 'ab'*", "", false),
    ("S = <'ab'>*", "ababab", false),
    ("S = <'ab'*>", "ababab", false),
    ("S = A*; A = 'a'", "aaaa", true),
    ("S = A*; A = 'a'", "aaaad", false),
    ("S = A*; A = 'a'", "", false),
    ("<S> = A*; A = 'a'", "aaaa", true),
    ("<S> = A*; A = 'a'", "aaaad", false),
    ("<S> = A*; A = 'a'", "", false),
    ("S = <A>*; A = 'a'", "aaaa", false),
    ("S = <A*>; A = 'a'", "aaaa", false),
    ("S = 'ab'+", "ababab", true),
    ("S = 'ab'+", "abababd", false),
    ("S = 'ab'+", "", false),
    ("<S> = 'ab'+", "ababab", true),
    ("<S> = 'ab'+", "abababd", false),
    ("<S> = 'ab'+", "", false),
    ("S = <'ab'>+", "ababab", false),
    ("S = <'ab'+>", "ababab", false),
    ("S = A+; A = 'a'", "aaaa", true),
    ("S = A+; A = 'a'", "aaaad", false),
    ("S = A+; A = 'a'", "", false),
    ("<S> = A+; A = 'a'", "aaaa", true),
    ("<S> = A+; A = 'a'", "aaaad", false),
    ("<S> = A+; A = 'a'", "", false),
    ("S = <A>+; A = 'a'", "aaaa", false),
    ("S = <A+>; A = 'a'", "aaaa", false),
    ("S = 'c' 'ab'*", "cababab", true),
    ("S = 'c' 'ab'*", "cabababd", false),
    ("S = 'c' 'ab'*", "dababab", false),
    ("S = 'c' 'ab'*", "c", false),
    ("S = 'c' 'ab'*", "", false),
    ("<S> = 'c' 'ab'*", "cababab", true),
    ("<S> = 'c' 'ab'*", "cabababd", false),
    ("<S> = 'c' 'ab'*", "dcababab", false),
    ("<S> = 'c' 'ab'*", "c", false),
    ("<S> = 'c' 'ab'*", "", false),
    ("S = 'c' <'ab'>*", "cababab", false),
    ("S = 'c' <'ab'*>", "cababab", false),
    ("S = <'c'> <'ab'>*", "cababab", false),
    ("S = <'c'> 'ab'*", "cababab", false),
    ("S = 'c' A*; A = 'a'", "caaaa", true),
    ("S = 'c' A*; A = 'a'", "caaaad", false),
    ("S = 'c' A*; A = 'a'", "dcaaaad", false),
    ("S = 'c' A*; A = 'a'", "c", false),
    ("<S> = 'c' A*; A = 'a'", "caaaa", true),
    ("<S> = 'c' A*; A = 'a'", "caaaad", false),
    ("<S> = 'c' A*; A = 'a'", "daaaad", false),
    ("<S> = 'c' A*; A = 'a'", "c", false),
    ("S = 'c' <A>*; A = 'a'", "caaaa", false),
    ("S = 'c' <A*>; A = 'a'", "caaaa", false),
    ("S = 'c' 'ab'+", "cababab", true),
    ("S = 'c' 'ab'+", "dababab", false),
    ("S = 'c' 'ab'+", "abababd", false),
    ("S = 'c' 'ab'+", "c", false),
    ("S = 'c' 'ab'+", "", false),
    ("<S> = 'c' 'ab'+", "cababab", true),
    ("<S> = 'c' 'ab'+", "cabababd", false),
    ("<S> = 'c' 'ab'+", "dcababab", false),
    ("<S> = 'c' 'ab'+", "c", false),
    ("<S> = 'c' 'ab'+", "", false),
    ("S = 'c' <'ab'>+", "cababab", false),
    ("S = 'c' <'ab'+>", "cababab", false),
    ("S = <'c'> <'ab'>+", "cababab", false),
    ("S = <'c'> 'ab'+", "cababab", false),
    ("S = 'c' A+; A = 'a'", "caaaa", true),
    ("S = 'c' A+; A = 'a'", "caaaad", false),
    ("S = 'c' A+; A = 'a'", "dcaaaa", false),
    ("S = 'c' A+; A = 'a'", "c", false),
    ("<S> = 'c' A+; A = 'a'", "caaaa", true),
    ("<S> = 'c' A+; A = 'a'", "caaaad", false),
    ("<S> = 'c' A+; A = 'a'", "dcaaaa", false),
    ("<S> = 'c' A+; A = 'a'", "c", false),
    ("S = 'c' <A>+; A = 'a'", "caaaa", false),
    ("S = 'c' <A+>; A = 'a'", "caaaa", false),
    ("S = C A+; C = 'c'; A = 'a'", "caaaa", true),
    ("S = C A+; C = 'c'; <A> = 'a'", "caaaa", true),
    ("S = C A+; <C> = 'c'; A = 'a'", "caaaa", true),
    ("S = C A+; <C> = 'c'; <A> = 'a'", "caaaa", true),
    ("S = <C> A+; C = 'c'; A = 'a'", "caaaa", false),
    ("S = C A+; C = 'c'; A = 'a'", "caaaad", false),
    ("S = C A+; C = 'c'; A = 'a'", "dcaaaa", false),
    ("S = C A+; C = 'c'; A = 'a'", "c", false),
    ("<S> = C A+; C = 'c'; A = 'a'", "caaaa", true),
    ("<S> = <C> A+; C = 'c'; A = 'a'", "caaaa", false),
    ("<S> = C A+; C = 'c'; A = 'a'", "caaaad", false),
    ("<S> = C A+; C = 'c'; A = 'a'", "dcaaaa", false),
    ("<S> = C A+; C = 'c'; A = 'a'", "c", false),
    ("S = C <A>+; C = 'c'; A = 'a'", "caaaa", false),
    ("S = C <A+>; C = 'c'; A = 'a'", "caaaa", false),
];

#[test]
fn memory_optimize() {
    let optimize = ParseOptions::new().optimize_memory(true);
    for &(grammar, text, optimized) in CASES {
        for parser in [ebnf(grammar), enlive(grammar)] {
            let normal = parser.parse(text);
            let saving = parser.parse_with(text, &optimize);
            assert_eq!(normal, saving, "{grammar} {text:?}");
            assert_eq!(
                normal.map(|t| (t.to_string(), t.span())),
                saving.as_ref().map(|t| (t.to_string(), t.span())).map_err(Clone::clone),
            );
            let used = saving.is_ok_and(|tree| tree.used_memory_optimization());
            assert_eq!(used, optimized, "{grammar} {text:?}");
        }
    }
}

/// Instaparse gets these wrong: it falls back to the normal strategy, or
/// returns garbage, because it doesn't know where compound chunks end.
#[test]
fn compound_and_hidden_chunks() {
    for (grammar, text) in [
        ("S = ('a' 'b' | <'c'>)+", "abcab"),
        ("S = 'x' 'y' ('a' <'bb'>)*", "xyabbabb"),
        ("S = 'b' C*; <C> = <'c'>", "bcc"),
        ("S = W (NL W)*; W = #'[a-z]+'; NL = #'\\n'", "ab\nc\nde"),
    ] {
        let parser = ebnf(grammar);
        let tree = parser.parse_with(text, &ParseOptions::new().optimize_memory(true)).unwrap();
        assert!(tree.used_memory_optimization(), "{grammar}");
        assert_eq!(tree, parser.parse(text).unwrap());
    }
}

#[test]
fn long_header_wins() {
    let parser = ebnf("S = H A*; H = 'a'+; A = 'a' | 'b'");
    let tree = parser.parse_with("aab", &ParseOptions::new().optimize_memory(true)).unwrap();
    assert_eq!(tree.to_string(), r#"[:S [:H "a" "a"] [:A "b"]]"#);
}

/// A dead end must not make the parser go through all parses of what came before.
#[test]
fn infinitely_ambiguous_chunks() {
    let optimize = ParseOptions::new().optimize_memory(true);
    for grammar in ["S = (S | 'ab')+", "S = C 'x'+; C = C | 'ab'", "S = C 'x'+; <C> = 'ab' | S"] {
        assert!(ebnf(grammar).parse_with("aba", &optimize).is_err(), "{grammar}");
    }
    let tree = ebnf("S = C 'x'+; C = C | 'ab'").parse_with("abxx", &optimize).unwrap();
    assert_eq!(tree.to_string(), r#"[:S [:C "ab"] "x" "x"]"#);
    assert!(tree.used_memory_optimization());
}
