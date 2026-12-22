//! Instaparse's `namespaced_nts_test`.

mod common;

use common::parse;
use instaparse::{GrammarError, Parser, defparser};

const GRAMMAR: &str = r"S = token (<ws> token)*
    ws = #'\s+'
    keyword/hello = 'hello'
    keyword.namespaced/bye = 'bye'
    <keyword> = keyword/hello | keyword.namespaced/bye
    identifier = #'\S+'
    token = keyword / identifier";

defparser! {
    static NAMESPACED = "S = a.b/c | <a/b>; a.b/c = 'c'; a/b = 'b'", allow_namespaced_nts = true;
}

fn namespaced(grammar: &str) -> Result<Parser, GrammarError> {
    Parser::builder().allow_namespaced_nts(true).build(grammar)
}

#[test]
fn namespaced_rules() {
    let parser = namespaced(GRAMMAR).unwrap();
    assert_eq!(parse(&parser, "bye"), r#"[:S [:token [:keyword.namespaced/bye "bye"]]]"#);
    assert_eq!(parse(&NAMESPACED, "c"), r#"[:S [:a.b/c "c"]]"#);
    assert_eq!(parse(&NAMESPACED, "b"), "[:S]");
}

#[test]
fn round_trip() {
    let parser = namespaced(GRAMMAR).unwrap();
    let again = namespaced(&parser.to_string()).unwrap();
    assert_eq!(again.to_string(), parser.to_string());
    assert_eq!(again.grammar(), parser.grammar());
}

#[test]
fn not_allowed_by_default() {
    let error = Parser::new("S = a.b/c\n a.b/c = 'c'").unwrap_err();
    assert!(matches!(error, GrammarError::Syntax(_)), "{error}");
}
