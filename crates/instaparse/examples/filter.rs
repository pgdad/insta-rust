//! A filter language for log records, whose grammar lives in a file of its own.
//!
//! Shows [`defparser!`] with `file(...)`: the grammar in `filter.ebnf` is read
//! and checked when this program is compiled. The parse tree is transformed
//! into closures that can be applied to any number of records.
//!
//! ```text
//! cargo run --example filter
//! cargo run --example filter -- 'status >= 400 or method = "POST"'
//! ```

use std::cmp::Ordering;
use std::collections::BTreeMap;

use instaparse::{BoxError, Element, Transform, defparser};

defparser! {
    /// The path is relative to the crate's `Cargo.toml`.
    static FILTER = file("examples/filter.ebnf"), auto_whitespace = standard;
}

type Record = BTreeMap<&'static str, String>;
type Predicate = Box<dyn Fn(&Record) -> bool>;

fn to_predicate() -> Transform<'static, Predicate> {
    Transform::new()
        .on("or", |args| {
            let [a, b]: [Predicate; 2] = args.data()?;
            Ok(Box::new(move |record| a(record) || b(record)))
        })
        .on("and", |args| {
            let [a, b]: [Predicate; 2] = args.data()?;
            Ok(Box::new(move |record| a(record) && b(record)))
        })
        .on("not", |args| {
            let [a]: [Predicate; 1] = args.data()?;
            Ok(Box::new(move |record| !a(record)))
        })
        // The children of a comparison aren't predicates, so they have no
        // functions of their own. They can be read from the original element.
        .on("comparison", |args| comparison(args.element()))
}

fn comparison(element: &Element) -> Result<Predicate, BoxError> {
    let text = |tag| element.child(tag).map(|e| e.text().into_owned());
    let (Some(field), Some(operator)) = (text("field"), text("operator")) else {
        unreachable!("the grammar guarantees these")
    };
    if let Some(number) = text("number") {
        let number: u64 = number.parse()?;
        let accepts: fn(Ordering) -> bool = match operator.as_str() {
            "=" => Ordering::is_eq,
            "!=" => Ordering::is_ne,
            "<" => Ordering::is_lt,
            "<=" => Ordering::is_le,
            ">" => Ordering::is_gt,
            ">=" => Ordering::is_ge,
            _ => return Err(format!("`{operator}` needs a string").into()),
        };
        return Ok(Box::new(move |record| {
            let actual = record.get(field.as_str()).and_then(|value| value.parse().ok());
            actual.is_some_and(|actual: u64| accepts(actual.cmp(&number)))
        }));
    }
    let string = text("string").unwrap_or_default();
    let accepts: fn(&str, &str) -> bool = match operator.as_str() {
        "=" => |a, b| a == b,
        "!=" => |a, b| a != b,
        "~" => |a, b| a.contains(b),
        _ => return Err(format!("`{operator}` needs a number").into()),
    };
    Ok(Box::new(move |record| {
        record.get(field.as_str()).is_some_and(|actual| accepts(actual, &string))
    }))
}

fn compile(filter: &str) -> Result<Predicate, BoxError> {
    Ok(to_predicate().eval(&FILTER.parse(filter)?)?)
}

fn records() -> Vec<Record> {
    [
        ("GET", "/", "200"),
        ("POST", "/login", "403"),
        ("GET", "/health", "500"),
        ("GET", "/orders", "502"),
    ]
    .map(|(method, path, status)| {
        [("method", method), ("path", path), ("status", status)]
            .map(|(key, value)| (key, value.to_owned()))
            .into()
    })
    .to_vec()
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let filter = if args.is_empty() {
        r#"status >= 500 and not path ~ "health""#.to_owned()
    } else {
        args.join(" ")
    };
    println!("Filter: {filter}");
    match compile(&filter) {
        Ok(accepts) => {
            for record in records().iter().filter(|record| accepts(record)) {
                println!("{record:?}");
            }
        }
        Err(error) => println!("{error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paths(filter: &str) -> Vec<String> {
        let accepts = compile(filter).unwrap();
        let records = records();
        records.iter().filter(|r| accepts(r)).map(|r| r["path"].clone()).collect()
    }

    #[test]
    fn filters() {
        assert_eq!(paths(r#"status >= 500 and not path ~ "health""#), ["/orders"]);
        assert_eq!(paths(r#"status = 200 OR method="POST" AND status<500"#), ["/", "/login"]);
        assert_eq!(paths(r#"(status = 200 or method = "POST") and status > 400"#), ["/login"]);
        assert_eq!(paths("size > 0"), [""; 0]);
    }

    #[test]
    fn keywords_end_at_word_boundaries() {
        assert!(compile("a = 1 or order = 1").is_ok());
        assert!(compile("a = 1 order = 1").is_err());
        assert!(compile("and = 1").is_err());
    }

    #[test]
    fn mistakes() {
        let error = compile("status ~ 5").err().unwrap();
        assert_eq!(error.to_string(), "cannot transform `comparison` at 0..10: `~` needs a string");
    }
}
