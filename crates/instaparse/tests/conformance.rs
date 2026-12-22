//! Compares this crate with the original instaparse.
//!
//! `data/conformance.jsonl` records what instaparse did with many grammars and
//! texts. It is written by the script in `tools/conformance`.
//!
//! Most results have to be identical. The exceptions are marked "known
//! difference" below; they are limited as narrowly as possible.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use instaparse::{
    AutoWhitespace, Expected, Failure, GrammarError, InputFormat, LineColSpan, OutputFormat,
    ParseOptions, Parser, Tree, Unhide,
};
use serde_json::Value;

/// How far to go when checking a set of parses that was cut off at `CUT_OFF`.
const MANY: usize = 50;
const CUT_OFF: usize = 40;

fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value[key].as_str()
}

fn strings(value: &Value) -> Vec<&str> {
    value.as_array().unwrap().iter().map(|v| v.as_str().unwrap()).collect()
}

fn numbers(value: &Value) -> Vec<i64> {
    value.as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
}

fn build(record: &Value) -> Result<Parser, GrammarError> {
    let mut builder = Parser::builder();
    for (key, value) in record["options"].as_object().into_iter().flatten() {
        builder = match (key.as_str(), value) {
            ("input-format", _) if value == "abnf" => builder.input_format(InputFormat::Abnf),
            ("output-format", _) if value == "enlive" => {
                builder.output_format(OutputFormat::Enlive)
            }
            ("start", Value::String(start)) => builder.start(start),
            ("string-ci", Value::Bool(ci)) => builder.string_ci(*ci),
            ("allow-namespaced-nts", Value::Bool(allow)) => builder.allow_namespaced_nts(*allow),
            ("abnf-case-insensitive", Value::Bool(ci)) => builder.abnf_case_insensitive(*ci),
            ("auto-whitespace", Value::String(ws)) => builder.auto_whitespace(match ws.as_str() {
                "standard" => AutoWhitespace::Standard,
                "comma" => AutoWhitespace::Comma,
                grammar => Parser::new(grammar).unwrap().into(),
            }),
            other => panic!("unknown option {other:?}"),
        };
    }
    builder.build(str_of(record, "grammar").unwrap())
}

struct CaseOptions {
    parse: ParseOptions,
    total: bool,
    optimize: bool,
}

fn case_options(case: &Value) -> CaseOptions {
    let mut options = CaseOptions { parse: ParseOptions::new(), total: false, optimize: false };
    for (key, value) in case["options"].as_object().into_iter().flatten() {
        options.parse = match key.as_str() {
            "partial" => options.parse.partial(true),
            "start" => options.parse.start(value.as_str().unwrap()),
            "optimize" => {
                options.optimize = true;
                options.parse.optimize_memory(true)
            }
            "unhide" => options.parse.unhide(match value.as_str().unwrap() {
                "content" => Unhide::Content,
                "tags" => Unhide::Tags,
                "all" => Unhide::All,
                other => panic!("cannot unhide {other}"),
            }),
            "total" => {
                options.total = true;
                options.parse
            }
            other => panic!("unknown option {other}"),
        };
    }
    options
}

/// Known difference: instaparse misplaces parentheses inside hidden expressions,
/// and omits necessary ones around lookahead. `Checker::round_trip` checks ours.
fn without_doubtful_parens(line: &str) -> String {
    let body = line.split_once(" = ").map_or(line, |(_, body)| body);
    if body.contains(['<', '&', '!']) { line.replace(['(', ')'], "") } else { line.to_owned() }
}

/// Known differences: how unbounded repetition looks, simpler notation for
/// `0*x` and `0*1x`, and the escapes in the regular expressions of ABNF's core
/// rules, of which CTL shouldn't match `|`.
fn normalize_printed(line: &str) -> String {
    let line = line
        .replace("{0,1}", "?")
        .replace("{0,Infinity}", "*")
        .replace(",Infinity}", ",}")
        .replace(r"\x{00}-\x{FF}", r"\x00-\xFF")
        .replace(r"\u00", r"\x")
        .replace(r"\x1F|\x7F", r"\x1F\x7F");
    without_doubtful_parens(&line)
}

/// The start rule and all rules; the order of the others is undefined.
fn printed_rules(grammar: &str) -> (String, BTreeSet<String>) {
    let mut lines = grammar.lines().map(normalize_printed);
    let first = lines.next().unwrap();
    (first, lines.collect())
}

struct Checker<'a> {
    record: &'a Value,
    problems: Vec<String>,
}

impl Checker<'_> {
    fn check(&mut self, ok: bool, message: impl FnOnce() -> String) {
        if !ok {
            self.problems.push(message());
        }
    }

    fn has_trait(&self, name: &str) -> bool {
        strings(&self.record["traits"]).contains(&name)
    }

    fn grammar(&mut self) {
        let parser = match (build(self.record), str_of(self.record, "error")) {
            (Ok(parser), None) => parser,
            (Err(GrammarError::Syntax(failure)), Some("syntax")) => {
                let position = numbers(&self.record["position"]);
                let actual = [failure.line() as i64, failure.column() as i64];
                return self.check(position == actual, || {
                    format!("syntax error at {position:?}, but here at {actual:?}")
                });
            }
            (Err(GrammarError::UndefinedRule(_)), Some("undefined")) => return,
            (actual, expected) => {
                return self
                    .problems
                    .push(format!("grammar error {expected:?}, but here {:?}", actual.err()));
            }
        };

        let expected = str_of(self.record, "printed").unwrap();
        let actual = parser.to_string();
        self.check(printed_rules(expected) == printed_rules(&actual), || {
            format!("printed as\n{expected}\nbut here as\n{actual}")
        });
        self.round_trip(&parser);
        for case in self.record["cases"].as_array().unwrap() {
            let before = self.problems.len();
            self.case(&parser, case);
            for problem in &mut self.problems[before..] {
                *problem = format!("{} {}: {problem}", case["text"], case["options"]);
            }
        }
    }

    /// Checks that a printed grammar can be read again, and still means the
    /// same. The grammars can differ, as nested sequences and choices are flattened.
    fn round_trip(&mut self, parser: &Parser) {
        let options = &self.record["options"];
        if ["input-format", "string-ci"].iter().any(|key| !options[key].is_null()) {
            return;
        }
        let printed = parser.to_string();
        let again = Parser::builder().allow_namespaced_nts(true).build(&printed);
        let Ok(again) = again else {
            return self.problems.push(format!("cannot read what was printed:\n{printed}"));
        };
        for case in self.record["cases"].as_array().unwrap() {
            let (text, options) = (str_of(case, "text").unwrap(), case_options(case).parse);
            let result = |parser: &Parser| parser.parse_with(text, &options).map_err(|f| f.index());
            let (before, after) = (result(parser), result(&again));
            self.check(before.as_ref().err() == after.as_ref().err(), || {
                format!("{text:?} {options:?}: {before:?}, but {after:?} for\n{printed}")
            });
        }
    }

    fn case(&mut self, parser: &Parser, case: &Value) {
        let text = str_of(case, "text").unwrap();
        let options = case_options(case);
        // If the set was cut off earlier, that's because finding more is hard.
        let limit = case["more"].as_u64().map_or(
            case["trees"].as_array().map_or(0, Vec::len) + 5,
            |count| match count as usize {
                CUT_OFF => MANY,
                count => count,
            },
        );
        let (trees, failure): (Vec<Tree>, _) = if options.total {
            let parses = parser.parses_total_with(text, &options.parse);
            let failure = parses.failure().cloned();
            (parses.take(limit).collect(), failure)
        } else {
            match parser.parses_with(text, &options.parse) {
                Ok(parses) => (parses.take(limit).collect(), None),
                Err(failure) => (Vec::new(), Some(failure)),
            }
        };
        if options.total {
            let tree = parser.parse_total_with(text, &options.parse);
            self.check(trees.first() == Some(&tree), || "parse_total isn't the first".into());
            self.check(trees.iter().all(|t| t.failure() == failure.as_ref()), || {
                "trees have the wrong failure".into()
            });
        } else {
            let tree = parser.parse_with(text, &options.parse);
            self.check(options.optimize || tree.as_ref().ok() == trees.first(), || {
                "parse isn't the first".into()
            });
            self.check(tree.as_ref().err() == failure.as_ref(), || "failures differ".into());
        }

        // Known difference: instaparse doesn't look for empty repetitions at
        // the end of the text, so we may find more. With negation, there is no
        // telling what that leads to.
        let lenient = self.has_trait("empty-rep");
        if lenient && self.has_trait("neg") {
            return;
        }
        let same_failure = self.failure(case, failure.as_ref(), text);
        if case["trees"].is_null() {
            return self
                .check(trees.is_empty() || lenient, || format!("no parse, but here {trees:?}"));
        }
        // Failure nodes go where the failure is.
        if options.total && !same_failure {
            return;
        }
        let expected = strings(&case["trees"]);
        let actual: Vec<_> = trees.iter().map(Tree::to_string).collect();
        let actual_refs: Vec<_> = actual.iter().map(String::as_str).collect();
        let same = if let Some(count) = case["more"].as_u64() {
            // If the real set is larger than what we looked at, there's no
            // telling which parses come first.
            let all_seen = actual.len() < limit;
            actual.len() >= count as usize && (!all_seen || is_subset(&expected, &actual_refs))
        } else if lenient {
            is_subset(&expected, &actual_refs)
        } else if let Some(complete) = case.get("complete") {
            // Known difference: instaparse stopped before it had found all
            // parses. So may we, but not necessarily at the same point. There
            // is no complete list if it's too long or infinite.
            match complete {
                Value::Null => is_subset(&expected, &actual_refs),
                complete => is_subset(&actual_refs, &strings(complete)),
            }
        } else if self.record["ordered"] == true {
            expected == actual_refs
        } else {
            sorted(expected.clone()) == sorted(actual_refs)
        };
        self.check(same, || format!("parses {expected:#?}, but here {actual:#?}"));
        self.positions(case, trees.iter().filter(|t| t.to_string() == expected[0]), text);
        if options.optimize && !options.total {
            match parser.parse_with(text, &options.parse) {
                Ok(tree) => self.optimized(case, &tree, &actual),
                Err(failure) => self.problems.push(format!("only fails if optimized: {failure}")),
            }
        }
    }

    /// Checks the memory-saving strategy against what instaparse did.
    fn optimized(&mut self, case: &Value, tree: &Tree, actual: &[String]) {
        let used = tree.used_memory_optimization();
        let tree = tree.to_string();
        self.check(!case["more"].is_null() || actual.contains(&tree), || {
            format!("the optimized tree is not a parse: {tree}")
        });
        match &case["optimized"] {
            // Known difference: instaparse guesses where hidden and compound
            // chunks end, and may even return trees that are wrong.
            Value::String(s) if s == "guessed" => {}
            Value::String(expected) => {
                self.check(used, || "memory optimization isn't used".into());
                // The choice between several parses depends on Clojure's hash order.
                let ambiguous = actual.len() > 1;
                self.check(*expected == tree || ambiguous, || {
                    format!("optimized {expected}, but here {tree}")
                });
            }
            other => self.check(!used, || format!("memory optimization is used, not {other}")),
        }
    }

    /// Compares failures. Returns whether failure nodes should be the same too.
    fn failure(&mut self, case: &Value, actual: Option<&Failure>, text: &str) -> bool {
        let expected = &case["failure"];
        let lenient = self.has_trait("empty-rep");
        let actual = match (expected.is_null(), actual) {
            (true, None) => return true,
            (false, Some(actual)) => actual,
            (_, actual) => {
                self.check(lenient && actual.is_none(), || {
                    format!("failure {expected}, but here {actual:?}")
                });
                return false;
            }
        };
        let position = [&expected["index"], &expected["line"], &expected["column"]]
            .map(|v| v.as_u64().unwrap() as usize);
        let here = [actual.index(), actual.line(), actual.column()];
        // Known difference: instaparse doesn't look for missing repetitions at
        // the end of the text, and reports an earlier failure or fewer reasons.
        let at_end = (lenient || self.has_trait("min-rep")) && actual.index() == text.len();
        if at_end && position[0] < here[0] {
            return false;
        }
        // Known difference: instaparse doesn't mention the end of the text
        // where it must follow after zero repetitions.
        let zero_repetitions = self.has_trait("zero-rep")
            && actual.reasons().iter().any(|r| r.expected == Expected::EndOfString);
        if zero_repetitions && position[0] < here[0] {
            return false;
        }
        self.check(position == here, || format!("failure at {position:?}, but here at {here:?}"));
        // Known difference: instaparse has `nil` for an empty last line.
        self.check(str_of(expected, "text").unwrap_or_default() == actual.text(), || {
            format!("failure in {}, but here in {:?}", expected["text"], actual.text())
        });

        let expected = strings(&expected["expected"]);
        // Known difference: instaparse sometimes prints `nil` instead of
        // saying what was negated.
        let has_nil = expected.contains(&"nil");
        let expected: BTreeSet<_> =
            expected.into_iter().filter(|&r| r != "nil").map(normalize_reason).collect();
        let mut reasons: BTreeSet<_> =
            actual.reasons().iter().map(|r| normalize_reason(&r.to_string())).collect();
        if zero_repetitions && !expected.contains("end-of-string") {
            reasons.remove("end-of-string");
        }
        if has_nil {
            reasons.retain(|r| !r.starts_with("NOT ") || expected.contains(r));
        }
        if at_end && expected.is_subset(&reasons) {
            return false;
        }
        self.check(expected == reasons, || format!("expects {expected:?}, but here {reasons:?}"));
        !lenient && !zero_repetitions
    }

    /// Checks the positions in a tree, or in one of several equal trees with
    /// different end positions. They aren't recorded where equal trees could
    /// have different positions inside, as it's arbitrary which one is found.
    fn positions<'t>(&mut self, case: &Value, trees: impl Iterator<Item = &'t Tree>, text: &str) {
        let trees: Vec<_> = trees.collect();
        let found: Vec<_> = trees.iter().map(|tree| spans(tree)).collect();
        if found.is_empty() || case["spans"].is_null() {
            return;
        }
        let expected = numbers(&case["spans"]);
        let same = found.iter().position(|spans| *spans == expected);
        self.check(same.is_some(), || format!("spans {expected:?}, but here {found:?}"));
        if let (Some(i), false) = (same, case["line-cols"].is_null()) {
            let expected = numbers(&case["line-cols"]);
            let actual = line_cols(&trees[i].clone().with_line_col(text));
            self.check(expected == actual, || format!("lines {expected:?}, but here {actual:?}"));
        }
    }
}

fn spans(tree: &Tree) -> Vec<i64> {
    std::iter::once(Some(tree.span()))
        .chain(tree.descendants().map(|e| e.span()))
        .flat_map(|span| span.map_or([-1, -1], |s| [s.start as i64, s.end as i64]))
        .collect()
}

fn line_cols(tree: &Tree) -> Vec<i64> {
    std::iter::once(tree.line_col())
        .chain(tree.descendants().map(|e| e.line_col()))
        .flat_map(|lc| {
            lc.map_or([-1; 4], |LineColSpan { start, end }| {
                [start.line, start.column, end.line, end.column].map(|n| n as i64)
            })
        })
        .collect()
}

fn normalize_reason(reason: &str) -> String {
    // See `without_doubtful_parens`.
    match reason.strip_prefix("NOT ") {
        Some(_) => normalize_printed(reason),
        None if reason == ":end-of-string" => "end-of-string".into(),
        // Known difference: instaparse forgets to say that the end of the text
        // must follow a character range, unless it goes beyond U+FFFF.
        None if reason.starts_with('%') => reason.replace(" (followed by end-of-string)", ""),
        None => normalize_printed(reason),
    }
}

fn sorted<T: Ord>(mut items: Vec<T>) -> Vec<T> {
    items.sort_unstable();
    items
}

/// Whether `big` has all of `small`, taking repeated items into account.
fn is_subset(small: &[&str], big: &[&str]) -> bool {
    let count = |items: &[&str], item| items.iter().filter(|&&i| i == item).count();
    small.iter().all(|item| count(small, *item) <= count(big, *item))
}

#[test]
fn same_as_instaparse() {
    let path = std::env::var("CONFORMANCE_FILE").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/conformance.jsonl").into()
    });
    let records: Vec<Value> = std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let next = AtomicUsize::new(0);
    let failures = Mutex::new(BTreeMap::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(4, usize::from) {
            scope.spawn(|| {
                loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(record) = records.get(i) else { break };
                    let mut checker = Checker { record, problems: Vec::new() };
                    checker.grammar();
                    if !checker.problems.is_empty() {
                        failures.lock().unwrap().insert(i, checker.problems);
                    }
                }
            });
        }
    });

    let failures = failures.into_inner().unwrap();
    for (&i, problems) in &failures {
        let (grammar, options) = (&records[i]["grammar"], &records[i]["options"]);
        println!("--- line {}: {options}\n{}", i + 1, grammar.as_str().unwrap());
        for problem in problems {
            println!("* {problem}");
        }
    }
    assert!(failures.is_empty(), "{} of {} grammars differ", failures.len(), records.len());
}
