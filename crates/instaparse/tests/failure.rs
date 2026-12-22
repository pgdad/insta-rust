//! Failures: positions, reasons and messages. Partly from instaparse's `failure_test`.

mod common;

use common::{abnf, ebnf};
use instaparse::{Expected, Failure, Parser};

fn fail(parser: &Parser, text: &str) -> Failure {
    parser.parse(text).unwrap_err()
}

fn reasons(failure: &Failure) -> Vec<String> {
    let mut reasons: Vec<_> = failure.reasons().iter().map(ToString::to_string).collect();
    reasons.sort();
    reasons
}

#[test]
fn marker_lines_up_with_tabs() {
    let failure = fail(&ebnf("S = #'[^X]+' 'A'"), "a\nb\n\t\ti'm a sample eXror line with tabs.");
    assert_eq!(
        failure.to_string(),
        "Parse error at line 3, column 17:\n\
         \t\ti'm a sample eXror line with tabs.\n\
         \t\t              ^\n\
         Expected:\n\
         \"A\" (followed by end-of-string)"
    );
}

#[test]
fn newlines() {
    let p = ebnf("Start = (#'[^x]+' | <'xx'>)+");
    let eof = ebnf("Start = #'[^x]+' 'x'");
    for (parser, text, index, line, column, line_text, marker) in [
        (&p, "\rxa", 1, 2, 1, "xa", "^"),
        (&p, "\nxa", 1, 2, 1, "xa", "^"),
        (&p, "\r\nxa", 2, 2, 1, "xa", "^"),
        (&p, "a\r\nbxa", 4, 2, 2, "bxa", " ^"),
        (&p, "\r\n\r\nxa", 4, 3, 1, "xa", "^"),
        (&p, "a\rb\nc\r\nxa", 7, 4, 1, "xa", "^"),
        (&eof, "a\r\n", 3, 2, 1, "", "^"),
        (&eof, "a\r\nb", 4, 2, 2, "b", " ^"),
    ] {
        let failure = fail(parser, text);
        assert_eq!(
            (failure.index(), failure.line(), failure.column(), failure.text()),
            (index, line, column, line_text),
            "{text:?}"
        );
        let message = failure.to_string();
        let lines: Vec<_> = message.lines().skip(1).take(2).collect();
        assert_eq!(lines, [line_text, marker], "{text:?}");
    }
}

#[test]
fn columns_count_characters() {
    let failure = fail(&ebnf("S = #'[äöü💩]+' 'x'"), "ä💩öy");
    assert_eq!((failure.index(), failure.line(), failure.column()), (8, 1, 4));
    assert_eq!(failure.to_string().lines().nth(2), Some("   ^"));

    let failure = fail(&ebnf("S = #'[^x]+' 'x'"), "äö\nüß");
    assert_eq!((failure.index(), failure.line(), failure.column()), (9, 2, 3));
    assert_eq!(failure.text(), "üß");
}

#[test]
fn kinds_of_reasons() {
    let failure = fail(&ebnf("S = 'a' | #'\\d' 'x' | !'' | 'b' 'c'?"), "?");
    assert_eq!(
        reasons(&failure),
        [r##""a" (followed by end-of-string)"##, r#""b""#, r##"#"\d""##, "NOT ε"]
    );
    let failure = fail(&ebnf("S = 'a' 'b'?"), "ac");
    assert_eq!(reasons(&failure), [r#""b" (followed by end-of-string)"#, "end-of-string"]);
    assert!(failure.reasons().iter().any(|r| r.expected == Expected::EndOfString && !r.full));

    let failure = fail(&ebnf("S = !('a' | 'b' 'c') #'.'"), "a");
    assert_eq!(reasons(&failure), [r#""b""#, r#"NOT "a" | "b" "c""#]);

    let failure = fail(&abnf("S = %x41-5A %x31 / %x1F4A9"), "a");
    assert_eq!(reasons(&failure), ["%x0041-005a", "%x1f4a9 (followed by end-of-string)"]);
}

#[test]
fn full_reasons_come_first() {
    let failure = fail(&ebnf("S = 'a'+ 'b'"), "aac");
    assert_eq!(
        failure.to_string(),
        "Parse error at line 1, column 3:\naac\n  ^\nExpected one of:\n\
         \"b\" (followed by end-of-string)\n\"a\""
    );
}

/// The two regular expressions must not be mistaken for one that matched.
#[test]
fn repeated_regexes() {
    for grammar in ["S = 'c' #'b*' #'b*'", "S = 'c' #'b*' (#'b*')?", "S = 'c' <#'b*'> <#'b*'>"] {
        let failure = fail(&ebnf(grammar), "ca");
        assert_eq!(failure.index(), 1, "{grammar}");
        assert!(reasons(&failure).contains(&r##"#"b*" (followed by end-of-string)"##.to_owned()));
    }
}

#[test]
fn failures_are_errors() {
    let failure: Box<dyn std::error::Error + Send + Sync> = fail(&ebnf("S = 'a'"), "").into();
    assert!(failure.to_string().starts_with("Parse error at line 1, column 1:\n\n^\nExpected:"));
}
