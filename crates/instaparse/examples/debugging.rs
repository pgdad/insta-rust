//! Looks inside the parser: traces its steps, counts them, and draws trees.
//!
//! Shows [`ParseOptions::trace`], total parsing, and output for
//! [Graphviz](https://graphviz.org).
//!
//! ```text
//! cargo run --example debugging             # prints the graph as text
//! cargo run --example debugging -- tree.svg # draws it; needs Graphviz
//! ```

use std::sync::{Arc, Mutex};

use instaparse::{ParseOptions, Parser, Stats, TraceEvent};

/// Work done while parsing, for comparing grammars or lengths of input.
fn stats(parser: &Parser, text: &str) -> Option<Stats> {
    // The callback may be called from any thread, hence the Mutex.
    let stats = Arc::new(Mutex::new(None));
    let sink = stats.clone();
    let options = ParseOptions::new().trace(move |event| {
        if let TraceEvent::Success(stats) = event {
            *sink.lock().unwrap() = Some(*stats);
        }
    });
    parser.parse_with(text, &options).ok()?;
    *stats.lock().unwrap()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    run(std::env::args().nth(1))
}

fn run(image: Option<String>) -> Result<(), Box<dyn std::error::Error>> {
    let parser = Parser::new("S = AB*; AB = A B; A = 'a'+; B = 'b'+")?;

    println!("Every step of parsing \"ab\":");
    parser.parse_with("ab", &ParseOptions::new().trace(|event| println!("  {event}")))?;

    println!("\nOnly the tokens that didn't match:");
    let options = ParseOptions::new().trace(|event| {
        if let TraceEvent::NoResult(at) = event {
            println!("  {} at index {}", at.expression, at.index);
        }
    });
    parser.parse_with("aabb", &options)?;

    // If the numbers grow much faster than the text, then the grammar makes
    // the parser consider too many possibilities.
    println!("\nMessages sent for texts of growing length:");
    for n in [10, 20, 40] {
        let stats = stats(&parser, &"ab".repeat(n)).expect("the text is valid");
        println!("  {:3} characters: {}", 2 * n, stats.push_message);
    }

    println!("\nHow far the parser gets with \"aabbc\":");
    let tree = parser.parse_total("aabbc");
    println!("{tree:#}\n");
    match image {
        Some(path) => {
            tree.save_image(&path)?;
            println!("Saved an image to {path}");
        }
        None => println!("{}", tree.to_dot()),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_grows_with_the_text() {
        let parser = Parser::new("S = 'a'+").unwrap();
        let work = |n| stats(&parser, &"a".repeat(n)).unwrap().push_message;
        assert!(work(10) < work(20));
        assert_eq!(stats(&parser, "b"), None);
    }

    #[test]
    fn runs() {
        run(None).unwrap();
    }
}
