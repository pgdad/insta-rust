//! The grammar of ABNF grammars, itself written in EBNF.

use std::sync::LazyLock;

use indexmap::map::Entry;
use smol_str::SmolStr;

use crate::cfg::{ParsedGrammar, unquote_regex};
use crate::combinators::*;
use crate::grammar::{Grammar, GrammarError};
use crate::parser::{ParseOptions, Parser};
use crate::tree::{Element, Node};

static ABNF: LazyLock<Parser> = LazyLock::new(|| {
    Parser::new(
        r##"
<rulelist> = <opt-whitespace> (rule | hide-tag-rule)+;
rule = rulename <defined-as> alternation <opt-whitespace>;
hide-tag-rule = <'<' opt-whitespace> rulename <opt-whitespace '>'> <defined-as> alternation <opt-whitespace>;
rulename = #'[a-zA-Z][-a-zA-Z0-9]*';
defined-as = <opt-whitespace> ('=' | '=/') <opt-whitespace>;
alternation = concatenation (<opt-whitespace '/' opt-whitespace> concatenation)*;
concatenation = repetition (<whitespace> repetition)*;
repetition = [repeat] <opt-whitespace> element;
repeat = NUM | (NUM? '*' NUM?);
<element> = rulename | group | hide | option | char-val | num-val | look | neg | regexp;
look = <'&' opt-whitespace> element;
neg = <'!' opt-whitespace> element;
<group> = <'(' opt-whitespace> alternation <opt-whitespace ')'>;
option = <'[' opt-whitespace> alternation <opt-whitespace ']'>;
hide = <'<' opt-whitespace> alternation <opt-whitespace '>'>;
char-val = <'\u0022'> #'[\u0020-\u0021\u0023-\u007E]*' <'\u0022'>  (* double-quoted strings *)
         | <'\u0027'> #'[\u0020-\u0026\u0028-\u007E]*' <'\u0027'>; (* single-quoted strings *)
<num-val> = <'%'> (bin-val | dec-val | hex-val);
bin-val = <'b'> #'[01]+' [ (<'.'> #'[01]+')+ | ('-' #'[01]+') ];
dec-val = <'d'> #'[0-9]+' [ (<'.'> #'[0-9]+')+ | ('-' #'[0-9]+') ];
hex-val = <'x'> #'[0-9a-fA-F]+' [ (<'.'> #'[0-9a-fA-F]+')+ | ('-' #'[0-9a-fA-F]+') ];
NUM = #'[0-9]+';
opt-whitespace = #'\s*(?:;.*?(?:\u000D?\u000A\s*|$))*';
whitespace = #'\s+(?:;.*?\u000D?\u000A\s*)*';
regexp = #"#'[^'\\]*(?:\\.[^'\\]*)*'" | #"#\"[^\"\\]*(?:\\.[^\"\\]*)*\"";
"##,
    )
    .expect("the ABNF grammar is valid")
});

/// The core rules of RFC 5234, available in every ABNF grammar.
static CORE: LazyLock<Grammar> = LazyLock::new(|| {
    let wsp = || alt([string(" "), string("\t")]);
    Grammar::from_iter([
        ("ALPHA", regex("[a-zA-Z]")),
        ("BIT", regex("[01]")),
        ("CHAR", regex(r"[\x01-\x7F]")),
        ("CR", string("\r")),
        ("CRLF", string("\r\n")),
        ("CTL", regex(r"[\x00-\x1F\x7F]")),
        ("DIGIT", regex("[0-9]")),
        ("DQUOTE", string("\"")),
        ("HEXDIG", regex("[0-9a-fA-F]")),
        ("HTAB", string("\t")),
        ("LF", string("\n")),
        ("LWSP", alt([wsp(), star(cat([string("\r\n"), wsp()]))])),
        ("OCTET", regex(r"[\x{00}-\x{FF}]")),
        ("SP", string(" ")),
        ("VCHAR", regex(r"[\x21-\x7E]")),
        ("WSP", wsp()),
    ])
});

#[derive(Clone, Copy)]
struct Reader {
    string_ci: bool,
    /// Convert rule names to upper case.
    upper_case: bool,
}

fn parse_spec(spec: &str, start: &str) -> Result<Vec<Node>, GrammarError> {
    ABNF.parse_with(spec, &ParseOptions::new().start(start))
        .map(|tree| tree.nodes().to_vec())
        .map_err(|failure| GrammarError::Syntax(Box::new(failure)))
}

pub(crate) fn parse_grammar(
    spec: &str,
    string_ci: bool,
    upper_case: bool,
) -> Result<ParsedGrammar, GrammarError> {
    let reader = Reader { string_ci, upper_case };
    let mut rules = Grammar::new();
    for rule in parse_spec(spec, "rulelist")?.iter().filter_map(Node::as_element) {
        let (name, body) = reader.rule(rule)?;
        // Several definitions of a rule (usually written with `=/`) add up.
        match rules.rules.entry(name) {
            Entry::Occupied(mut earlier) => {
                let first = std::mem::replace(earlier.get_mut(), epsilon());
                earlier.insert(either(first, body));
            }
            Entry::Vacant(entry) => {
                entry.insert(body);
            }
        }
    }
    let start = rules.rules.first().expect("there is at least one rule").0.clone();

    let mut used_core_rules = Vec::new();
    for (_, rule) in rules.iter() {
        rule.for_each_nt(&mut |name| {
            if !rules.contains(name)
                && let Some(core) = CORE.get(name)
            {
                used_core_rules.push((name.clone(), core.clone()));
            }
        });
    }
    rules.extend(used_core_rules);
    Ok(ParsedGrammar { rules, start })
}

/// Reads the right-hand side of a rule in ABNF notation, such as `1*"a" / B`.
///
/// As usual in ABNF, strings are case-insensitive. Use
/// [`Combinator::with_string_ci`] to change that.
///
/// This returns a single expression, so references to core rules such as
/// `DIGIT` remain references. The grammar it becomes part of has to define
/// them; [`abnf_rules`] adds those that its rules use.
///
/// # Errors
///
/// Fails if `spec` is malformed.
pub fn abnf(spec: &str) -> Result<Combinator, GrammarError> {
    let nodes = parse_spec(spec, "alternation")?;
    let element = nodes[0].as_element().expect("the start rule is visible");
    Reader { string_ci: true, upper_case: false }.build(element)
}

/// Reads a series of rules in ABNF notation, for combining with other rules.
///
/// The core rules of ABNF, such as `ALPHA`, are included if they are used.
///
/// # Errors
///
/// Fails if `spec` is malformed. References to rules that aren't in `spec` are
/// fine here; they are checked when building a [`Parser`].
pub fn abnf_rules(spec: &str) -> Result<Grammar, GrammarError> {
    Ok(parse_grammar(spec, true, false)?.rules)
}

/// Unordered choice between two versions of a rule. If either has a hidden
/// tag, so does the result.
fn either(mut a: Combinator, mut b: Combinator) -> Combinator {
    let hidden = std::mem::take(&mut a.hide_tag) | std::mem::take(&mut b.hide_tag);
    let both = alt([a, b]);
    if hidden { hide_tag(both) } else { both }
}

impl Reader {
    fn name(self, element: &Element) -> SmolStr {
        let name = element.text();
        if self.upper_case { name.to_uppercase().into() } else { name.into() }
    }

    fn rule(self, rule: &Element) -> Result<(SmolStr, Combinator), GrammarError> {
        let mut parts = rule.elements();
        let (Some(name), Some(body)) = (parts.next(), parts.next()) else {
            unreachable!("rules have two sides")
        };
        let body = self.build(body)?;
        let body = if rule.tag() == "hide-tag-rule" { hide_tag(body) } else { body };
        Ok((self.name(name), body))
    }

    /// Converts part of a grammar's parse tree into a combinator.
    fn build(self, element: &Element) -> Result<Combinator, GrammarError> {
        let children = || element.elements().map(|e| self.build(e)).collect::<Result<Vec<_>, _>>();
        let child = || self.build(element.elements().next().expect("this node has a child"));
        Ok(match element.tag() {
            "rulename" => nt(self.name(element)),
            "alternation" => alt(children()?),
            "concatenation" => cat(children()?),
            "look" => look(child()?),
            "neg" => neg(child()?),
            "option" => opt(child()?),
            "hide" => hide(child()?),
            "repetition" => match element.child("repeat") {
                None => child()?,
                Some(count) => {
                    let inner = element.elements().last().expect("something is repeated");
                    repeat(count, self.build(inner)?)?
                }
            },
            "char-val" if self.string_ci => string_ci(element.text()),
            "char-val" => string(element.text()),
            "regexp" => raw_regex(unquote_regex(&element.text())),
            "bin-val" => characters(element, 2)?,
            "dec-val" => characters(element, 10)?,
            "hex-val" => characters(element, 16)?,
            tag => unreachable!("unexpected {tag} in a grammar"),
        })
    }
}

fn number(digits: &str, radix: u32) -> Result<u32, GrammarError> {
    u32::from_str_radix(digits, radix)
        .map_err(|error| GrammarError::InvalidNumber(format!("{digits}: {error}")))
}

/// Applies a repetition count: `3`, `3*`, `*3`, `2*3` or `*`.
fn repeat(count: &Element, inner: Combinator) -> Result<Combinator, GrammarError> {
    let text = count.text();
    let bound = |s: &str| if s.is_empty() { Ok(None) } else { number(s, 10).map(Some) };
    let (min, max) = match text.split_once('*') {
        None => (bound(&text)?, bound(&text)?),
        Some((min, max)) => (bound(min)?, bound(max)?),
    };
    Ok(match (min.unwrap_or(0), max) {
        (0, None) => star(inner),
        (1, None) => plus(inner),
        (0, Some(1)) => opt(inner),
        (min, Some(max)) if min > max => {
            return Err(GrammarError::InvalidNumber(format!("{text}: minimum exceeds maximum")));
        }
        (min, max) => rep(min, max, inner),
    })
}

/// Builds the combinator for `%x41.42` or `%x41-5A`.
fn characters(element: &Element, radix: u32) -> Result<Combinator, GrammarError> {
    let code = |text: &str| match number(text, radix)? {
        code if code <= u32::from(char::MAX) => Ok(code),
        _ => Err(GrammarError::InvalidNumber(format!("{text}: not a Unicode code point"))),
    };
    let texts: Vec<_> = element.children().iter().filter_map(Node::as_text).collect();
    if let [lo, "-", hi] = texts[..] {
        let (min, max) = (code(lo)?, code(hi)?);
        if min > max {
            return Err(GrammarError::InvalidNumber(format!("{lo}-{hi}: minimum exceeds maximum")));
        }
        return Ok(char_range(min, max));
    }
    let chars = texts.into_iter().map(|text| code(text).map(|c| char_range(c, c)));
    Ok(cat(chars.collect::<Result<Vec<_>, _>>()?))
}
