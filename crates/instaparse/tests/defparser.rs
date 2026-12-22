//! Instaparse's `defparser_test`, and all options of `defparser!`.

mod common;

use std::sync::LazyLock;

use common::{ebnf, enlive, parse};
use instaparse::combinators::{alt, regex, string};
use instaparse::{AutoWhitespace, Grammar, InputFormat, Parser, defparser};

static WHITESPACE: LazyLock<Parser> = LazyLock::new(|| ebnf(r"whitespace = #'\s+'"));

defparser! {
    static TEXT = "S = #'a' | 'b'";
    static FILE = file("tests/data/defparser_grammar.txt");

    static ABNF = "S = #'a' / 'b'", input_format = abnf;
    static EBNF_CI = "S = #'a' / 'b'", input_format = ebnf, string_ci = true;

    static WS_BY_HAND = r"S = (<whitespace?> 'a')+ <whitespace?>; <whitespace> = #'\s+'";
    static WS_STANDARD = "S = 'a'+", auto_whitespace = standard;
    static WS_COMMA = "S = 'a'+", auto_whitespace = comma;
    static WS_EXPRESSION = "S = 'a'+", auto_whitespace = ebnf(r"whitespace = #'\s+'");
    static WS_REFERENCE = "S = 'a'+", auto_whitespace = &*WHITESPACE;
    static WS_START = r"<whitespace> = #'\s+'; S = (<whitespace?> 'a')+ <whitespace?>", start = "S";

    static ENLIVE = "S = 'a'+", output_format = enlive;
    static HICCUP = "S = 'a'+", output_format = hiccup;

    static ALL = "First = 'x'; <s/t> = 'A'+ first; first = 'b'",
        input_format = ebnf,
        output_format = enlive,
        start = "s/t",
        string_ci = true,
        allow_namespaced_nts = true,
        abnf_case_insensitive = false,
        auto_whitespace = comma;

    static UPPER_CASE = "s = t\n T = DIGIT", input_format = abnf, abnf_case_insensitive = true;

    /// Documented.
    #[allow(dead_code)]
    pub(crate) static WITH_ATTRIBUTES = "S = 'a'";
}

#[track_caller]
fn similar(parsers: &[&Parser]) {
    for parser in &parsers[1..] {
        assert_eq!(parser.grammar(), parsers[0].grammar());
        assert_eq!(parser.start(), parsers[0].start());
        assert_eq!(parser.output_format(), parsers[0].output_format());
    }
}

#[test]
fn standard() {
    let grammar: Grammar = [("S", alt([regex("a"), string("b")]))].into_iter().collect();
    let combined = Parser::from_grammar(grammar, "S").unwrap();
    similar(&[&TEXT, &FILE, &combined, &ebnf("S = #'a' | 'b'")]);
}

#[test]
fn abnf_and_string_ci() {
    let abnf = Parser::builder().input_format(InputFormat::Abnf).build("S = #'a' / 'b'").unwrap();
    similar(&[&ABNF, &abnf]);
    assert_eq!(parse(&ABNF, "B"), r#"[:S "b"]"#);
    assert_eq!(parse(&EBNF_CI, "B"), r#"[:S "b"]"#);
    assert!(TEXT.parse("B").is_err());
    assert_eq!(parse(&UPPER_CASE, "1"), r#"[:S [:T [:DIGIT "1"]]]"#);
}

#[test]
fn auto_whitespace() {
    let standard =
        Parser::builder().auto_whitespace(AutoWhitespace::Standard).build("S = 'a'+").unwrap();
    similar(&[&WS_STANDARD, &standard]);
    similar(&[&WS_EXPRESSION, &WS_REFERENCE]);
    for parser in [&*WS_BY_HAND, &WS_STANDARD, &WS_COMMA, &WS_EXPRESSION, &WS_REFERENCE, &WS_START]
    {
        assert_eq!(parser.start(), "S");
        for text in ["aa", " a a ", "\ta\n\na "] {
            assert_eq!(parse(parser, text), r#"[:S "a" "a"]"#, "{parser}");
        }
        assert!(parser.parse(" ").is_err(), "{parser}");
    }
    assert_eq!(parse(&WS_COMMA, ",a, a"), r#"[:S "a" "a"]"#);
    assert!(WS_STANDARD.parse(",a, a").is_err());
}

#[test]
fn output_format() {
    similar(&[&ENLIVE, &enlive("S = 'a'+")]);
    assert_eq!(parse(&ENLIVE, "a"), r#"{:tag :S, :content ("a")}"#);
    assert_eq!(parse(&HICCUP, "a"), r#"[:S "a"]"#);
}

#[test]
fn all_options() {
    assert_eq!(parse(&ALL, "a,A B"), r#"("A" "A" {:tag :first, :content ("b")})"#);
}

#[test]
fn static_parsers_are_shared() {
    let trees: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..8).map(|_| scope.spawn(|| parse(&TEXT, "a"))).collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect()
    });
    assert!(trees.iter().all(|tree| tree == r#"[:S "a"]"#));
}
