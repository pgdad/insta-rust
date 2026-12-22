//! Reads an INI-style configuration file into a struct, and reports every
//! mistake with its line and column.
//!
//! Shows how to phrase syntax errors in terms your users understand, and how
//! to give positions for mistakes that only show up after parsing, such as an
//! unknown setting.
//!
//! ```text
//! cargo run --example config             # good and bad samples
//! cargo run --example config -- file.ini # a file
//! ```

use std::fmt;
use std::sync::LazyLock;

use instaparse::{Element, Expected, Failure, LineCol, Parser};

/// `eol` is the end of a line, plus any blank lines and comments after it.
const GRAMMAR: &str = r"
    config  = <blank?> section*
    section = <'['> name <']'> <eol> setting*
    setting = key <#'[ \t]*=[ \t]*'> value <eol>
    name    = #'[a-z][a-z0-9_-]*'
    key     = #'[a-z][a-z0-9_-]*'
    value   = #'[^\s;#]+(?:[ \t]+[^\s;#]+)*'
    eol     = #'[ \t]*(?:[;#].*|\r)?(?:\n(?:\s|[;#].*)*|$)'
    blank   = #'(?:\s|[;#].*)+'
";

static PARSER: LazyLock<Parser> =
    LazyLock::new(|| Parser::new(GRAMMAR).expect("the grammar is valid"));

#[derive(Debug, PartialEq)]
struct Config {
    host: String,
    port: u16,
    verbose: bool,
}

#[derive(Debug, PartialEq)]
struct ConfigError {
    line: usize,
    column: usize,
    message: String,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}

impl ConfigError {
    fn at(element: &Element, message: String) -> Self {
        let LineCol { line, column } = element.line_col().expect("positions were added").start;
        Self { line, column, message }
    }
}

/// Printing a `Failure` shows raw regular expressions, which suits the author
/// of a grammar. For everyone else, describe what is missing in words.
impl From<Failure> for ConfigError {
    fn from(failure: Failure) -> Self {
        let mut expected: Vec<_> = failure
            .reasons()
            .iter()
            .map(|reason| match &reason.expected {
                Expected::String(s) => format!("`{s}`"),
                Expected::Regex(p) if p.starts_with("[a-z]") => "a name".into(),
                Expected::Regex(p) if p.contains('=') => "`=`".into(),
                Expected::Regex(p) if p.starts_with(r"[^\s;#]") => "a value".into(),
                Expected::Regex(p) if p.contains('$') => "the end of the line".into(),
                Expected::Regex(_) => "a comment".into(),
                other => other.to_string(),
            })
            .collect();
        expected.sort();
        expected.dedup();
        let message = format!("expected {}", expected.join(" or "));
        Self { line: failure.line(), column: failure.column(), message }
    }
}

/// Reads a configuration, returning all errors rather than just the first.
fn read(text: &str) -> Result<Config, Vec<ConfigError>> {
    let tree = PARSER.parse(text).map_err(|failure| vec![failure.into()])?.with_line_col(text);
    let mut config = Config { host: "localhost".into(), port: 80, verbose: false };
    let mut errors = Vec::new();
    for section in tree.descendants().filter(|e| e.tag() == "section") {
        // The grammar guarantees that these children exist.
        let name = section.child("name").unwrap();
        for setting in section.elements().filter(|e| e.tag() == "setting") {
            let (key, value) = (setting.child("key").unwrap(), setting.child("value").unwrap());
            let result = apply(&mut config, &name.text(), &key.text(), &value.text());
            errors.extend(result.err().map(|error| match error {
                Problem::Key(message) => ConfigError::at(key, message),
                Problem::Value(message) => ConfigError::at(value, message),
            }));
        }
    }
    if errors.is_empty() { Ok(config) } else { Err(errors) }
}

enum Problem {
    Key(String),
    Value(String),
}

fn apply(config: &mut Config, section: &str, key: &str, value: &str) -> Result<(), Problem> {
    let invalid = |e: &dyn fmt::Display| Problem::Value(format!("invalid value `{value}`: {e}"));
    match (section, key) {
        ("server", "host") => config.host = value.into(),
        ("server", "port") => config.port = value.parse().map_err(|e| invalid(&e))?,
        ("log", "verbose") => config.verbose = value.parse().map_err(|e| invalid(&e))?,
        _ => return Err(Problem::Key(format!("unknown setting `{key}` in section `{section}`"))),
    }
    Ok(())
}

const GOOD: &str = "\
; Settings of the web server
[server]
host = example.org   # the public name
port = 8080

[log]
verbose = true
";

const BAD_SETTINGS: &str = "\
[server]
port = 80800
colour = green
";

const BAD_SYNTAX: &str = "\
[server]
host example.org
";

fn main() -> std::io::Result<()> {
    let texts = match std::env::args().nth(1) {
        Some(path) => vec![std::fs::read_to_string(path)?],
        None => [GOOD, BAD_SETTINGS, BAD_SYNTAX].map(String::from).to_vec(),
    };
    for text in texts {
        match read(&text) {
            Ok(config) => println!("{config:?}"),
            Err(errors) => errors.iter().for_each(|error| println!("{error}")),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn errors(text: &str) -> Vec<String> {
        read(text).unwrap_err().iter().map(ToString::to_string).collect()
    }

    #[test]
    fn good() {
        let expected = Config { host: "example.org".into(), port: 8080, verbose: true };
        assert_eq!(read(GOOD), Ok(expected));
        assert_eq!(read(&GOOD.replace('\n', "\r\n")), read(GOOD));
        assert_eq!(read("").unwrap().port, 80);
    }

    #[test]
    fn all_bad_settings_are_reported() {
        assert_eq!(
            errors(BAD_SETTINGS),
            [
                "2:8: invalid value `80800`: number too large to fit in target type",
                "3:1: unknown setting `colour` in section `server`",
            ]
        );
    }

    #[test]
    fn syntax_errors_are_readable() {
        assert_eq!(errors(BAD_SYNTAX), ["2:5: expected `=`"]);
        assert_eq!(errors("[server"), ["1:8: expected `]`"]);
        assert_eq!(errors("[server]\nport ="), ["2:7: expected a value"]);
    }
}
