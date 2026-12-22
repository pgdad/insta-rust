//! Instaparse's `core_test`: the examples from its tutorial.

mod common;

use std::collections::BTreeSet;

use common::{check_parses, ebnf, enlive, parse, squish};
use instaparse::combinators::{
    alt, cat, ebnf as rule, ebnf_rules, hide_tag, look, nt, opt, plus, string,
};
use instaparse::{
    AutoWhitespace, Combinator, Element, Grammar, GrammarError, InputFormat, LineCol, Node,
    OutputFormat, ParseOptions, Parser, Transform, Tree, Unhide,
};

const AS_AND_BS: &str = "S = AB*
    AB = A B
    A = 'a'+
    B = 'b'+";

const AS_AND_BS_REGEX: &str = "S = AB*
    AB = A B
    A = #'a'+
    B = #'b'+";

const AS_AND_BS_ALTERNATIVE: &str = r#"S:={AB}  ;
    AB ::= (A, B)
    A : "a" + ;
    B ='b' + ;"#;

const AS_AND_BS_VARIATION1: &str = "S = AB*
    AB = 'a'+ 'b'+";

const AS_AND_BS_VARIATION2: &str = "S = ('a'+ 'b'+)*";

const PAREN_AB: &str = "paren-wrapped = '(' seq-of-A-or-B ')'
    seq-of-A-or-B = ('a' | 'b')*";

const PAREN_AB_HIDE_PARENS: &str = "paren-wrapped = <'('> seq-of-A-or-B <')'>
    seq-of-A-or-B = ('a' | 'b')*";

const PAREN_AB_MANUALLY_FLATTENED: &str = "paren-wrapped = <'('> ('a' | 'b')* <')'>";

const PAREN_AB_HIDE_TAG: &str = "paren-wrapped = <'('> seq-of-A-or-B <')'>
    <seq-of-A-or-B> = ('a' | 'b')*";

const PAREN_AB_HIDE_BOTH_TAGS: &str = "<paren-wrapped> = <'('> seq-of-A-or-B <')'>
    <seq-of-A-or-B> = ('a' | 'b')*";

const ADDITION: &str = "plus = plus <'+'> plus | num
    num = #'[0-9]'+";

const DIGIT_ADDITION: &str = "plus = plus <'+'> plus | num
    num = '0'|'1'|'2'|'3'|'4'|'5'|'6'|'7'|'8'|'9'";

const WORDS_AND_NUMBERS: &str = r#"sentence = token (<whitespace> token)*
    <token> = word | number
    whitespace = #'\s+'
    word = #'[a-zA-Z]+'
    number = #'[0-9]+'"#;

const WORDS_AND_NUMBERS_BY_CHARACTER: &str = r#"sentence = token (<whitespace> token)*
    <token> = word | number
    whitespace = #'\s+'
    word = letter+
    number = digit+
    <letter> = #'[a-zA-Z]'
    <digit> = #'[0-9]'"#;

const AMBIGUOUS: &str = "S = A A
    A = 'a'*";

const NOT_AMBIGUOUS: &str = "S = A A
    A = #'a*'";

const REPEATED_A: &str = "S = 'a'+";

const LOOKAHEAD: &str = "S = &'ab' ('a' | 'b')+";

const NEGATIVE_LOOKAHEAD: &str = "S = !'ab' ('a' | 'b')+";

const ABC: &str = "S = &(A 'c') 'a'+ B
    A = 'a' A? 'b'
    <B> = 'b' B? 'c'";

const AMBIGUOUS_TOKENIZER: &str = r#"sentence = token (<whitespace> token)*
    <token> = keyword | identifier
    whitespace = #'\s+'
    identifier = #'[a-zA-Z]+'
    keyword = 'cond' | 'defn'"#;

const UNAMBIGUOUS_TOKENIZER: &str = r#"sentence = token (<whitespace> token)*
    <token> = keyword | !keyword identifier
    whitespace = #'\s+'
    identifier = #'[a-zA-Z]+'
    keyword = 'cond' | 'defn'"#;

const UNAMBIGUOUS_TOKENIZER_IMPROVED: &str = r#"sentence = token (<whitespace> token)*
    <token> = keyword | !keyword identifier
    whitespace = #'\s+'
    end-of-string = !#'[\s\S]'
    identifier = #'[a-zA-Z]+'
    keyword = ('cond' | 'defn') &(whitespace | end-of-string)"#;

const UNAMBIGUOUS_TOKENIZER_IMPROVED2: &str = r#"sentence = token (<whitespace> token)*
    <token> = keyword | !(keyword (whitespace | end-of-string)) identifier
    whitespace = #'\s+'
    end-of-string = !#'[\s\S]'
    identifier = #'[a-zA-Z]+'
    keyword = 'cond' | 'defn'"#;

const UNAMBIGUOUS_TOKENIZER_IMPROVED3: &str = r#"sentence = token (<whitespace> token)*
    <token> = keyword | !keyword identifier
    whitespace = #'\s+'
    identifier = #'[a-zA-Z]+'
    keyword = #'cond\b' | #'defn\b'"#;

const PREFERENTIAL_TOKENIZER: &str = r#"sentence = token (<whitespace> token)*
    <token> = keyword / identifier
    whitespace = #'\s+'
    identifier = #'[a-zA-Z]+'
    keyword = 'cond' | 'defn'"#;

const ORD: &str = "S = Even / Odd
    Even = 'aa'*
    Odd = 'a'+";

const KEYWORDS_FIRST: &str = r#"S = token (<ws> token)*
    ws = #'\s+'
    keyword = 'hello' | 'bye'
    identifier = #'\S+'
    token = keyword / identifier
    "#;

const EVEN_ODD: &str = "S = Even | Odd
    eos = !#'.'
    Even = 'aa'*
    Odd = !(Even eos) 'a'+";

const ARITHMETIC: &str = "expr = add-sub
    <add-sub> = mul-div | add | sub
    add = add-sub <'+'> mul-div
    sub = add-sub <'-'> mul-div
    <mul-div> = term | mul | div
    mul = mul-div <'*'> term
    div = mul-div <'/'> term
    <term> = number | <'('> add-sub <')'>
    number = #'[0-9]+'";

const WHITESPACE: &str = r#"whitespace = #'\s+'"#;

const AUTO_WHITESPACE: &str = r#"S = A B
    <A> = 'foo'
    <B> = #'\d+'"#;

const WORDS_AND_NUMBERS_AUTO_WHITESPACE: &str = "sentence = token+
    <token> = word | number
    word = #'[a-zA-Z]+'
    number = #'[0-9]+'";

const WHITESPACE_OR_COMMENTS_V1: &str = r#"ws-or-comment = #'\s+' | comment
    comment = '(*' inside-comment* '*)'
    inside-comment =  ( !('*)' | '(*') #'.' ) | comment"#;

const WHITESPACE_OR_COMMENTS_V2: &str = r#"ws-or-comments = #'\s+' | comments
    comments = comment+
    comment = '(*' inside-comment* '*)'
    inside-comment =  !( '*)' | '(*' ) #'.' | comment"#;

const WHITESPACE_OR_COMMENTS: &str = r#"ws-or-comments = #'\s+' | comments
    comments = comment+
    comment = '(*' inside-comment* '*)'
    inside-comment =  !'*)' !'(*' #'.' | comment"#;

const WORDS_AND_NUMBERS_AUTO_WHITESPACE_AND_COMMENTS: &str = "sentence = token+
    <token> = word | number
    word = #'[a-zA-Z]+'
    number = #'[0-9]+'";

const EAT_A: &str = "Aeater = #'[a]'+";

const INT_OR_DOUBLE: &str = r#"ws = #'\s+';
    Int = #'[0-9]+';
    Double = #'[0-9]+\.[0-9]*|\.[0-9]+';
    <ConstExpr> = Int | Double;
    Input = ConstExpr <ws> ConstExpr;"#;

const CASE_INSENSITIVE_REGEXP: &str = "S = #'(?i)a+'";

const PARSE: &[(&str, &str, &str)] = &[
    (
        AS_AND_BS,
        "aaaaabbbaaaabb",
        r#"[:S [:AB [:A "a" "a" "a" "a" "a"] [:B "b" "b" "b"]] [:AB [:A "a" "a" "a" "a"] [:B "b" "b"]]]"#,
    ),
    (
        AS_AND_BS_ALTERNATIVE,
        "aaaaabbbaaaabb",
        r#"[:S [:AB [:A "a" "a" "a" "a" "a"] [:B "b" "b" "b"]] [:AB [:A "a" "a" "a" "a"] [:B "b" "b"]]]"#,
    ),
    (
        AS_AND_BS_VARIATION1,
        "aaaaabbbaaaabb",
        r#"[:S [:AB "a" "a" "a" "a" "a" "b" "b" "b"] [:AB "a" "a" "a" "a" "b" "b"]]"#,
    ),
    (
        AS_AND_BS_VARIATION2,
        "aaaaabbbaaaabb",
        r#"[:S "a" "a" "a" "a" "a" "b" "b" "b" "a" "a" "a" "a" "b" "b"]"#,
    ),
    (PAREN_AB, "(aba)", r#"[:paren-wrapped "(" [:seq-of-A-or-B "a" "b" "a"] ")"]"#),
    (PAREN_AB_HIDE_PARENS, "(aba)", r#"[:paren-wrapped [:seq-of-A-or-B "a" "b" "a"]]"#),
    (PAREN_AB_MANUALLY_FLATTENED, "(aba)", r#"[:paren-wrapped "a" "b" "a"]"#),
    (PAREN_AB_HIDE_TAG, "(aba)", r#"[:paren-wrapped "a" "b" "a"]"#),
    (LOOKAHEAD, "abaaaab", r#"[:S "a" "b" "a" "a" "a" "a" "b"]"#),
    (NEGATIVE_LOOKAHEAD, "bbaaaab", r#"[:S "b" "b" "a" "a" "a" "a" "b"]"#),
    (
        WORDS_AND_NUMBERS_BY_CHARACTER,
        "abc 123 def",
        r#"[:sentence [:word "a" "b" "c"] [:number "1" "2" "3"] [:word "d" "e" "f"]]"#,
    ),
    (
        ARITHMETIC,
        "1-2/(3-4)+5*6",
        r#"[:expr [:add [:sub [:number "1"] [:div [:number "2"] [:sub [:number "3"] [:number "4"]]]] [:mul [:number "5"] [:number "6"]]]]"#,
    ),
    (CASE_INSENSITIVE_REGEXP, "aAa", r#"[:S "aAa"]"#),
    (PAREN_AB_HIDE_BOTH_TAGS, "(aba)", r#"("a" "b" "a")"#),
    (ABC, "aabbcc", r#"[:S "a" "a" "b" "b" "c" "c"]"#),
    (ORD, "aaaa", r#"[:S [:Even "aa" "aa"]]"#),
    (ORD, "aaa", r#"[:S [:Odd "a" "a" "a"]]"#),
    (EVEN_ODD, "aaaa", r#"[:S [:Even "aa" "aa"]]"#),
    (EVEN_ODD, "aaa", r#"[:S [:Odd "a" "a" "a"]]"#),
    (
        KEYWORDS_FIRST,
        "hello world",
        r#"[:S [:token [:keyword "hello"]] [:token [:identifier "world"]]]"#,
    ),
    ("S = 'a' S | '' ", "aaaa", r#"[:S "a" [:S "a" [:S "a" [:S "a" [:S]]]]]"#),
    ("S = S 'a' | Epsilon", "aaaa", r#"[:S [:S [:S [:S [:S] "a"] "a"] "a"] "a"]"#),
    ("S = ('a'?)+", "", "[:S]"),
    ("a = b c .\n b = 'b' .\n c = 'c' .", "bc", r#"[:a [:b "b"] [:c "c"]]"#),
    ("S = epsilon", "", "[:S]"),
    (r"S=#'\s*'", "     ", r#"[:S "     "]"#),
    ("S = #'a+'", "aaaaaa", r#"[:S "aaaaaa"]"#),
    ("S = 'a' / eps", "a", r#"[:S "a"]"#),
    ("S = 'a' / eps", "", "[:S]"),
    ("<S> = 'a'", "a", r#"("a")"#),
];

const PARSES: &[(&str, &str, &[&str])] = &[
    (
        AMBIGUOUS,
        "aaaaaa",
        &[
            r#"[:S [:A "a"] [:A "a" "a" "a" "a" "a"]]"#,
            r#"[:S [:A "a" "a" "a" "a" "a" "a"] [:A]]"#,
            r#"[:S [:A "a" "a"] [:A "a" "a" "a" "a"]]"#,
            r#"[:S [:A "a" "a" "a"] [:A "a" "a" "a"]]"#,
            r#"[:S [:A "a" "a" "a" "a"] [:A "a" "a"]]"#,
            r#"[:S [:A "a" "a" "a" "a" "a"] [:A "a"]]"#,
            r#"[:S [:A] [:A "a" "a" "a" "a" "a" "a"]]"#,
        ],
    ),
    (NOT_AMBIGUOUS, "aaaaaa", &[r#"[:S [:A "aaaaaa"] [:A ""]]"#]),
    (
        AMBIGUOUS_TOKENIZER,
        "defn my cond",
        &[
            r#"[:sentence [:identifier "defn"] [:identifier "my"] [:identifier "cond"]]"#,
            r#"[:sentence [:keyword "defn"] [:identifier "my"] [:identifier "cond"]]"#,
            r#"[:sentence [:identifier "defn"] [:identifier "my"] [:keyword "cond"]]"#,
            r#"[:sentence [:keyword "defn"] [:identifier "my"] [:keyword "cond"]]"#,
        ],
    ),
    (
        UNAMBIGUOUS_TOKENIZER,
        "defn my cond",
        &[r#"[:sentence [:keyword "defn"] [:identifier "my"] [:keyword "cond"]]"#],
    ),
    (
        PREFERENTIAL_TOKENIZER,
        "defn my cond",
        &[
            r#"[:sentence [:keyword "defn"] [:identifier "my"] [:keyword "cond"]]"#,
            r#"[:sentence [:identifier "defn"] [:identifier "my"] [:keyword "cond"]]"#,
            r#"[:sentence [:keyword "defn"] [:identifier "my"] [:identifier "cond"]]"#,
            r#"[:sentence [:identifier "defn"] [:identifier "my"] [:identifier "cond"]]"#,
        ],
    ),
    (REPEATED_A, "aaaaaa", &[r#"[:S "a" "a" "a" "a" "a" "a"]"#]),
    (
        UNAMBIGUOUS_TOKENIZER_IMPROVED,
        "defnmy condx",
        &[r#"[:sentence [:identifier "defnmy"] [:identifier "condx"]]"#],
    ),
    (
        UNAMBIGUOUS_TOKENIZER_IMPROVED2,
        "defnmy condx",
        &[r#"[:sentence [:identifier "defnmy"] [:identifier "condx"]]"#],
    ),
    (
        UNAMBIGUOUS_TOKENIZER_IMPROVED3,
        "defnmy condx",
        &[r#"[:sentence [:identifier "defnmy"] [:identifier "condx"]]"#],
    ),
    (
        "Regex = (CharNonRange | Range) +
         Range = Char <'-'> Char
         CharNonRange = Char ! ('-' Char)
         Char = #'[-x]' | 'c' (! 'd') 'x'",
        "x-cx",
        &[r#"[:Regex [:Range [:Char "x"] [:Char "c" "x"]]]"#],
    ),
];

#[test]
fn single_parses() {
    let optimize = ParseOptions::new().optimize_memory(true);
    for &(grammar, text, expected) in PARSE {
        let parser = ebnf(grammar);
        assert_eq!(parse(&parser, text), expected, "{grammar}");
        assert_eq!(parser.parse_with(text, &optimize).unwrap().to_string(), expected, "{grammar}");
    }
}

#[test]
fn all_parses() {
    for &(grammar, text, expected) in PARSES {
        check_parses(&ebnf(grammar), text, expected);
    }
}

#[test]
fn preferred_parse_comes_first() {
    let first = r#"[:sentence [:keyword "defn"] [:identifier "my"] [:keyword "cond"]]"#;
    assert_eq!(parse(&ebnf(PREFERENTIAL_TOKENIZER), "defn my cond"), first);
}

#[test]
fn failures() {
    for (grammar, text) in [
        (LOOKAHEAD, "bbaaaab"),
        (NEGATIVE_LOOKAHEAD, "abaaaab"),
        (ABC, "aabbc"),
        ("S = 'a'+", "AaaAaa"),
        ("f = #'asdf'", ""),
    ] {
        let failure = ebnf(grammar).parse(text).unwrap_err();
        let optimize = ParseOptions::new().optimize_memory(true);
        assert_eq!(ebnf(grammar).parse_with(text, &optimize), Err(failure), "{grammar}");
    }
}

#[test]
fn enlive_format() {
    let parser = enlive(AS_AND_BS);
    let expected = squish(
        r#"{:tag :S, :content
            ({:tag :AB, :content
            ({:tag :A, :content ("a" "a" "a" "a" "a")}
            {:tag :B, :content ("b" "b" "b")})}
            {:tag :AB, :content
            ({:tag :A, :content ("a" "a" "a" "a")}
            {:tag :B, :content ("b" "b")})})}"#,
    );
    assert_eq!(parse(&parser, "aaaaabbbaaaabb"), expected);
    let optimize = ParseOptions::new().optimize_memory(true);
    let tree = parser.parse_with("aaaaabbbaaaabb", &optimize).unwrap();
    assert_eq!(tree.to_string(), expected);
    assert!(tree.used_memory_optimization());
}

#[test]
fn partial_parses() {
    let parser = ebnf(REPEATED_A);
    let partial = ParseOptions::new().partial(true);
    assert_eq!(parser.parse_with("aaaaaa", &partial).unwrap().to_string(), r#"[:S "a"]"#);
    let trees: Vec<_> =
        parser.parses_with("aaaaaa", &partial).unwrap().map(|t| t.to_string()).collect();
    let expected: Vec<_> = (1..=6).map(|n| format!("[:S{}]", r#" "a""#.repeat(n))).collect();
    assert_eq!(trees, expected);
}

#[test]
fn total_parses() {
    let parser = enlive(EAT_A);
    let trees: Vec<_> = parser.parses_total("aaaaaaaabbbbbb").map(|t| t.to_string()).collect();
    assert_eq!(
        trees,
        [
            r#"{:tag :Aeater, :content ("a" "a" "a" "a" "a" "a" "a" "a" {:tag :instaparse/failure, :content ("bbbbbb")})}"#
        ]
    );
}

#[test]
fn unhide() {
    let shown = r#"[:paren-wrapped "(" [:seq-of-A-or-B "a" "b" "a" "b" "a"] ")"]"#;
    let tags = r#"[:paren-wrapped [:seq-of-A-or-B "a" "b" "a" "b" "a"]]"#;
    let content = r#"[:paren-wrapped "(" "a" "b" "a" "b" "a" ")"]"#;
    for (grammar, unhide, expected) in [
        (PAREN_AB_HIDE_PARENS, Unhide::Content, shown),
        (PAREN_AB_HIDE_PARENS, Unhide::All, shown),
        (PAREN_AB_HIDE_PARENS, Unhide::Tags, tags),
        (PAREN_AB_HIDE_TAG, Unhide::Tags, tags),
        (PAREN_AB_HIDE_TAG, Unhide::Content, content),
        (PAREN_AB_HIDE_TAG, Unhide::All, shown),
        (PAREN_AB_HIDE_BOTH_TAGS, Unhide::All, shown),
    ] {
        let options = ParseOptions::new().unhide(unhide);
        let tree = ebnf(grammar).parse_with("(ababa)", &options).unwrap();
        assert_eq!(tree.to_string(), expected, "{grammar} {options:?}");
    }

    let options = ParseOptions::new().unhide(Unhide::All);
    let parser = ebnf(WORDS_AND_NUMBERS);
    let trees: Vec<_> =
        parser.parses_with("ab 123 cd", &options).unwrap().map(|t| t.to_string()).collect();
    assert_eq!(
        trees,
        [
            r#"[:sentence [:token [:word "ab"]] [:whitespace " "] [:token [:number "123"]] [:whitespace " "] [:token [:word "cd"]]]"#
        ]
    );
}

#[test]
fn auto_whitespace() {
    let parser = |grammar, whitespace: AutoWhitespace| {
        Parser::builder().auto_whitespace(whitespace).build(grammar).unwrap()
    };
    let whitespace = ebnf(WHITESPACE);
    let expected = r#"[:sentence [:word "abc"] [:number "123"] [:number "45"] [:word "de"]]"#;
    for ws in [(&whitespace).into(), AutoWhitespace::Standard, AutoWhitespace::Comma] {
        let words = parser(WORDS_AND_NUMBERS_AUTO_WHITESPACE, ws);
        assert_eq!(parse(&words, " abc 123   45 de "), expected);
    }
    let words = parser(WORDS_AND_NUMBERS_AUTO_WHITESPACE, AutoWhitespace::Comma);
    assert_eq!(parse(&words, ",abc, 123,45\t,de\n"), expected);

    for ws in [(&whitespace).into(), AutoWhitespace::Standard] {
        assert_eq!(parse(&parser(AUTO_WHITESPACE, ws), "foo 123"), r#"[:S "foo" "123"]"#);
    }

    let text = " abc 123 (* 456 *) (* (* 7*) 89 *)  def ";
    let words =
        |comments: Parser| parser(WORDS_AND_NUMBERS_AUTO_WHITESPACE_AND_COMMENTS, comments.into());
    let comments = parser(WHITESPACE_OR_COMMENTS, whitespace.into());
    assert_eq!(
        parse(&words(comments), text),
        r#"[:sentence [:word "abc"] [:number "123"] [:word "def"]]"#
    );
    // These take either whitespace or comments, not both.
    for comments in [WHITESPACE_OR_COMMENTS_V1, WHITESPACE_OR_COMMENTS_V2] {
        assert_eq!(words(ebnf(comments)).parse(text).unwrap_err().index(), 9);
    }
}

#[test]
fn input_options() {
    let ci = Parser::builder().string_ci(true).build(REPEATED_A).unwrap();
    assert_eq!(parse(&ci, "AaaAaa"), r#"[:S "a" "a" "a" "a" "a" "a"]"#);
    let abnf = Parser::builder().input_format(InputFormat::Abnf).build("S = %x30.31").unwrap();
    assert_eq!(parse(&abnf, "01"), r#"[:S "0" "1"]"#);
    let start = Parser::builder().start("Input").build(INT_OR_DOUBLE).unwrap();
    assert_eq!(parse(&start, "31 0.2"), r#"[:Input [:Int "31"] [:Double "0.2"]]"#);
}

fn grammar(rules: impl IntoIterator<Item = (&'static str, Combinator)>) -> Grammar {
    rules.into_iter().collect()
}

#[test]
fn combined_grammars() {
    let s = || ("S", alt([nt("A"), nt("B")]));
    let mut a_or_b = ebnf_rules("A = 'a'*").unwrap();
    a_or_b.extend([s(), ("B", rule("'b'+").unwrap())]);
    let parser = Parser::from_grammar(a_or_b, "S").unwrap();
    assert_eq!(parse(&parser, "aaaaa"), r#"[:S [:A "a" "a" "a" "a" "a"]]"#);
    assert_eq!(parse(&parser, "bbbbb"), r#"[:S [:B "b" "b" "b" "b" "b"]]"#);

    // https://github.com/Engelberg/instaparse/issues/107
    let mut tricky = ebnf_rules("<A> = '='*").unwrap();
    tricky.extend([s(), ("B", rule("'b' '='").unwrap())]);
    let parser = Parser::from_grammar(tricky, "S").unwrap();
    assert_eq!(parse(&parser, "==="), r#"[:S "=" "=" "="]"#);
    assert_eq!(parse(&parser, "b="), r#"[:S [:B "b" "="]]"#);

    let abc = grammar([
        ("S", cat([look(cat([nt("A"), string("c")])), plus(string("a")), nt("B")])),
        ("A", cat([string("a"), opt(nt("A")), string("b")])),
        ("B", hide_tag(cat([string("b"), opt(nt("B")), string("c")]))),
    ]);
    assert_eq!(&abc, ebnf(ABC).grammar());
}

#[test]
fn transforms() {
    let add = Transform::<i64>::new()
        .on("num", |args| Ok(args.text().parse()?))
        .on("plus", |args| Ok(args.into_data()?.into_iter().sum()));
    for parser in [ebnf(ADDITION), enlive(ADDITION), enlive(DIGIT_ADDITION)] {
        assert_eq!(add.eval(&parser.parse("1+2+3+4+5").unwrap()).unwrap(), 15);
    }
    let parser = ebnf(ADDITION);
    let sums: Vec<_> =
        parser.parses("1+2+3+4+5").unwrap().map(|tree| add.eval(&tree).unwrap()).collect();
    assert_eq!(sums, [15; 14]);

    let calculate = Transform::<i64>::new()
        .on("number", |args| Ok(args.text().parse()?))
        .on("add", |args| args.data().map(|[a, b]| a + b).map_err(Into::into))
        .on("sub", |args| args.data().map(|[a, b]| a - b).map_err(Into::into))
        .on("mul", |args| args.data().map(|[a, b]| a * b).map_err(Into::into))
        .on("div", |args| args.data().map(|[a, b]| a / b).map_err(Into::into))
        .on("expr", |args| args.data().map(|[value]| value).map_err(Into::into));
    let tree = ebnf(ARITHMETIC).parse("1-2/(3-4)+5*6").unwrap();
    assert_eq!(calculate.eval(&tree).unwrap(), 33);
}

/// A tree of positions, like `(0..2 "a" (1..2 "b"))`.
fn spans(element: &Element) -> String {
    let span = element.span().unwrap();
    let mut out = format!("([{} {}]", span.start, span.end);
    for node in element.children() {
        match node {
            Node::Element(child) => out += &format!(" {}", spans(child)),
            Node::Text(text) => out += &format!(" {text:?}"),
        }
    }
    out + ")"
}

#[test]
fn span_tests() {
    let as_and_bs = r#"([0 13] ([0 7] ([0 4] "a" "a" "a" "a") ([4 7] "b" "b" "b")) ([7 11] ([7 9] "a" "a") ([9 11] "b" "b")) ([11 13] ([11 12] "a") ([12 13] "b")))"#;
    let nested = r#"([0 4] "a" ([1 4] "a" ([2 4] "a" ([3 4] "a" ([4 4])))))"#;
    let total = r#"([0 14] ([0 8] ([0 5] "a" "a" "a" "a" "a") ([5 8] "b" "b" "b")) ([8 14] ([8 10] "a" "a") ([10 14] ([10 14] "cabb"))))"#;
    for options in [ParseOptions::new(), ParseOptions::new().optimize_memory(true)] {
        for format in [OutputFormat::Hiccup, OutputFormat::Enlive] {
            let parser = Parser::builder().output_format(format).build(AS_AND_BS).unwrap();
            let tree = parser.parse_with("aaaabbbaabbab", &options).unwrap();
            assert_eq!(spans(tree.root().unwrap()), as_and_bs);
            let tree = parser.parse_total_with("aaaaabbbaacabb", &options);
            assert_eq!(spans(tree.root().unwrap()), total);
        }
        let tree = ebnf("S = 'a' S | '' ").parse_with("aaaa", &options).unwrap();
        assert_eq!(spans(tree.root().unwrap()), nested);
    }
}

#[test]
fn round_trips() {
    for grammar in [
        AS_AND_BS,
        AS_AND_BS_REGEX,
        AS_AND_BS_VARIATION1,
        AS_AND_BS_VARIATION2,
        PAREN_AB,
        PAREN_AB_HIDE_PARENS,
        PAREN_AB_MANUALLY_FLATTENED,
        PAREN_AB_HIDE_TAG,
        PAREN_AB_HIDE_BOTH_TAGS,
        ADDITION,
        DIGIT_ADDITION,
        WORDS_AND_NUMBERS,
        WORDS_AND_NUMBERS_BY_CHARACTER,
        AMBIGUOUS,
        NOT_AMBIGUOUS,
        REPEATED_A,
        LOOKAHEAD,
        NEGATIVE_LOOKAHEAD,
        ABC,
        AMBIGUOUS_TOKENIZER,
        UNAMBIGUOUS_TOKENIZER,
        PREFERENTIAL_TOKENIZER,
        ORD,
        KEYWORDS_FIRST,
        EVEN_ODD,
        ARITHMETIC,
        WHITESPACE,
        WHITESPACE_OR_COMMENTS_V1,
        WHITESPACE_OR_COMMENTS_V2,
        WHITESPACE_OR_COMMENTS,
        EAT_A,
        INT_OR_DOUBLE,
    ] {
        for whitespace in [false, true] {
            let mut builder = Parser::builder();
            if whitespace {
                builder = builder.auto_whitespace(ebnf("auto-ws = #'\\s+'"));
            }
            let parser = builder.build(grammar).unwrap_or_else(|e| panic!("{grammar}\n{e}"));
            let again = ebnf(&parser.to_string());
            assert_eq!(again.to_string(), parser.to_string());
            assert_eq!(again.start(), parser.start());
            if !whitespace {
                assert_eq!(again.grammar(), parser.grammar());
            }
        }
    }
}

/// Instaparse prints the first two alike, and can't read some of the others.
#[test]
fn printing_nested_lookahead() {
    for (grammar, printed) in [
        ("S = (&'a')+", r#"S = (&"a")+"#),
        ("S = &('a'+)", r#"S = &"a"+"#),
        ("S = (!'a')? 'b'", r#"S = (!"a")? "b""#),
        ("S = !(!'a') &(!'b') !(&'c')", r#"S = !(!"a") &(!"b") !(&"c")"#),
        ("S = &<!'a'>*", r#"S = &<!"a">*"#),
        ("S = ('a' &'b')?", r#"S = ("a" &"b")?"#),
    ] {
        let parser = ebnf(grammar);
        assert_eq!(parser.to_string(), printed);
        assert_eq!(ebnf(printed).grammar(), parser.grammar());
    }
}

fn line_cols(tree: &Tree) -> Vec<[usize; 4]> {
    tree.descendants()
        .map(|element| {
            let lc = element.line_col().unwrap();
            [lc.start.line, lc.start.column, lc.end.line, lc.end.column]
        })
        .collect()
}

#[test]
fn line_col() {
    let text = "abc\ndef\ng\nh\ni";
    for parser in [ebnf(WORDS_AND_NUMBERS), enlive(WORDS_AND_NUMBERS_BY_CHARACTER)] {
        let tree = parser.parse(text).unwrap().with_line_col(text);
        assert_eq!(
            line_cols(&tree),
            [[1, 1, 5, 2], [1, 1, 1, 4], [2, 1, 2, 4], [3, 1, 3, 2], [4, 1, 4, 2], [5, 1, 5, 2]]
        );
    }

    // The numbering can continue in another piece of the text.
    let parser = ebnf(WORDS_AND_NUMBERS);
    let start_lines = |text, line| -> Vec<_> {
        let tree =
            parser.parse(text).unwrap().with_line_col_from(text, LineCol { line, column: 1 });
        line_cols(&tree).iter().map(|lc| lc[0]).collect()
    };
    assert_eq!(start_lines("abc\ndef", 1), [1, 1, 2]);
    assert_eq!(start_lines("g\nh\ni", 3), [3, 3, 4, 5]);
}

#[test]
fn printing_long_sequences() {
    let many = [r#""a""#; 33].join(" ");
    let grammar = "<paren-wrapped> = <'('> seq-of-A-or-B <')'>
                   seq-of-A-or-B = ('a' | 'b')*";
    let text = format!("({})", "a".repeat(33));
    assert_eq!(parse(&ebnf(grammar), &text), format!("([:seq-of-A-or-B {many}])"));
    assert_eq!(
        parse(&enlive(grammar), &text),
        format!("({{:tag :seq-of-A-or-B, :content ({many})}})")
    );

    let text = format!("x{}", "a".repeat(33));
    assert_eq!(
        parse(&enlive("S = 'x' 'a'*"), &text),
        format!("{{:tag :S, :content (\"x\" {many})}}")
    );
    assert_eq!(parse(&ebnf("<S> = 'x' 'a'*"), &text), format!("(\"x\" {many})"));
}

/// Grammars of `specs.cljc`. Not used in instaparse's own tests, and some
/// are invalid there, too.
#[test]
fn notation() {
    for (grammar, index) in
        [("S = !&B A", 5), ("S = 'a' / 'b' | 'c'", 14), ("S = 'a' | 'b' / 'c'", 14)]
    {
        let error = ebnf_rules(grammar).unwrap_err();
        assert!(matches!(error, GrammarError::Syntax(f) if f.index() == index), "{grammar}");
    }

    let rules = |grammar: &str| -> BTreeSet<String> {
        ebnf_rules(grammar)
            .unwrap_or_else(|e| panic!("{grammar}\n{e}"))
            .to_string()
            .lines()
            .map(str::to_owned)
            .collect()
    };
    for (grammar, expected) in [
        ("S = 'a'", &[r#"S = "a""#][..]),
        ("S = X\n X = Y\n Y = Z", &["S = X", "X = Y", "Y = Z"]),
        ("S = X | Y\n Y = A Z\n Z = 'a'", &["S = X | Y", "Y = A Z", r#"Z = "a""#]),
        ("S := A B | C\n C := (A | B) C", &["S = A B | C", "C = (A | B) C"]),
        ("S=A?", &["S = A?"]),
        ("S =(A | B)?", &["S = (A | B)?"]),
        ("S = A, B?, (C C)*, D+, E", &["S = A B? (C C)* D+ E"]),
        ("<S> = <A B?> (C | D)", &["<S> = <A B?> (C | D)"]),
        ("S = A, &B", &["S = A &B"]),
        ("S = &B A", &["S = &B A"]),
        ("S = &B+ A", &["S = &B+ A"]),
        ("S = !B A", &["S = !B A"]),
        ("S = !(&B) A", &["S = !(&B) A"]),
        ("S = 'a' S | Epsilon;\n C = 'b'.\n D = A", &[r#"S = "a" S | ε"#, r#"C = "b""#, "D = A"]),
        ("S = 'a' / 'b'", &[r#"S = "a" / "b""#]),
        (
            "S = A ('a' | 'b')+\n A = !B\n B = 'a' !'b'",
            &[r#"S = A ("a" | "b")+"#, "A = !B", r#"B = "a" !"b""#],
        ),
        (
            "(* A comment about this grammar \n *split* (across) lines *)
             (* And some (* nested *) comments *)
             S = (A*)
             A = 'a'",
            &["S = A*", r#"A = "a""#],
        ),
    ] {
        assert_eq!(rules(grammar), expected.iter().map(|&s| s.to_owned()).collect(), "{grammar}");
    }
}
