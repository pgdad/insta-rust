//! Grammars built with combinators, from instaparse's `grammars.cljc`.

use instaparse::combinators::*;
use instaparse::{Grammar, OutputFormat, Parser};

enum Expected {
    /// One of the parses, usually the only one.
    One(&'static str),
    /// All parses, in any order.
    All(&'static [&'static str]),
    Count(usize),
    Fails,
}

use Expected::*;

#[track_caller]
fn check<const N: usize>(rules: [(&str, Combinator); N], start: &str, cases: &[(&str, Expected)]) {
    let hiccup = Parser::from_grammar(rules.into_iter().collect::<Grammar>(), start).unwrap();
    let enlive = Parser::builder()
        .start(start)
        .output_format(OutputFormat::Enlive)
        .build_grammar(hiccup.grammar().clone())
        .unwrap();
    for (text, expected) in cases {
        let trees = |parser: &Parser, limit| -> Vec<String> {
            let parses = parser.parses(text).into_iter().flatten();
            parses.take(limit).map(|tree| tree.to_string()).collect()
        };
        let parser_for = |tree: &str| if tree.starts_with('{') { &enlive } else { &hiccup };
        match expected {
            Fails => assert!(hiccup.parse(text).is_err(), "{hiccup}\n{text}"),
            Count(count) => assert_eq!(trees(&hiccup, 1000).len(), *count, "{hiccup}\n{text}"),
            One(tree) => {
                let actual = trees(parser_for(tree), 50);
                assert!(actual.iter().any(|t| t == tree), "{hiccup}\n{text}: {actual:?}");
            }
            All(expected) => {
                let mut actual = trees(parser_for(expected[0]), 1000);
                actual.sort();
                let mut expected = expected.to_vec();
                expected.sort();
                assert_eq!(actual, expected, "{hiccup}\n{text}");
            }
        }
    }
}

#[test]
fn choices_and_recursion() {
    check(
        [("s", alt([string("a"), string("aa"), string("aaa")]))],
        "s",
        &[
            ("a", One(r#"[:s "a"]"#)),
            ("aa", One(r#"[:s "aa"]"#)),
            ("aaa", One(r#"[:s "aaa"]"#)),
            ("b", Fails),
        ],
    );
    check([("s", alt([string("a"), string("b")]))], "s", &[("b", One(r#"[:s "b"]"#))]);
    check(
        [("s", alt([cat([string("a"), nt("s")]), epsilon()]))],
        "s",
        &[
            ("aaaaa", One(r#"[:s "a" [:s "a" [:s "a" [:s "a" [:s "a" [:s]]]]]]"#)),
            (
                "aaa",
                One(
                    r#"{:tag :s, :content ("a" {:tag :s, :content ("a" {:tag :s, :content ("a" {:tag :s, :content nil})})})}"#,
                ),
            ),
        ],
    );
    check(
        [("y", string("b")), ("x", cat([string("a"), nt("y")]))],
        "x",
        &[("ab", One(r#"[:x "a" [:y "b"]]"#))],
    );
    check(
        [("s", cat([string("a"), string("b"), string("c")]))],
        "s",
        &[
            ("abc", One(r#"[:s "a" "b" "c"]"#)),
            ("abc", One(r#"{:tag :s, :content ("a" "b" "c")}"#)),
        ],
    );
    check(
        [("s", alt([cat([string("a"), nt("s")]), string("a")]))],
        "s",
        &[("aaaa", One(r#"[:s "a" [:s "a" [:s "a" [:s "a"]]]]"#))],
    );
    check(
        [("s", alt([cat([string("a"), nt("s")]), epsilon()]))],
        "s",
        &[("aaaa", One(r#"[:s "a" [:s "a" [:s "a" [:s "a" [:s]]]]]"#))],
    );
    check(
        [("s", alt([cat([string("a"), nt("s"), epsilon()]), string("a")]))],
        "s",
        &[("aaaaa", All(&[r#"[:s "a" [:s "a" [:s "a" [:s "a" [:s "a"]]]]]"#]))],
    );
    check(
        [("s", alt([cat([string("a"), nt("s")]), cat([string("b"), nt("s")]), epsilon()]))],
        "s",
        &[
            (
                "aaa",
                One(
                    r#"{:tag :s, :content ("a" {:tag :s, :content ("a" {:tag :s, :content ("a" {:tag :s, :content nil})})})}"#,
                ),
            ),
            ("bbb", One(r#"[:s "b" [:s "b" [:s "b" [:s]]]]"#)),
        ],
    );
    check(
        [("s", alt([cat([nt("s"), string("a")]), cat([nt("s"), string("b")]), epsilon()]))],
        "s",
        &[
            ("aaaa", All(&[r#"[:s [:s [:s [:s [:s] "a"] "a"] "a"] "a"]"#])),
            (
                "bb",
                All(&[
                    r#"{:tag :s, :content ({:tag :s, :content ({:tag :s, :content nil} "b")} "b")}"#,
                ]),
            ),
        ],
    );
    check(
        [("s", alt([cat([nt("s"), string("a")]), string("a")]))],
        "s",
        &[("aaaa", All(&[r#"[:s [:s [:s [:s "a"] "a"] "a"] "a"]"#]))],
    );
    check(
        [
            ("s", alt([nt("a"), nt("a"), nt("a")])),
            ("a", alt([cat([nt("s"), string("a")]), string("a")])),
        ],
        "s",
        &[("aaa", All(&[r#"[:s [:a [:s [:a [:s [:a "a"]] "a"]] "a"]]"#]))],
    );
    check(
        [("s", nt("a")), ("a", alt([cat([nt("s"), string("a")]), string("a")]))],
        "s",
        &[("aaa", All(&[r#"[:s [:a [:s [:a [:s [:a "a"]] "a"]] "a"]]"#]))],
    );
}

#[test]
fn ambiguity_and_cycles() {
    check(
        [("s", alt([string("b"), cat([nt("s"), nt("s")]), cat([nt("s"), nt("s"), nt("s")])]))],
        "s",
        &[
            ("b", All(&[r#"[:s "b"]"#])),
            ("bb", All(&[r#"[:s [:s "b"] [:s "b"]]"#])),
            (
                "bbb",
                All(&[
                    r#"[:s [:s "b"] [:s [:s "b"] [:s "b"]]]"#,
                    r#"[:s [:s "b"] [:s "b"] [:s "b"]]"#,
                    r#"[:s [:s [:s "b"] [:s "b"]] [:s "b"]]"#,
                ]),
            ),
            (
                "bbbb",
                All(&[
                    r#"[:s [:s "b"] [:s [:s "b"] [:s [:s "b"] [:s "b"]]]]"#,
                    r#"[:s [:s [:s "b"] [:s "b"]] [:s "b"] [:s "b"]]"#,
                    r#"[:s [:s [:s "b"] [:s [:s "b"] [:s "b"]]] [:s "b"]]"#,
                    r#"[:s [:s "b"] [:s [:s "b"] [:s "b"]] [:s "b"]]"#,
                    r#"[:s [:s "b"] [:s "b"] [:s [:s "b"] [:s "b"]]]"#,
                    r#"[:s [:s [:s "b"] [:s "b"]] [:s [:s "b"] [:s "b"]]]"#,
                    r#"[:s [:s "b"] [:s [:s "b"] [:s "b"] [:s "b"]]]"#,
                    r#"[:s [:s [:s "b"] [:s "b"] [:s "b"]] [:s "b"]]"#,
                    r#"[:s [:s [:s [:s "b"] [:s "b"]] [:s "b"]] [:s "b"]]"#,
                    r#"[:s [:s "b"] [:s [:s [:s "b"] [:s "b"]] [:s "b"]]]"#,
                ]),
            ),
        ],
    );
    check(
        [(
            "s",
            alt([
                cat([string("("), string(")")]),
                cat([string("("), nt("s"), string(")")]),
                cat([nt("s"), nt("s")]),
            ]),
        )],
        "s",
        &[("(()())()", All(&[r#"[:s [:s "(" [:s [:s "(" ")"] [:s "(" ")"]] ")"] [:s "(" ")"]]"#]))],
    );
    check(
        [
            ("s", alt([nt("a"), nt("b")])),
            ("a", alt([cat([string("a"), nt("a"), string("b")]), epsilon()])),
            ("b", alt([cat([string("a"), nt("b"), string("bb")]), epsilon()])),
        ],
        "s",
        &[
            ("aabb", One(r#"[:s [:a "a" [:a "a" [:a] "b"] "b"]]"#)),
            ("aabbb", Fails),
            ("aabbbb", One(r#"[:s [:b "a" [:b "a" [:b] "bb"] "bb"]]"#)),
        ],
    );
    check(
        [
            ("equal", opt(alt([cat([nt("zero"), nt("one")]), cat([nt("one"), nt("zero")])]))),
            ("zero", alt([cat([string("0"), nt("equal")]), cat([nt("equal"), string("0")])])),
            ("one", alt([cat([string("1"), nt("equal")]), cat([nt("equal"), string("1")])])),
        ],
        "equal",
        &[("00110110", Count(448))],
    );
    check(
        [(
            "equal",
            alt([
                cat([string("0"), nt("equal"), string("1")]),
                cat([string("1"), nt("equal"), string("0")]),
                cat([nt("equal"), nt("equal")]),
                epsilon(),
            ]),
        )],
        "equal",
        &[(
            "00110110",
            One(
                r#"[:equal [:equal "0" [:equal [:equal "0" [:equal] "1"] [:equal "1" [:equal] "0"]] "1"] [:equal "1" [:equal] "0"]]"#,
            ),
        )],
    );
    check(
        [("s", alt([string("0"), cat([nt("s"), nt("s")]), epsilon()]))],
        "s",
        &[("0000", One(r#"[:s [:s "0"] [:s [:s "0"] [:s [:s "0"] [:s "0"]]]]"#))],
    );
    check(
        [("s", alt([cat([nt("s"), nt("s")]), epsilon()]))],
        "s",
        &[("0000", Fails), ("", One("[:s]"))],
    );
    check([("s", alt([nt("s"), epsilon()]))], "s", &[("0000", Fails), ("", One("[:s]"))]);
    check([("s", opt(cat([nt("s"), nt("s")])))], "s", &[("0000", Fails), ("", One("[:s]"))]);
    check([("s", cat([opt(nt("s")), nt("s")]))], "s", &[("0000", Fails), ("", Fails)]);
    check([("s", cat([nt("s"), opt(nt("s"))]))], "s", &[("0000", Fails), ("", Fails)]);
}

#[test]
fn optional_and_repeated() {
    check(
        [("s", cat([opt(string("a")), string("b")]))],
        "s",
        &[("b", One(r#"[:s "b"]"#)), ("ab", One(r#"[:s "a" "b"]"#))],
    );
    check(
        [("s", cat([opt(string("a")), opt(string("b"))]))],
        "s",
        &[("ab", One(r#"[:s "a" "b"]"#)), ("b", One(r#"[:s "b"]"#)), ("", One("[:s]"))],
    );
    check([("s", plus(string("a")))], "s", &[("aaaa", One(r#"[:s "a" "a" "a" "a"]"#))]);
    check(
        [("s", cat([plus(string("a")), string("b")]))],
        "s",
        &[("aaaab", All(&[r#"[:s "a" "a" "a" "a" "b"]"#]))],
    );
    check(
        [("s", cat([plus(string("a")), string("a")]))],
        "s",
        &[("aaaa", All(&[r#"[:s "a" "a" "a" "a"]"#]))],
    );
    check(
        [("s", cat([string("a"), plus(alt([string("b"), string("c")]))]))],
        "s",
        &[("abbcbc", One(r#"[:s "a" "b" "b" "c" "b" "c"]"#))],
    );
    check(
        [("s", cat([string("a"), plus(cat([string("b"), string("c")]))]))],
        "s",
        &[("abcbcbc", One(r#"[:s "a" "b" "c" "b" "c" "b" "c"]"#)), ("a", Fails)],
    );
    check(
        [("s", star(string("a")))],
        "s",
        &[("", One("[:s]")), ("aaa", One(r#"[:s "a" "a" "a"]"#))],
    );
    check(
        [("s", cat([star(string("a")), string("b")]))],
        "s",
        &[("b", One(r#"[:s "b"]"#)), ("aab", One(r#"[:s "a" "a" "b"]"#))],
    );
    check(
        [("s", cat([star(string("a")), string("a")]))],
        "s",
        &[("a", One(r#"[:s "a"]"#)), ("aaa", One(r#"[:s "a" "a" "a"]"#))],
    );
    check(
        [("s", cat([string("a"), star(alt([string("b"), string("c")]))]))],
        "s",
        &[("a", One(r#"[:s "a"]"#)), ("abbc", One(r#"[:s "a" "b" "b" "c"]"#))],
    );
    check(
        [("s", cat([string("a"), star(cat([string("b"), string("c")]))]))],
        "s",
        &[("a", One(r#"[:s "a"]"#)), ("abc", One(r#"[:s "a" "b" "c"]"#))],
    );
    check([("s", regex("a[0-9]b+c"))], "s", &[("a4bbbc", One(r#"[:s "a4bbbc"]"#))]);
    check(
        [("s", plus(opt(string("a"))))],
        "s",
        &[("aaaaa", All(&[r#"[:s "a" "a" "a" "a" "a"]"#]))],
    );
    check(
        [
            ("s", alt([nt("a"), nt("b")])),
            ("a", plus(cat([string("a"), string("b")]))),
            ("b", plus(cat([string("a"), string("b")]))),
        ],
        "s",
        &[(
            "ababab",
            All(&[r#"[:s [:b "a" "b" "a" "b" "a" "b"]]"#, r#"[:s [:a "a" "b" "a" "b" "a" "b"]]"#]),
        )],
    );
    check(
        [("s", cat([string("b"), plus(string("a"))]))],
        "s",
        &[("baaaa", One(r#"[:s "b" "a" "a" "a" "a"]"#)), ("b", Fails)],
    );
    check(
        [("s", cat([string("b"), star(string("a"))]))],
        "s",
        &[("baaaa", One(r#"[:s "b" "a" "a" "a" "a"]"#)), ("b", One(r#"[:s "b"]"#))],
    );
    check(
        [("s", cat([star(string("a")), string("b")]))],
        "s",
        &[("b", One(r#"[:s "b"]"#)), ("ab", One(r#"[:s "a" "b"]"#))],
    );
    check(
        [("s", cat([string("a"), star(string("aa"))]))],
        "s",
        &[("aaa", One(r#"[:s "a" "aa"]"#))],
    );
}

#[test]
fn hiding_and_nesting() {
    check([("s", regex("a[0-9](bc)+"))], "s", &[("a2bcbc", One(r#"[:s "a2bcbc"]"#))]);
    check(
        [("s", cat([string("0"), hide(string("1")), string("2")]))],
        "s",
        &[("012", One(r#"[:s "0" "2"]"#)), ("012", One(r#"{:tag :s, :content ("0" "2")}"#))],
    );
    check(
        [("s", nt("aa")), ("aa", hide_tag(alt([epsilon(), cat([string("a"), nt("aa")])])))],
        "s",
        &[
            ("aaa", One(r#"[:s "a" "a" "a"]"#)),
            ("aaa", One(r#"{:tag :s, :content ("a" "a" "a")}"#)),
        ],
    );
    check(
        [("s", alt([cat([string("a"), nt("s"), string("a")]), string("a")]))],
        "s",
        &[("aaa", One(r#"[:s "a" [:s "a"] "a"]"#)), ("aa", Fails)],
    );
    check(
        [("s", hide_tag(alt([cat([string("a"), nt("s"), string("a")]), string("a")])))],
        "s",
        &[("aaa", One(r#"("a" "a" "a")"#)), ("aaa", One(r#"("a" "a" "a")"#))],
    );
    check(
        [("s", hide_tag(alt([cat([string("a"), nt("s"), string("b")]), string("a")])))],
        "s",
        &[("aab", One(r#"("a" "a" "b")"#))],
    );
    check(
        [("s", hide_tag(alt([cat([string("a"), nt("s"), string("a")]), string("b")])))],
        "s",
        &[("aba", One(r#"("a" "b" "a")"#))],
    );
    check(
        [("s", alt([cat([string("a"), nt("s"), opt(string("a"))]), string("a")]))],
        "s",
        &[("aaa", All(&[r#"[:s "a" [:s "a"] "a"]"#, r#"[:s "a" [:s "a" [:s "a"]]]"#]))],
    );
    check(
        [("s", alt([string("a"), cat([string("a"), nt("s"), string("a")])]))],
        "s",
        &[("aaa", All(&[r#"[:s "a" [:s "a"] "a"]"#]))],
    );
}

#[test]
fn lookahead() {
    check(
        [("s", cat([look(string("ab")), nt("ab")])), ("ab", plus(alt([string("a"), string("b")])))],
        "s",
        &[("abbab", One(r#"[:s [:ab "a" "b" "b" "a" "b"]]"#)), ("bbab", Fails)],
    );
    check(
        [("s", cat([nt("ab"), look(epsilon())])), ("ab", plus(alt([string("a"), string("b")])))],
        "s",
        &[("babaab", One(r#"[:s [:ab "b" "a" "b" "a" "a" "b"]]"#))],
    );
    check(
        [("s", cat([nt("ab"), look(string("ab"))])), ("ab", plus(alt([string("a"), string("b")])))],
        "s",
        &[("babaab", Fails)],
    );
    check(
        [("s", cat([neg(string("ab")), nt("ab")])), ("ab", plus(alt([string("a"), string("b")])))],
        "s",
        &[("babaab", One(r#"[:s [:ab "b" "a" "b" "a" "a" "b"]]"#)), ("abbab", Fails)],
    );
    check(
        [("s", cat([nt("ab"), neg(string("ab"))])), ("ab", plus(alt([string("a"), string("b")])))],
        "s",
        &[("abab", One(r#"[:s [:ab "a" "b" "a" "b"]]"#))],
    );
    check(
        [("s", cat([nt("ab"), neg(epsilon())])), ("ab", plus(alt([string("a"), string("b")])))],
        "s",
        &[("ababa", Fails)],
    );
    check(
        [(
            "s",
            cat([
                alt([plus(string("aa")), cat([neg(plus(string("aa"))), plus(string("a"))])]),
                string("b"),
            ]),
        )],
        "s",
        &[("aaaab", All(&[r#"[:s "aa" "aa" "b"]"#])), ("aaaaab", Fails)],
    );
    check([("s", cat([neg(nt("s")), string("0")]))], "s", &[("0", All(&[r#"[:s "0"]"#]))]);
    check([("s", cat([neg(nt("a")), string("0")])), ("a", neg(nt("s")))], "s", &[("0", Fails)]);
    check(
        [("s", cat([neg(nt("a")), string("abc")])), ("a", cat([neg(string("b")), string("c")]))],
        "s",
        &[("abc", All(&[r#"[:s "abc"]"#]))],
    );
    check(
        [("s", cat([neg(nt("a")), string("abc")])), ("a", cat([neg(string("b")), string("a")]))],
        "s",
        &[("abc", Fails)],
    );
}

#[test]
fn ordered_choice() {
    check(
        [("s", ord([plus(string("aa")), plus(string("a"))]))],
        "s",
        &[
            ("aaaa", All(&[r#"[:s "aa" "aa"]"#, r#"[:s "a" "a" "a" "a"]"#])),
            ("aaaaa", All(&[r#"[:s "a" "a" "a" "a" "a"]"#])),
        ],
    );
    check(
        [("s", cat([ord([plus(string("aa")), plus(string("a"))]), string("b")]))],
        "s",
        &[
            ("aaaab", All(&[r#"[:s "aa" "aa" "b"]"#, r#"[:s "a" "a" "a" "a" "b"]"#])),
            ("aaaaab", All(&[r#"[:s "a" "a" "a" "a" "a" "b"]"#])),
        ],
    );
    check(
        [
            (
                "S",
                cat([
                    look(cat([nt("A"), string("c")])),
                    plus(string("a")),
                    nt("B"),
                    neg(ord([string("a"), string("b"), string("c")])),
                ]),
            ),
            ("A", cat([string("a"), opt(nt("A")), string("b")])),
            ("B", hide_tag(cat([string("b"), opt(nt("B")), string("c")]))),
        ],
        "S",
        &[("aaabbbccc", All(&[r#"[:S "a" "a" "a" "b" "b" "b" "c" "c" "c"]"#]))],
    );
}
