//! Understands commands for a smart home, with a grammar that depends on data
//! only known when the program runs.
//!
//! Shows how to combine rules written as text with rules built in code. There
//! is no need to paste strings into a grammar and worry about escaping them.
//!
//! ```text
//! cargo run --example commands
//! cargo run --example commands -- turn on the kitchen lamp
//! ```

use instaparse::combinators::{abnf, alt, ebnf_rules, hide_tag, string_ci};
use instaparse::{Failure, GrammarError, Parser};

/// `device` and `percent` are missing here.
const RULES: &str = r"
    <command> = switch | dim
    switch    = <'turn'> <ws> state <ws> <the?> device
              | <'turn'> <ws> <the?> device <ws> state
    dim       = <'dim'> <ws> <the?> device <ws> <'to'> <ws> percent <ws? '%'>
    state     = 'on' | 'off'
    the       = 'the' ws
    ws        = #'\s+'
";

fn build(devices: &[&str]) -> Result<Parser, GrammarError> {
    let mut grammar = ebnf_rules(RULES)?.with_string_ci(true);
    // Trees contain case-insensitive strings the way the grammar spells them,
    // so the result is always the official name of the device.
    grammar.insert("device", alt(devices.iter().map(|name| string_ci(*name))));
    // ABNF is handy for limited repetition: one to three digits.
    grammar.insert("percent", abnf("1*3digit")?);
    grammar.insert("digit", hide_tag(abnf("%x30-39")?));
    Parser::from_grammar(grammar, "command")
}

#[derive(Debug, PartialEq)]
enum Command {
    Switch { device: String, on: bool },
    Dim { device: String, percent: u16 },
}

fn understand(parser: &Parser, text: &str) -> Result<Command, Failure> {
    let tree = parser.parse(text)?;
    let command = tree.descendants().next().expect("a command is an element");
    let get = |tag| command.child(tag).map(|e| e.text().into_owned()).unwrap_or_default();
    let device = get("device");
    Ok(match command.tag() {
        "switch" => Command::Switch { device, on: get("state") == "on" },
        _ => Command::Dim { device, percent: get("percent").parse().expect("at most 3 digits") },
    })
}

fn main() -> Result<(), GrammarError> {
    // Imagine that these come from a database.
    let parser = build(&["Kitchen lamp", "Kitchen", "Bob's \"disco\" light"])?;
    println!("{parser}\n");

    let args: Vec<_> = std::env::args().skip(1).collect();
    let texts = if args.is_empty() {
        let samples =
            ["turn on the kitchen lamp", "Dim Bob's \"disco\" light to 30%", "turn on the oven"];
        samples.map(String::from).to_vec()
    } else {
        vec![args.join(" ")]
    };
    for text in texts {
        match understand(&parser, &text) {
            Ok(command) => println!("{command:?}"),
            Err(failure) => println!("{failure}"),
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn commands() {
        let parser = build(&["Kitchen lamp", "Kitchen"]).unwrap();
        let lamp = || "Kitchen lamp".to_owned();
        for text in ["turn on the kitchen lamp", "Turn KITCHEN LAMP on"] {
            assert_eq!(understand(&parser, text), Ok(Command::Switch { device: lamp(), on: true }));
        }
        assert_eq!(
            understand(&parser, "dim kitchen lamp to 50 %"),
            Ok(Command::Dim { device: lamp(), percent: 50 })
        );
        assert!(understand(&parser, "dim kitchen to 1000%").is_err());
        assert!(understand(&parser, "turn on the oven").is_err());
    }
}
