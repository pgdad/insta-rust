//! Instaparse's `abnf_test`.

mod common;

use common::{abnf, check_parses, ebnf, parse, squish};
use instaparse::combinators::{abnf as abnf_rule, abnf_rules, ebnf as ebnf_rule};
use instaparse::{Combinator, Grammar, InputFormat, Parser, ParserBuilder, defparser};

defparser! {
    static URI = file("tests/data/abnf_uri.txt"), input_format = abnf, abnf_case_insensitive = true;
    static PHONE_URI = file("tests/data/phone_uri.txt"), input_format = abnf, abnf_case_insensitive = true;
}

const URIS: &[(&str, &str)] = &[
    (
        "http://www.google.com",
        r#"[:URI [:SCHEME [:ALPHA "h"] [:ALPHA "t"] [:ALPHA "t"] [:ALPHA "p"]] ":" [:HIER-PART "//" [:AUTHORITY [:HOST [:REG-NAME [:UNRESERVED [:ALPHA "w"]] [:UNRESERVED [:ALPHA "w"]] [:UNRESERVED [:ALPHA "w"]] [:UNRESERVED "."] [:UNRESERVED [:ALPHA "g"]] [:UNRESERVED [:ALPHA "o"]] [:UNRESERVED [:ALPHA "o"]] [:UNRESERVED [:ALPHA "g"]] [:UNRESERVED [:ALPHA "l"]] [:UNRESERVED [:ALPHA "e"]] [:UNRESERVED "."] [:UNRESERVED [:ALPHA "c"]] [:UNRESERVED [:ALPHA "o"]] [:UNRESERVED [:ALPHA "m"]]]]] [:PATH-ABEMPTY]]]"#,
    ),
    (
        "ftp://ftp.is.co.za/rfc/rfc1808.txt",
        r#"[:URI [:SCHEME [:ALPHA "f"] [:ALPHA "t"] [:ALPHA "p"]] ":" [:HIER-PART "//" [:AUTHORITY [:HOST [:REG-NAME [:UNRESERVED [:ALPHA "f"]] [:UNRESERVED [:ALPHA "t"]] [:UNRESERVED [:ALPHA "p"]] [:UNRESERVED "."] [:UNRESERVED [:ALPHA "i"]] [:UNRESERVED [:ALPHA "s"]] [:UNRESERVED "."] [:UNRESERVED [:ALPHA "c"]] [:UNRESERVED [:ALPHA "o"]] [:UNRESERVED "."] [:UNRESERVED [:ALPHA "z"]] [:UNRESERVED [:ALPHA "a"]]]]] [:PATH-ABEMPTY "/" [:SEGMENT [:PCHAR [:UNRESERVED [:ALPHA "r"]]] [:PCHAR [:UNRESERVED [:ALPHA "f"]]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]]] "/" [:SEGMENT [:PCHAR [:UNRESERVED [:ALPHA "r"]]] [:PCHAR [:UNRESERVED [:ALPHA "f"]]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:UNRESERVED [:DIGIT "1"]]] [:PCHAR [:UNRESERVED [:DIGIT "8"]]] [:PCHAR [:UNRESERVED [:DIGIT "0"]]] [:PCHAR [:UNRESERVED [:DIGIT "8"]]] [:PCHAR [:UNRESERVED "."]] [:PCHAR [:UNRESERVED [:ALPHA "t"]]] [:PCHAR [:UNRESERVED [:ALPHA "x"]]] [:PCHAR [:UNRESERVED [:ALPHA "t"]]]]]]]"#,
    ),
    (
        "mailto:John.Doe@example.com",
        r#"[:URI [:SCHEME [:ALPHA "m"] [:ALPHA "a"] [:ALPHA "i"] [:ALPHA "l"] [:ALPHA "t"] [:ALPHA "o"]] ":" [:HIER-PART [:PATH-ROOTLESS [:SEGMENT-NZ [:PCHAR [:UNRESERVED [:ALPHA "J"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "h"]]] [:PCHAR [:UNRESERVED [:ALPHA "n"]]] [:PCHAR [:UNRESERVED "."]] [:PCHAR [:UNRESERVED [:ALPHA "D"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "e"]]] [:PCHAR "@"] [:PCHAR [:UNRESERVED [:ALPHA "e"]]] [:PCHAR [:UNRESERVED [:ALPHA "x"]]] [:PCHAR [:UNRESERVED [:ALPHA "a"]]] [:PCHAR [:UNRESERVED [:ALPHA "m"]]] [:PCHAR [:UNRESERVED [:ALPHA "p"]]] [:PCHAR [:UNRESERVED [:ALPHA "l"]]] [:PCHAR [:UNRESERVED [:ALPHA "e"]]] [:PCHAR [:UNRESERVED "."]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "m"]]]]]]]"#,
    ),
    (
        "tel:+1-816-555-1212",
        r#"[:URI [:SCHEME [:ALPHA "t"] [:ALPHA "e"] [:ALPHA "l"]] ":" [:HIER-PART [:PATH-ROOTLESS [:SEGMENT-NZ [:PCHAR [:SUB-DELIMS "+"]] [:PCHAR [:UNRESERVED [:DIGIT "1"]]] [:PCHAR [:UNRESERVED "-"]] [:PCHAR [:UNRESERVED [:DIGIT "8"]]] [:PCHAR [:UNRESERVED [:DIGIT "1"]]] [:PCHAR [:UNRESERVED [:DIGIT "6"]]] [:PCHAR [:UNRESERVED "-"]] [:PCHAR [:UNRESERVED [:DIGIT "5"]]] [:PCHAR [:UNRESERVED [:DIGIT "5"]]] [:PCHAR [:UNRESERVED [:DIGIT "5"]]] [:PCHAR [:UNRESERVED "-"]] [:PCHAR [:UNRESERVED [:DIGIT "1"]]] [:PCHAR [:UNRESERVED [:DIGIT "2"]]] [:PCHAR [:UNRESERVED [:DIGIT "1"]]] [:PCHAR [:UNRESERVED [:DIGIT "2"]]]]]]]"#,
    ),
    (
        "telnet://192.0.2.16:80/",
        r#"[:URI [:SCHEME [:ALPHA "t"] [:ALPHA "e"] [:ALPHA "l"] [:ALPHA "n"] [:ALPHA "e"] [:ALPHA "t"]] ":" [:HIER-PART "//" [:AUTHORITY [:HOST [:REG-NAME [:UNRESERVED [:DIGIT "1"]] [:UNRESERVED [:DIGIT "9"]] [:UNRESERVED [:DIGIT "2"]] [:UNRESERVED "."] [:UNRESERVED [:DIGIT "0"]] [:UNRESERVED "."] [:UNRESERVED [:DIGIT "2"]] [:UNRESERVED "."] [:UNRESERVED [:DIGIT "1"]] [:UNRESERVED [:DIGIT "6"]]]] ":" [:PORT [:DIGIT "8"] [:DIGIT "0"]]] [:PATH-ABEMPTY "/" [:SEGMENT]]]]"#,
    ),
    (
        "urn:oasis:names:specification:docbook:dtd:xml:4.1.2",
        r#"[:URI [:SCHEME [:ALPHA "u"] [:ALPHA "r"] [:ALPHA "n"]] ":" [:HIER-PART [:PATH-ROOTLESS [:SEGMENT-NZ [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "a"]]] [:PCHAR [:UNRESERVED [:ALPHA "s"]]] [:PCHAR [:UNRESERVED [:ALPHA "i"]]] [:PCHAR [:UNRESERVED [:ALPHA "s"]]] [:PCHAR ":"] [:PCHAR [:UNRESERVED [:ALPHA "n"]]] [:PCHAR [:UNRESERVED [:ALPHA "a"]]] [:PCHAR [:UNRESERVED [:ALPHA "m"]]] [:PCHAR [:UNRESERVED [:ALPHA "e"]]] [:PCHAR [:UNRESERVED [:ALPHA "s"]]] [:PCHAR ":"] [:PCHAR [:UNRESERVED [:ALPHA "s"]]] [:PCHAR [:UNRESERVED [:ALPHA "p"]]] [:PCHAR [:UNRESERVED [:ALPHA "e"]]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:UNRESERVED [:ALPHA "i"]]] [:PCHAR [:UNRESERVED [:ALPHA "f"]]] [:PCHAR [:UNRESERVED [:ALPHA "i"]]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:UNRESERVED [:ALPHA "a"]]] [:PCHAR [:UNRESERVED [:ALPHA "t"]]] [:PCHAR [:UNRESERVED [:ALPHA "i"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "n"]]] [:PCHAR ":"] [:PCHAR [:UNRESERVED [:ALPHA "d"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:UNRESERVED [:ALPHA "b"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "k"]]] [:PCHAR ":"] [:PCHAR [:UNRESERVED [:ALPHA "d"]]] [:PCHAR [:UNRESERVED [:ALPHA "t"]]] [:PCHAR [:UNRESERVED [:ALPHA "d"]]] [:PCHAR ":"] [:PCHAR [:UNRESERVED [:ALPHA "x"]]] [:PCHAR [:UNRESERVED [:ALPHA "m"]]] [:PCHAR [:UNRESERVED [:ALPHA "l"]]] [:PCHAR ":"] [:PCHAR [:UNRESERVED [:DIGIT "4"]]] [:PCHAR [:UNRESERVED "."]] [:PCHAR [:UNRESERVED [:DIGIT "1"]]] [:PCHAR [:UNRESERVED "."]] [:PCHAR [:UNRESERVED [:DIGIT "2"]]]]]]]"#,
    ),
    (
        "ldap://[2001:db8::7]/c=GB?objectClass?one",
        r#"[:URI [:SCHEME [:ALPHA "l"] [:ALPHA "d"] [:ALPHA "a"] [:ALPHA "p"]] ":" [:HIER-PART "//" [:AUTHORITY [:HOST [:IP-LITERAL "[" [:IPV6ADDRESS [:H16 [:HEXDIG "2"] [:HEXDIG "0"] [:HEXDIG "0"] [:HEXDIG "1"]] ":" [:H16 [:HEXDIG "d"] [:HEXDIG "b"] [:HEXDIG "8"]] "::" [:H16 [:HEXDIG "7"]]] "]"]]] [:PATH-ABEMPTY "/" [:SEGMENT [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:SUB-DELIMS "="]] [:PCHAR [:UNRESERVED [:ALPHA "G"]]] [:PCHAR [:UNRESERVED [:ALPHA "B"]]]]]] "?" [:QUERY [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "b"]]] [:PCHAR [:UNRESERVED [:ALPHA "j"]]] [:PCHAR [:UNRESERVED [:ALPHA "e"]]] [:PCHAR [:UNRESERVED [:ALPHA "c"]]] [:PCHAR [:UNRESERVED [:ALPHA "t"]]] [:PCHAR [:UNRESERVED [:ALPHA "C"]]] [:PCHAR [:UNRESERVED [:ALPHA "l"]]] [:PCHAR [:UNRESERVED [:ALPHA "a"]]] [:PCHAR [:UNRESERVED [:ALPHA "s"]]] [:PCHAR [:UNRESERVED [:ALPHA "s"]]] "?" [:PCHAR [:UNRESERVED [:ALPHA "o"]]] [:PCHAR [:UNRESERVED [:ALPHA "n"]]] [:PCHAR [:UNRESERVED [:ALPHA "e"]]]]]"#,
    ),
];

#[test]
fn uris() {
    for &(uri, expected) in URIS {
        assert_eq!(parse(&URI, uri), expected);
    }
}

#[test]
fn phone_uri() {
    let expected = r#"[:TELEPHONE-URI "tel:" [:TELEPHONE-SUBSCRIBER [:GLOBAL-NUMBER
        [:GLOBAL-NUMBER-DIGITS "+" [:DIGIT "1"]
        [:PHONEDIGIT [:VISUAL-SEPARATOR "-"]] [:PHONEDIGIT [:DIGIT "2"]]
        [:PHONEDIGIT [:DIGIT "0"]] [:PHONEDIGIT [:DIGIT "1"]]
        [:PHONEDIGIT [:VISUAL-SEPARATOR "-"]] [:PHONEDIGIT [:DIGIT "5"]]
        [:PHONEDIGIT [:DIGIT "5"]] [:PHONEDIGIT [:DIGIT "5"]]
        [:PHONEDIGIT [:VISUAL-SEPARATOR "-"]] [:PHONEDIGIT [:DIGIT "0"]]
        [:PHONEDIGIT [:DIGIT "1"]] [:PHONEDIGIT [:DIGIT "2"]]
        [:PHONEDIGIT [:DIGIT "3"]]]]]]"#;
    assert_eq!(parse(&PHONE_URI, "tel:+1-201-555-0123"), squish(expected));
}

#[test]
fn reading_files() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/abnf_uri.txt");
    let builder = Parser::builder().input_format(InputFormat::Abnf).abnf_case_insensitive(true);
    let from_file = builder.build_file(path).unwrap();
    let from_text = builder.build(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(from_file.grammar(), from_text.grammar());
    assert_eq!(from_file.grammar(), URI.grammar());
    assert_eq!(from_file.start(), URI.start());
}

#[test]
fn german() {
    let parser = abnf(
        r"
; a parser for the German programming language
; http://esolangs.org/wiki/German

S = <*1space> (A / B) *(<space> (A / B)) <*1space>
A = #'BEER'
B = #'SCHNITZEL'
space = #'\s+'
",
    );
    assert_eq!(
        parse(&parser, " BEER SCHNITZEL BEER BEER SCHNITZEL SCHNITZEL\n  BEER BEER BEER "),
        squish(
            r#"[:S [:A "BEER"] [:B "SCHNITZEL"] [:A "BEER"] [:A "BEER"] [:B "SCHNITZEL"]
            [:B "SCHNITZEL"] [:A "BEER"] [:A "BEER"] [:A "BEER"]]"#
        )
    );
}

#[test]
fn lookahead() {
    let parser = abnf(
        "S = &(A 'c') 1*'a' B
         A = 'a' [A] 'b'
         <B> = 'b' [B] 'c'",
    );
    assert_eq!(
        parse(&parser, "aaaabbbbcccc"),
        r#"[:S "a" "a" "a" "a" "b" "b" "b" "b" "c" "c" "c" "c"]"#
    );
    assert_eq!(
        parser.parse_total("aaabbbc").to_string(),
        r#"[:S "a" "a" "a" "b" "b" "b" "c" [:instaparse/failure ""] [:instaparse/failure ""]]"#
    );
}

#[test]
fn repetitions() {
    let parser = abnf(
        "S = A B C D E FG
         A = *'a'
         B = 2*'b'
         C = *2'c'
         D = 2'd'
         E = 2*4'e'
         FG = 2('f' 'g')",
    );
    for text in ["aabbccddeefgfg", "bbbbbbddeeeefgfg", "bbcddeefgfg"] {
        assert!(parser.parse(text).is_ok(), "{text}");
    }
    for text in ["", "bccddeefgfg", "aaaabbbbcccddeefgfg", "aabbccddeefg", "aabbccddeeffgg"] {
        assert!(parser.parse(text).is_err(), "{text}");
    }
}

/// `*` and `[` would be special in a regular expression.
#[test]
fn character_range() {
    let parser = abnf("S = %d42-91");
    for i in 1..=100u8 {
        let text = char::from(i).to_string();
        assert_eq!(parser.parse(&text).is_ok(), (42..=91).contains(&i), "{text:?}");
    }
}

#[test]
fn characters_beyond_the_basic_plane() {
    for grammar in ["S = %x1F4A9", "S = %x1F4A8-1F4A9"] {
        let parser = abnf(grammar);
        check_parses(&parser, "💩", &[r#"[:S "💩"]"#]);
        for text in ["💩💩", "\u{D7FF}", "\u{F4A9}", "💧", ""] {
            assert!(parser.parse(text).is_err(), "{grammar} {text:?}");
        }
    }
    let three = abnf("S = %x1F4A9.1F4A9.1F4A9");
    check_parses(&three, "💩💩💩", &[r#"[:S "💩" "💩" "💩"]"#]);
    assert!(three.parse("💩").is_err());

    let string = ebnf("S = '💩'*");
    check_parses(&string, "💩💩💩", &[r#"[:S "💩" "💩" "💩"]"#]);
    assert!(string.parse("💩💧").is_err());
}

#[test]
fn abnf_combinators() {
    let mut grammar: Grammar = [("S", abnf_rule("A / B").unwrap())].into_iter().collect();
    grammar.extend(abnf_rules("<a> = 1*'a'").unwrap().iter().map(|(name, rule)| {
        assert_eq!(name, "a");
        ("A", rule.clone())
    }));
    grammar.insert("B", abnf_rule("'='").unwrap());
    let parser = Parser::from_grammar(grammar, "S").unwrap();
    assert_eq!(parse(&parser, "aAaa"), r#"[:S "a" "a" "a" "a"]"#);
    assert_eq!(parse(&parser, "="), r#"[:S [:B "="]]"#);
}

#[test]
fn string_ci() {
    let ebnf = || Parser::builder().input_format(InputFormat::Ebnf);
    let abnf = || Parser::builder().input_format(InputFormat::Abnf);
    let build = |builder: ParserBuilder| builder.build("S = 'Hi'").unwrap();
    let single = |rule: Combinator| {
        Parser::from_grammar([("S", rule)].into_iter().collect::<Grammar>(), "S").unwrap()
    };
    for (parser, case_insensitive) in [
        (build(ebnf()), false),
        (build(ebnf().string_ci(false)), false),
        (build(ebnf().string_ci(true)), true),
        (single(ebnf_rule("'Hi'").unwrap()), false),
        (single(ebnf_rule("'Hi'").unwrap().with_string_ci(true)), true),
        (build(abnf()), true),
        (build(abnf().string_ci(false)), false),
        (build(abnf().string_ci(true)), true),
        (single(abnf_rule("'Hi'").unwrap()), true),
        (single(abnf_rule("'Hi'").unwrap().with_string_ci(false)), false),
    ] {
        assert_eq!(parse(&parser, "Hi"), r#"[:S "Hi"]"#);
        assert_eq!(parser.parse("hi").is_ok(), case_insensitive, "{parser:?}");
        if case_insensitive {
            assert_eq!(parse(&parser, "hi"), r#"[:S "Hi"]"#);
        }
    }
}

#[test]
fn case_insensitive_rule_names() {
    let grammar = "Start = Word\n wORD = 1*alpha";
    assert!(Parser::builder().input_format(InputFormat::Abnf).build(grammar).is_err());
    let parser = Parser::builder()
        .input_format(InputFormat::Abnf)
        .abnf_case_insensitive(true)
        .build(grammar)
        .unwrap();
    assert_eq!(parse(&parser, "ab"), r#"[:START [:WORD [:ALPHA "a"] [:ALPHA "b"]]]"#);
}
