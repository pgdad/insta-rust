//! A JSON parser that produces a Rust enum.
//!
//! Shows a grammar taken almost verbatim from a specification, and a
//! [`Transform`] whose functions build a data type of your own.
//!
//! ```text
//! cargo run --example json              # a sample document
//! cargo run --example json -- file.json # a file
//! ```

use std::fmt;
use std::sync::LazyLock;

use instaparse::{BoxError, Parser, Transform};

#[derive(Clone, Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// Whitespace is written out here, as in RFC 8259: `ws` follows each token.
///
/// Whole tokens are matched by regular expressions, which is faster than
/// assembling them from characters, and gives a tidier tree.
const GRAMMAR: &str = r#"
    <json>  = <ws> value
    <value> = (object | array | string | number | true | false | null) <ws>
    object  = <'{'> <ws> [member (comma member)*] <'}'>
    array   = <'['> <ws> [value (comma value)*] <']'>
    <member> = string <ws> <':'> <ws> value
    <comma>  = <','> <ws>
    string  = <'"'> #'(?:[^"\\\x00-\x1f]|\\(?:["\\/bfnrt]|u[0-9a-fA-F]{4}))*' <'"'>
    number  = #'-?(?:0|[1-9][0-9]*)(?:\.[0-9]+)?(?:[eE][-+]?[0-9]+)?'
    true    = <'true'>
    false   = <'false'>
    null    = <'null'>
    ws      = #'[ \t\r\n]*'
"#;

static PARSER: LazyLock<Parser> =
    LazyLock::new(|| Parser::new(GRAMMAR).expect("the grammar is valid"));

fn to_json() -> Transform<'static, Json> {
    Transform::new()
        .on("null", |_| Ok(Json::Null))
        .on("true", |_| Ok(Json::Bool(true)))
        .on("false", |_| Ok(Json::Bool(false)))
        .on("number", |args| Ok(Json::Number(args.text().parse()?)))
        .on("string", |args| Ok(Json::String(unescape(&args.text())?)))
        .on("array", |args| Ok(Json::Array(args.into_data()?)))
        .on("object", |args| {
            // `member` has a hidden tag, so keys and values simply alternate.
            let mut members = Vec::new();
            let mut children = args.into_data()?.into_iter();
            while let (Some(key), Some(value)) = (children.next(), children.next()) {
                let Json::String(key) = key else { unreachable!("the grammar says so") };
                members.push((key, value));
            }
            Ok(Json::Object(members))
        })
}

fn unescape(raw: &str) -> Result<String, BoxError> {
    let mut result = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(at) = rest.find('\\') {
        result.push_str(&rest[..at]);
        let escape = rest.as_bytes()[at + 1];
        rest = &rest[at + 2..];
        result.push(match escape {
            b'b' => '\u{8}',
            b'f' => '\u{c}',
            b'n' => '\n',
            b'r' => '\r',
            b't' => '\t',
            b'u' => {
                // Characters beyond U+FFFF are written as surrogate pairs.
                let first = u16::from_str_radix(&rest[..4], 16)?;
                rest = &rest[4..];
                let mut units = vec![first];
                if (0xD800..0xDC00).contains(&first)
                    && let Some(digits) = rest.strip_prefix("\\u")
                {
                    units.push(u16::from_str_radix(&digits[..4], 16)?);
                    rest = &digits[4..];
                }
                result.push_str(&String::from_utf16(&units)?);
                continue;
            }
            other => char::from(other),
        });
    }
    Ok(result + rest)
}

fn parse(text: &str) -> Result<Json, BoxError> {
    Ok(to_json().eval(&PARSER.parse(text)?)?)
}

/// Prints the value as JSON again.
impl fmt::Display for Json {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Json::Null => f.write_str("null"),
            Json::Bool(b) => write!(f, "{b}"),
            Json::Number(n) => write!(f, "{n}"),
            Json::String(s) => write_string(f, s),
            Json::Array(items) => {
                f.write_str("[")?;
                for (i, item) in items.iter().enumerate() {
                    write!(f, "{}{item}", if i > 0 { "," } else { "" })?;
                }
                f.write_str("]")
            }
            Json::Object(members) => {
                f.write_str("{")?;
                for (i, (key, value)) in members.iter().enumerate() {
                    f.write_str(if i > 0 { "," } else { "" })?;
                    write_string(f, key)?;
                    write!(f, ":{value}")?;
                }
                f.write_str("}")
            }
        }
    }
}

fn write_string(f: &mut fmt::Formatter<'_>, s: &str) -> fmt::Result {
    f.write_str("\"")?;
    for c in s.chars() {
        match c {
            '"' | '\\' => write!(f, "\\{c}")?,
            c if c < ' ' => write!(f, "\\u{:04x}", u32::from(c))?,
            c => write!(f, "{c}")?,
        }
    }
    f.write_str("\"")
}

const SAMPLE: &str = r#"{
  "name": "Caf\u00e9 \"Rust\"",
  "open": true,
  "tables": [2, 4, 4.5e1],
  "owner": null
}"#;

fn main() -> Result<(), BoxError> {
    let text = match std::env::args().nth(1) {
        Some(path) => std::fs::read_to_string(path)?,
        None => SAMPLE.to_owned(),
    };
    match parse(&text) {
        Ok(json) => println!("{json:#?}\n\n{json}"),
        Err(error) => println!("{error}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample() {
        assert_eq!(
            parse(SAMPLE).unwrap().to_string(),
            r#"{"name":"Café \"Rust\"","open":true,"tables":[2,4,45],"owner":null}"#
        );
    }

    #[test]
    fn small_documents() {
        assert_eq!(parse(" [ ] ").unwrap(), Json::Array(vec![]));
        assert_eq!(parse("{}").unwrap(), Json::Object(vec![]));
        assert_eq!(parse(r#""\ud83e\udd80\n""#).unwrap(), Json::String("🦀\n".into()));
    }

    #[test]
    fn malformed_documents() {
        for text in ["", "[1,]", "{1: 2}", "01", "\"a\nb\"", "[1] 2", r#""\ud83e""#] {
            assert!(parse(text).is_err(), "{text}");
        }
    }

    #[test]
    fn unambiguous() {
        assert_eq!(PARSER.parses(SAMPLE).unwrap().count(), 1);
    }
}
