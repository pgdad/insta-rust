//! What instaparse doesn't have, or does differently: errors, options,
//! iterators, transforms, and text that isn't ASCII.

mod common;

use std::error::Error;
use std::str::FromStr;

use common::{abnf, ebnf, enlive, parse};
use instaparse::combinators::{char_range, nt, regex, rep, string};
use instaparse::{
    AutoWhitespace, Combinator, Element, Expected, Failure, Grammar, GrammarError, InputFormat,
    LineCol, LineColSpan, Node, OutputFormat, ParseOptions, Parser, Span, Transform,
    TransformError, Tree, Unhide, Value,
};

#[test]
fn main_types_can_be_shared() {
    fn check<T: Send + Sync + 'static>() {}
    check::<Parser>();
    check::<Grammar>();
    check::<Combinator>();
    check::<ParseOptions>();
    check::<Tree>();
    check::<Element>();
    check::<Node>();
    check::<Failure>();
    check::<GrammarError>();
    check::<TransformError>();
    check::<Value<String>>();
}

#[test]
fn concurrent_parses() {
    let parser = ebnf("S = 'a' S 'b' | eps");
    std::thread::scope(|scope| {
        for n in 0..8 {
            let parser = parser.clone();
            scope.spawn(move || {
                let text = "a".repeat(n) + &"b".repeat(n);
                assert_eq!(parser.parse(&text).unwrap().text(), text);
            });
        }
    });
}

// ---------------------------------------------------------------------------
// Grammar errors

fn build_error(grammar: &str) -> GrammarError {
    Parser::new(grammar).unwrap_err()
}

#[test]
fn syntax_errors() {
    for (grammar, line, column) in [
        ("", 1, 1),
        ("S = ", 1, 5),
        ("S = 'a", 1, 5),
        ("S = 'a'\nT = )", 2, 5),
        ("S = 'a' | / 'b'", 1, 11),
        ("S = (* unclosed", 1, 16),
    ] {
        match build_error(grammar) {
            GrammarError::Syntax(failure) => {
                assert_eq!((failure.line(), failure.column()), (line, column), "{grammar:?}");
            }
            other => panic!("{grammar:?}: {other:?}"),
        }
    }
    let error = build_error("S = ");
    assert!(error.to_string().contains("Parse error at line 1, column 5"));
    assert!(
        error.source().unwrap().is::<Box<Failure>>() || error.source().unwrap().is::<Failure>()
    );
}

#[test]
fn undefined_rules_and_starts() {
    let error = build_error("S = A B; A = 'a'");
    assert!(matches!(&error, GrammarError::UndefinedRule(name) if name == "B"), "{error}");
    assert!(error.to_string().contains("`B`"));

    let grammar: Grammar = [("S", nt("Missing"))].into_iter().collect();
    let error = Parser::from_grammar(grammar, "S").unwrap_err();
    assert!(matches!(&error, GrammarError::UndefinedRule(name) if name == "Missing"), "{error}");

    let error = Parser::builder().start("T").build("S = 'a'").unwrap_err();
    assert!(matches!(&error, GrammarError::UnknownStart(name) if name == "T"), "{error}");
    let error = Parser::from_grammar(Grammar::new(), "S").unwrap_err();
    assert!(matches!(&error, GrammarError::UnknownStart(name) if name == "S"), "{error}");
}

#[test]
fn invalid_literals() {
    let error = build_error("S = #'a(b'");
    assert!(matches!(&error, GrammarError::InvalidRegex { pattern, .. } if pattern == "a(b"));
    assert!(error.source().is_some());
    let grammar: Grammar = [("S", regex("["))].into_iter().collect();
    let error = Parser::from_grammar(grammar, "S").unwrap_err();
    assert!(matches!(error, GrammarError::InvalidRegex { .. }));

    for grammar in [r"S = '\q'", r"S = '\u12'", r"S = '\ud800'", r"S = '\400'"] {
        let error = build_error(grammar);
        assert!(matches!(error, GrammarError::InvalidString(_)), "{grammar}: {error:?}");
    }
    for grammar in
        ["S = %x110000", "S = %x62-61", "S = 3*2'a'", "S = %d99999999999", "S = 99999999999'a'"]
    {
        let error = Parser::builder().input_format(InputFormat::Abnf).build(grammar).unwrap_err();
        assert!(matches!(error, GrammarError::InvalidNumber(_)), "{grammar}: {error:?}");
    }
}

#[test]
fn whitespace_conflicts() {
    let error = Parser::builder()
        .auto_whitespace(AutoWhitespace::Standard)
        .auto_whitespace(ebnf("S = ' '"))
        .build("S = 'a'")
        .unwrap_err();
    assert!(matches!(&error, GrammarError::WhitespaceConflict(name) if name == "S"), "{error}");
}

#[test]
fn unreadable_files() {
    let error = Parser::builder().build_file("tests/data/missing.txt").unwrap_err();
    match &error {
        GrammarError::Io(error) => assert_eq!(error.kind(), std::io::ErrorKind::NotFound),
        other => panic!("{other:?}"),
    }
    assert!(error.source().is_some());
}

#[test]
fn escapes_in_literals() {
    for (grammar, text) in [
        (r"S = '\n\t\\'", "\n\t\\"),
        (r"S = '\''", "'"),
        (r#"S = "\"""#, "\""),
        (r"S = '\u00e4\ud83d\udca9'", "ä💩"),
        (r"S = '\101'", "A"),
        (r"S = #'\d\\'", "7\\"),
        (r"S = #'\''", "'"),
    ] {
        let parser = ebnf(grammar);
        assert_eq!(parser.parse(text).unwrap().text(), text, "{grammar}");
        assert_eq!(ebnf(&parser.to_string()).parse(text).unwrap().text(), text, "{parser}");
    }
}

#[test]
#[should_panic]
fn reversed_repetition() {
    rep(3, 2, string("a"));
}

#[test]
#[should_panic]
fn reversed_range() {
    char_range('b', 'a');
}

// ---------------------------------------------------------------------------
// Parsers and options

#[test]
fn parser_accessors() {
    let parser = Parser::from_str("T = 'a'; S = T").unwrap();
    assert_eq!((parser.start(), parser.output_format()), ("T", OutputFormat::Hiccup));
    assert_eq!(parser.grammar().len(), 2);
    assert_eq!(parser.grammar().get("S"), Some(&nt("T")));

    let parser = Parser::builder().start("S").build("T = 'a'; S = T").unwrap();
    assert_eq!(parser.to_string(), "S = T\nT = \"a\"");
}

#[test]
fn options_can_be_combined() {
    let parser = ebnf("S = A+; <A> = <'('> 'a'+ <')'>");
    let options = ParseOptions::new();
    let show = |options: &ParseOptions, text| parser.parse_with(text, options).unwrap().to_string();

    assert_eq!(show(&options, "(a)(a)"), r#"[:S "a" "a"]"#);
    let a = options.clone().start("A");
    assert_eq!(show(&a, "(aa)"), r#"("a" "a")"#);
    assert!(parser.parse_with("(a)(a)", &a).is_err());
    let partial = a.clone().partial(true).unhide(Unhide::All);
    assert_eq!(show(&partial, "(a)(a)"), r#"[:A "(" "a" ")"]"#);
    let everything = options.partial(true).unhide(Unhide::Tags).optimize_memory(true);
    let trees: Vec<_> =
        parser.parses_with("(a)(a)", &everything).unwrap().map(|t| t.to_string()).collect();
    assert_eq!(trees, [r#"[:S [:A "a"]]"#, r#"[:S [:A "a"] [:A "a"]]"#]);
}

#[test]
#[should_panic = "there is no rule called `X`"]
fn unknown_start_option() {
    let _ = ebnf("S = 'a'").parse_with("a", &ParseOptions::new().start("X"));
}

#[test]
fn total_parses() {
    let parser = ebnf("S = 'a' B 'c'; B = 'b'");
    let tree = parser.parse_total("abc");
    assert!(tree.failure().is_none());
    assert_eq!(Ok(tree), parser.parse("abc"));

    // As in instaparse, the failure can take the place of parts that matched.
    for (text, expected, failed) in [
        ("abx", r#"[:S "a" [:B "b"] [:instaparse/failure "x"]]"#, "x"),
        ("axc", r#"[:S [:instaparse/failure "axc"]]"#, "axc"),
    ] {
        let tree = parser.parse_total(text);
        assert_eq!(tree.to_string(), expected);
        assert_eq!(tree.failure(), parser.parse(text).err().as_ref());
        let failures: Vec<_> =
            tree.descendants().filter(|e| e.is_failure()).map(|e| e.text().into_owned()).collect();
        assert_eq!(failures, [failed]);
    }
}

#[test]
fn iterating_over_parses() {
    let parser = ebnf("S = A A; A = 'a'*");
    let mut parses = parser.parses("aaa").unwrap();
    assert!(parses.failure().is_none());
    assert_eq!(parses.by_ref().count(), 4);
    assert!(parses.next().is_none());
    assert!(parses.next().is_none());

    let failure = parser.parses("aab").map(|_| ()).unwrap_err();
    assert_eq!(failure.index(), 2);
    let mut parses = parser.parses_total("aab");
    assert_eq!(parses.failure(), Some(&failure));
    assert!(parses.all(|tree| tree.failure() == Some(&failure) && tree.text() == "aab"));

    // There can be infinitely many.
    let endless = ebnf("S = S | 'a'");
    let trees: Vec<_> = endless.parses("a").unwrap().take(3).map(|t| t.to_string()).collect();
    assert_eq!(trees, [r#"[:S "a"]"#, r#"[:S [:S "a"]]"#, r#"[:S [:S [:S "a"]]]"#]);
}

// ---------------------------------------------------------------------------
// Text that isn't ASCII

#[test]
fn spans_are_bytes_and_columns_are_characters() {
    let parser = ebnf("S = (W <#'\\s+'>?)+; W = #'\\w+' / #'💩+'");
    let text = "äöü ß\n💩💩 né";
    let tree = parser.parse(text).unwrap().with_line_col(text);
    assert_eq!(tree.to_string(), r#"[:S [:W "äöü"] [:W "ß"] [:W "💩💩"] [:W "né"]]"#);

    let at = |line, column| LineCol { line, column };
    let actual: Vec<_> = tree
        .root()
        .unwrap()
        .elements()
        .map(|e| (e.span().unwrap(), e.line_col().unwrap()))
        .collect();
    let expected = [
        ((0, 6), at(1, 1), at(1, 4)),
        ((7, 9), at(1, 5), at(1, 6)),
        ((10, 18), at(2, 1), at(2, 3)),
        ((19, 22), at(2, 4), at(2, 6)),
    ]
    .map(|((from, to), start, end)| (Span { start: from, end: to }, LineColSpan { start, end }));
    assert_eq!(actual, expected);
    for element in tree.root().unwrap().elements() {
        assert_eq!(&text[element.span().unwrap().range()], element.text());
    }
}

#[test]
fn failures_between_multibyte_characters() {
    for (parser, text, index) in [
        (ebnf("S = 'äb'"), "äc", 0),
        (ebnf("S = 'ä' 'b'"), "äc", 2),
        (ebnf("S = #'.' 'b'"), "💩c", 4),
        (abnf("S = %xE4 %x1F4A9"), "ä💧", 2),
        (abnf("S = %xE4 %x1F4A9"), "ä", 2),
    ] {
        assert_eq!(parser.parse(text).unwrap_err().index(), index, "{parser} {text}");
        assert!(parser.parse_total(text).failure().is_some());
    }
}

#[test]
fn case_insensitive_strings() {
    let parser = Parser::builder().string_ci(true).build("S = 'Straße ÄÖ'").unwrap();
    assert_eq!(parse(&parser, "sTRAßE äÖ"), r#"[:S "Straße ÄÖ"]"#);
    assert!(parser.parse("strasse äö").is_err());
}

#[test]
fn unicode_rule_names() {
    assert_eq!(parse(&ebnf("größe = 数+; 数 = #'[0-9]'"), "12"), r#"[:größe [:数 "1"] [:数 "2"]]"#);
}

// ---------------------------------------------------------------------------
// Trees

#[test]
fn trees_ignore_positions_and_formats_when_compared() {
    let a = ebnf("S = <' '>? 'a'").parse("a").unwrap();
    let b = enlive("S = <' '>? 'a'").parse(" a").unwrap();
    assert_eq!(a, b);
    assert_ne!(a.span(), b.span());
    assert_ne!(a.to_string(), b.to_string());
    assert_eq!(a.to_string(), b.with_format(OutputFormat::Hiccup).to_string());
    assert_eq!(a.root(), Some(&Element::new("S", [Node::from("a")])));
}

#[test]
fn navigating_trees() {
    let tree = ebnf("S = A B A 'x'; A = 'a'; B = A 'b'").parse("aabax").unwrap();
    let root = tree.root().unwrap();
    assert_eq!(root.elements().map(Element::tag).collect::<Vec<_>>(), ["A", "B", "A"]);
    assert_eq!(root.child("B").unwrap().text(), "ab");
    assert!(root.child("C").is_none());
    let tags: Vec<_> = tree.descendants().map(Element::tag).collect();
    assert_eq!(tags, ["S", "A", "B", "A", "A"]);
    assert_eq!(root.children()[3].as_text(), Some("x"));
    assert!(root.children()[3].as_element().is_none());
}

#[test]
fn trees_without_root() {
    let tree = ebnf("<S> = A 'b' A?; A = 'a'").parse("aba").unwrap();
    assert!(tree.root().is_none());
    assert_eq!(tree.nodes().len(), 3);
    assert_eq!((tree.span(), tree.text().as_ref()), (Span { start: 0, end: 3 }, "aba"));
    let empty = ebnf("<S> = <'a'>").parse("a").unwrap();
    assert_eq!((empty.to_string().as_str(), empty.span().end), ("()", 1));
}

// ---------------------------------------------------------------------------
// Transforms

fn sums() -> Parser {
    ebnf("sum = (num | word | <' '>)+; num = #'[0-9]+'; word = #'[a-z]+'")
}

fn numbers<'f>() -> Transform<'f, i64> {
    Transform::new().on("num", |args| Ok(args.text().parse()?))
}

#[test]
fn partial_transforms() {
    let tree = sums().parse("1 a 2").unwrap();
    let Value::Element(sum) = numbers().apply(&tree).unwrap() else { panic!("not an element") };
    assert_eq!((sum.tag.as_str(), sum.span), ("sum", Some(tree.span())));
    let [Value::Data(1), Value::Element(word), Value::Data(2)] = &sum.children[..] else {
        panic!("{sum:?}")
    };
    assert_eq!((word.tag.as_str(), word.children[0].as_text()), ("word", Some("a")));
}

#[test]
fn transform_arguments() {
    let transform = numbers().on("sum", |args| {
        assert_eq!(args.tag(), "sum");
        assert_eq!(args.span(), Some(Span { start: 0, end: 4 }));
        assert_eq!(args.element().elements().count(), 2);
        assert_eq!(args.text(), "1020");
        assert_eq!(args.values(), [Value::Data(10), Value::Data(20)]);
        let [a, b] = args.data()?;
        Ok(a * b)
    });
    let two = ebnf("sum = num num; num = #'[0-9]{2}'");
    assert_eq!(transform.eval(&two.parse("1020").unwrap()).unwrap(), 200);
}

#[test]
fn on_value() {
    let transform = Transform::<i64>::new()
        .on_value("word", |args| Ok(Value::Text(args.text().to_uppercase().into())))
        .on_value("num", |args| Ok(Value::Sequence(args.into_values())))
        .on_value("sum", |args| {
            Ok(Value::Data(args.into_iter().filter(|v| v.as_text() == Some("AB")).count() as i64))
        });
    assert_eq!(transform.eval(&sums().parse("ab 1 c ab").unwrap()).unwrap(), 2);
}

#[test]
fn transform_errors() {
    let tree = sums().parse("1 99999999999999999999 x").unwrap();
    let error = numbers().eval(&tree).unwrap_err();
    assert_eq!((error.tag(), error.span()), ("num", Some(Span { start: 2, end: 22 })));
    assert_eq!(
        error.to_string(),
        "cannot transform `num` at 2..22: number too large to fit in target type"
    );
    assert!(error.into_source().is::<std::num::ParseIntError>());

    let two = |args: instaparse::Args<i64>| Ok(args.data::<2>()?.iter().sum());
    for (text, transform, message) in [
        ("1 2 3", numbers().on("sum", two), "`sum` at 0..5: expected 2 values, but there are 3"),
        (
            "1 b",
            numbers().on("sum", two),
            "`sum` at 0..3: expected data, but found untransformed element `word`",
        ),
        (
            "1",
            Transform::new().on("num", |args| args.data().map(|[x]| x).map_err(Into::into)),
            "`num` at 0..1: expected data, but found text \"1\"",
        ),
        ("1", numbers(), "tree: expected data, but found untransformed element `sum`"),
    ] {
        let error = transform.eval(&sums().parse(text).unwrap()).unwrap_err();
        assert_eq!(error.to_string(), format!("cannot transform {message}"));
        assert!(error.source().is_some());
    }
}

#[test]
fn transforming_trees_without_root() {
    let parser = ebnf("<S> = (num | 'x')*; num = #'[0-9]'");
    let apply = |text| numbers().apply(&parser.parse(text).unwrap()).unwrap();
    assert_eq!(apply(""), Value::Sequence(vec![]));
    assert_eq!(apply("1x"), Value::Sequence(vec![Value::Data(1), Value::Text("x".into())]));
    assert_eq!(numbers().eval(&parser.parse("7").unwrap()).unwrap(), 7);
    let error = numbers().eval(&parser.parse("12").unwrap()).unwrap_err();
    assert_eq!(error.tag(), "");
    assert_eq!(
        error.to_string(),
        "cannot transform tree: expected data, but found sequence of 2 values"
    );
}

#[test]
fn transforms_can_borrow() {
    let mut seen = std::cell::RefCell::new(Vec::new());
    let collect = Transform::<()>::new().on("num", |args| {
        seen.borrow_mut().push(args.text());
        Ok(())
    });
    collect.apply(&sums().parse("1 22 3").unwrap()).unwrap();
    drop(collect);
    assert_eq!(*seen.get_mut(), ["1", "22", "3"]);
}

/// Failures of total parses are elements like any other.
#[test]
fn transforming_failures() {
    let tree = ebnf("sum = num num; num = #'[0-9]'").parse_total("1?");
    assert_eq!(tree.to_string(), r#"[:sum [:num "1"] [:num [:instaparse/failure "?"]]]"#);
    let failed = tree.failure().unwrap();
    assert_eq!(failed.reasons()[0].expected, Expected::Regex("[0-9]".into()));
    let transform = Transform::<i64>::new()
        .on("instaparse/failure", |_| Ok(-1))
        .on("num", |args| match args.values() {
            [Value::Data(failure)] => Ok(*failure),
            _ => Ok(args.text().parse()?),
        })
        .on("sum", |args| Ok(args.into_data()?.into_iter().sum()));
    assert_eq!(transform.eval(&tree).unwrap(), 0);
}
