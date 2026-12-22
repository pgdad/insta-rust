//! The grammar of EBNF grammars, parsed by the engine itself.

use std::sync::LazyLock;

use smol_str::SmolStr;

use crate::combinators::{self as c, *};
use crate::grammar::{Grammar, GrammarError};
use crate::parser::{ParseOptions, Parser};
use crate::tree::{Element, Tree};

/// A grammar read from text, along with the name of its first rule.
pub(crate) struct ParsedGrammar {
    pub rules: Grammar,
    pub start: SmolStr,
}

const COMMENT_TEXT: &str = r"(?s)(?:(?!(?:\(\*|\*\))).)*";
const NAME: &str = r##"[^, \r\t\n<>(){}\[\]+*?:=|'"#&!;./]+"##;
const NAMESPACED_NAME: &str =
    r##"[^, \r\t\n<>(){}\[\]+*?:=|'"#&!;/.][^, \r\t\n<>(){}\[\]+*?:=|'"#&!;]*"##;

static CFG: LazyLock<Parser> = LazyLock::new(|| meta_grammar(NAME));
static NAMESPACED_CFG: LazyLock<Parser> = LazyLock::new(|| meta_grammar(NAMESPACED_NAME));

fn meta_grammar(name: &str) -> Parser {
    let ws = || hide(nt("opt-whitespace"));
    let hidden = |s: &str| hide(string(s));
    // Something enclosed in brackets, with optional whitespace inside.
    let between =
        |open, what: &str, close| cat([hidden(open), ws(), nt(what), ws(), hidden(close)]);
    let prefixed = |prefix| cat([hidden(prefix), ws(), nt("factor")]);
    let suffixed = |suffix| cat([nt("factor"), ws(), hidden(suffix)]);
    let choices = |separator| cat([ws(), hidden(separator), ws(), nt("cat")]);

    let grammar = Grammar::from_iter([
        ("rules", hide_tag(cat([ws(), plus(nt("rule"))]))),
        ("comment", cat([string("(*"), nt("inside-comment"), string("*)")])),
        (
            "inside-comment",
            cat([regex(COMMENT_TEXT), star(cat([nt("comment"), regex(COMMENT_TEXT)]))]),
        ),
        ("opt-whitespace", cat([regex(r"[,\s]*"), star(cat([nt("comment"), regex(r"[,\s]*")]))])),
        ("rule-separator", alt([":", ":=", "::=", "="].map(string))),
        (
            "rule",
            cat([
                alt([nt("nt"), nt("hide-nt")]),
                ws(),
                hide(nt("rule-separator")),
                ws(),
                nt("alt-or-ord"),
                hide(alt([
                    nt("opt-whitespace"),
                    cat([
                        nt("opt-whitespace"),
                        alt([string(";"), string(".")]),
                        nt("opt-whitespace"),
                    ]),
                ])),
            ]),
        ),
        ("nt", cat([neg(nt("epsilon")), regex(name)])),
        ("hide-nt", between("<", "nt", ">")),
        ("alt-or-ord", hide_tag(alt([nt("alt"), nt("ord")]))),
        ("alt", cat([nt("cat"), star(choices("|"))])),
        ("ord", cat([nt("cat"), plus(choices("/"))])),
        ("paren", between("(", "alt-or-ord", ")")),
        ("hide", between("<", "alt-or-ord", ">")),
        ("cat", plus(cat([ws(), alt([nt("factor"), nt("look"), nt("neg")]), ws()]))),
        ("string", alt([regex(r"'[^'\\]*(?:\\.[^'\\]*)*'"), regex(r#""[^"\\]*(?:\\.[^"\\]*)*""#)])),
        (
            "regexp",
            alt([regex(r"#'[^'\\]*(?:\\.[^'\\]*)*'"), regex(r##"#"[^"\\]*(?:\\.[^"\\]*)*""##)]),
        ),
        ("opt", alt([between("[", "alt-or-ord", "]"), suffixed("?")])),
        ("star", alt([between("{", "alt-or-ord", "}"), suffixed("*")])),
        ("plus", suffixed("+")),
        ("look", prefixed("&")),
        ("neg", prefixed("!")),
        ("epsilon", alt(["Epsilon", "epsilon", "EPSILON", "eps", "ε"].map(string))),
        (
            "factor",
            hide_tag(alt([
                "nt", "string", "regexp", "opt", "star", "plus", "paren", "hide", "epsilon",
            ]
            .map(nt))),
        ),
    ]);
    Parser::from_grammar(grammar, "rules").expect("the meta grammar is valid")
}

fn parse_spec(parser: &Parser, spec: &str, start: &str) -> Result<Tree, GrammarError> {
    let options = ParseOptions::new().start(start);
    parser.parse_with(spec, &options).map_err(|failure| GrammarError::Syntax(Box::new(failure)))
}

pub(crate) fn parse_grammar(
    spec: &str,
    string_ci: bool,
    namespaced: bool,
) -> Result<ParsedGrammar, GrammarError> {
    let parser = if namespaced { &NAMESPACED_CFG } else { &CFG };
    let tree = parse_spec(parser, spec, "rules")?;
    let rules = tree
        .nodes()
        .iter()
        .filter_map(|node| node.as_element())
        .map(|rule| build_rule(rule, string_ci))
        .collect::<Result<Vec<_>, _>>()?;
    let start = rules[0].0.clone();
    Ok(ParsedGrammar { rules: rules.into_iter().collect(), start })
}

/// Reads the right-hand side of a rule in EBNF notation, such as `'a'+ | B`.
///
/// # Errors
///
/// Fails if `spec` is malformed.
pub fn ebnf(spec: &str) -> Result<Combinator, GrammarError> {
    let tree = parse_spec(&CFG, spec, "alt-or-ord")?;
    build(only_child(tree.nodes()), false)
}

/// Reads a series of rules in EBNF notation, for combining with other rules.
///
/// # Errors
///
/// Fails if `spec` is malformed. References to rules that aren't in `spec` are
/// fine here; they are checked when building a [`Parser`].
pub fn ebnf_rules(spec: &str) -> Result<Grammar, GrammarError> {
    Ok(parse_grammar(spec, false, false)?.rules)
}

fn only_child(nodes: &[crate::Node]) -> &Element {
    nodes.iter().find_map(|node| node.as_element()).expect("the meta grammar guarantees a child")
}

fn build_rule(rule: &Element, ci: bool) -> Result<(SmolStr, Combinator), GrammarError> {
    let mut parts = rule.elements();
    let (Some(name), Some(body)) = (parts.next(), parts.next()) else {
        unreachable!("rules have two sides")
    };
    let body = build(body, ci)?;
    let body = if name.tag() == "hide-nt" { hide_tag(body) } else { body };
    Ok((name.text().into(), body))
}

/// Converts part of a grammar's parse tree into a combinator.
fn build(element: &Element, ci: bool) -> Result<Combinator, GrammarError> {
    let child = || build(only_child(element.children()), ci);
    let children = || element.elements().map(|e| build(e, ci)).collect::<Result<Vec<_>, _>>();
    Ok(match element.tag() {
        "nt" => nt(element.text()),
        "alt" => alt(children()?),
        "ord" => c::ord(children()?),
        "cat" => cat(children()?),
        "paren" => child()?,
        "hide" => hide(child()?),
        "opt" => opt(child()?),
        "star" => star(child()?),
        "plus" => plus(child()?),
        "look" => look(child()?),
        "neg" => neg(child()?),
        "epsilon" => epsilon(),
        "string" => {
            let s = unescape_string(&element.text())?;
            if ci { string_ci(s) } else { string(s) }
        }
        "regexp" => raw_regex(unquote_regex(&element.text())),
        tag => unreachable!("unexpected {tag} in a grammar"),
    })
}

/// Removes the quotes from a string literal and resolves its escape sequences.
fn unescape_string(quoted: &str) -> Result<String, GrammarError> {
    let error = |message: String| GrammarError::InvalidString(format!("{message} in {quoted}"));
    let mut chars = quoted[1..quoted.len() - 1].chars();
    let mut result = String::new();
    let mut utf16 = Vec::new();
    loop {
        let c = chars.next();
        let escaped = if c == Some('\\') { chars.next() } else { None };
        if escaped == Some('u') {
            // Collect consecutive escapes, as some come in surrogate pairs.
            let digits: String = chars.by_ref().take(4).collect();
            let unit = u16::from_str_radix(&digits, 16)
                .ok()
                .filter(|_| digits.len() == 4 && !digits.starts_with('+'))
                .ok_or_else(|| error(format!("invalid unicode escape \\u{digits}")))?;
            utf16.push(unit);
            continue;
        }
        if !utf16.is_empty() {
            let text = String::from_utf16(&utf16);
            result.push_str(&text.map_err(|_| error("unpaired surrogate".into()))?);
            utf16.clear();
        }
        let Some(c) = c else { return Ok(result) };
        result.push(match escaped {
            None => c,
            Some('t') => '\t',
            Some('r') => '\r',
            Some('n') => '\n',
            Some('b') => '\u{8}',
            Some('f') => '\u{c}',
            Some(c @ ('\\' | '"' | '\'')) => c,
            Some(digit @ '0'..='7') => {
                let mut code = digit.to_digit(8).unwrap_or(0);
                for _ in 0..2 {
                    let Some(d) = chars.clone().next().and_then(|c| c.to_digit(8)) else { break };
                    chars.next();
                    code = code * 8 + d;
                }
                if code > 0o377 {
                    return Err(error("octal escape out of range".into()));
                }
                char::from_u32(code).unwrap_or_default()
            }
            Some(c) => return Err(error(format!("unsupported escape character \\{c}"))),
        });
    }
}

/// Removes the delimiters from a regular expression literal.
pub(crate) fn unquote_regex(quoted: &str) -> String {
    // The quotes need no escaping without the delimiters; all else is up to
    // the regex engine.
    let mut result = String::new();
    let mut chars = quoted[2..quoted.len() - 1].chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match chars.next() {
            Some(quote @ ('\'' | '"')) => result.push(quote),
            Some(other) => result.extend([c, other]),
            None => result.push(c),
        }
    }
    result
}
