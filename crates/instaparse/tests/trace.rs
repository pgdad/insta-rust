//! Compares traces with those in instaparse's own documentation.

use std::sync::{Arc, Mutex};

use instaparse::{ParseOptions, Parser};

fn trace(grammar: &str, text: &str) -> String {
    let log = Arc::new(Mutex::new(String::new()));
    let sink = log.clone();
    let options = ParseOptions::new().trace(move |event| {
        *sink.lock().unwrap() += &format!("{event}\n");
    });
    Parser::new(grammar).unwrap().parse_with(text, &options).unwrap();
    let log = log.lock().unwrap();
    log.clone()
}

#[test]
fn as_and_bs() {
    let actual = trace("S = AB*; AB = A B; A = 'a'+; B = 'b'+", "aaabb");
    assert_eq!(actual, include_str!("data/trace_as_and_bs.txt"));
}

#[test]
fn negative_lookahead() {
    let actual = trace("S = !'ab' ('a' | 'b')+", "aabb");
    assert_eq!(actual, include_str!("data/trace_negative_lookahead.txt"));
}
