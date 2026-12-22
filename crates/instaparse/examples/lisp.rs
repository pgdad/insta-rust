//! An interpreter for a small Lisp: text to parse tree to AST to value.
//!
//! Shows how to produce an AST enum with one variant per construct, and how to
//! keep keywords apart from other names with negative lookahead.
//!
//! ```text
//! cargo run --example lisp
//! cargo run --example lisp -- '(+ 1 (* 2 3))'
//! ```

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::LazyLock;

use instaparse::{Args, BoxError, Parser, Transform};

/// A keyword only counts if the name ends there: `(iffy 1 2)` is not an `if`.
/// Without `!keyword`, `(if a b c)` could also be a call of the function `if`.
const GRAMMAR: &str = r"
    program  = expr+
    <expr>   = number | bool | name | define | if | lambda | call
    define   = <'('> <#'define(?=[\s()])'> name expr <')'>
    if       = <'('> <#'if(?=[\s()])'> expr expr expr <')'>
    lambda   = <'('> <#'lambda(?=[\s()])'> <'('> params <')'> expr <')'>
    params   = name*
    call     = <'('> expr+ <')'>
    number   = #'-?[0-9]+(?![^\s()])'
    bool     = #'#[tf](?![^\s()])'
    name     = !(keyword | number) #'[^\s()#;]+'
    keyword  = #'(?:define|if|lambda)(?![^\s()])'
";

static PARSER: LazyLock<Parser> = LazyLock::new(|| {
    // Comments count as whitespace. There must be no way to split whitespace
    // into pieces, so a single regular expression matches all of it at once.
    let whitespace = Parser::new(r"ws = #'(?:\s|;.*)+'").expect("the grammar is valid");
    let builder = Parser::builder().auto_whitespace(whitespace);
    builder.build(GRAMMAR).expect("the grammar is valid")
});

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Number(i64),
    Bool(bool),
    Name(String),
    Define(String, Box<Expr>),
    If(Box<[Expr; 3]>),
    Lambda(Rc<Lambda>),
    Call(Vec<Expr>),
    /// The body of a program, or the parameters of a function.
    Sequence(Vec<Expr>),
}

#[derive(Debug, PartialEq)]
struct Lambda {
    params: Vec<String>,
    body: Expr,
}

fn name(expr: Expr) -> Result<String, BoxError> {
    match expr {
        Expr::Name(name) => Ok(name),
        other => Err(format!("expected a name, not {other:?}").into()),
    }
}

/// All functions of a transform return the same type. That works out well for
/// an AST with a single enum. `params` isn't an expression, so it needs the
/// extra variant `Sequence`.
fn to_ast() -> Transform<'static, Expr> {
    let sequence = |args: Args<Expr>| Ok(Expr::Sequence(args.into_data()?));
    Transform::new()
        .on("number", |args| Ok(Expr::Number(args.text().parse()?)))
        .on("bool", |args| Ok(Expr::Bool(args.text() == "#t")))
        .on("name", |args| Ok(Expr::Name(args.text())))
        .on("define", |args| {
            let [variable, value] = args.data()?;
            Ok(Expr::Define(name(variable)?, Box::new(value)))
        })
        .on("if", |args| Ok(Expr::If(Box::new(args.data()?))))
        .on("lambda", |args| {
            let [params, body] = args.data()?;
            let Expr::Sequence(params) = params else { return Err("expected parameters".into()) };
            let params = params.into_iter().map(name).collect::<Result<_, _>>()?;
            Ok(Expr::Lambda(Rc::new(Lambda { params, body })))
        })
        .on("call", |args| Ok(Expr::Call(args.into_data()?)))
        .on("params", sequence)
        .on("program", sequence)
}

fn parse(text: &str) -> Result<Expr, BoxError> {
    Ok(to_ast().eval(&PARSER.parse(text)?)?)
}

#[derive(Clone, Debug, PartialEq)]
enum Value {
    Number(i64),
    Bool(bool),
    Function(Rc<Lambda>),
}

/// Global definitions, and the arguments of the current function. Functions
/// don't capture the variables around them.
#[derive(Default)]
struct Interpreter {
    globals: HashMap<String, Value>,
}

type Locals = HashMap<String, Value>;

impl Interpreter {
    fn run(&mut self, text: &str) -> Result<Value, BoxError> {
        self.eval(&parse(text)?, &Locals::new())
    }

    fn eval(&mut self, expr: &Expr, locals: &Locals) -> Result<Value, BoxError> {
        Ok(match expr {
            Expr::Number(n) => Value::Number(*n),
            Expr::Bool(b) => Value::Bool(*b),
            Expr::Name(name) => locals
                .get(name)
                .or_else(|| self.globals.get(name))
                .ok_or_else(|| format!("`{name}` is not defined"))?
                .clone(),
            Expr::Define(name, value) => {
                let value = self.eval(value, locals)?;
                self.globals.insert(name.clone(), value.clone());
                value
            }
            Expr::If(parts) => {
                let [condition, yes, no] = &**parts;
                let holds = self.eval(condition, locals)? != Value::Bool(false);
                self.eval(if holds { yes } else { no }, locals)?
            }
            Expr::Lambda(lambda) => Value::Function(lambda.clone()),
            Expr::Sequence(exprs) => {
                let mut last = Value::Bool(false);
                for expr in exprs {
                    last = self.eval(expr, locals)?;
                }
                last
            }
            Expr::Call(parts) => self.call(&parts[0], &parts[1..], locals)?,
        })
    }

    fn call(&mut self, f: &Expr, args: &[Expr], locals: &Locals) -> Result<Value, BoxError> {
        let values: Vec<_> =
            args.iter().map(|arg| self.eval(arg, locals)).collect::<Result<_, _>>()?;
        if let (Expr::Name(op), [Value::Number(a), Value::Number(b)]) = (f, &values[..]) {
            match op.as_str() {
                "+" => return Ok(Value::Number(a + b)),
                "-" => return Ok(Value::Number(a - b)),
                "*" => return Ok(Value::Number(a * b)),
                "<" => return Ok(Value::Bool(a < b)),
                "=" => return Ok(Value::Bool(a == b)),
                _ => {}
            }
        }
        let Value::Function(lambda) = self.eval(f, locals)? else {
            return Err(format!("{f:?} is not a function").into());
        };
        if lambda.params.len() != values.len() {
            return Err(format!("{f:?} takes {} arguments", lambda.params.len()).into());
        }
        self.eval(&lambda.body, &lambda.params.iter().cloned().zip(values).collect())
    }
}

const SAMPLE: &str = "
    ; the usual suspect
    (define factorial
      (lambda (n)
        (if (< n 2)
            1
            (* n (factorial (- n 1))))))
    (factorial 10)
";

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let text = if args.is_empty() { SAMPLE.to_owned() } else { args.join(" ") };
    match PARSER.parse(&text) {
        // `#` spreads the tree over several lines.
        Ok(tree) => println!("Tree:\n{tree:#}\n"),
        Err(failure) => return println!("{failure}"),
    }
    match Interpreter::default().run(&text) {
        Ok(value) => println!("Value: {value:?}"),
        Err(error) => println!("Error: {error}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str) -> Result<Value, String> {
        Interpreter::default().run(text).map_err(|e| e.to_string())
    }

    #[test]
    fn programs() {
        assert_eq!(run(SAMPLE), Ok(Value::Number(3628800)));
        assert_eq!(run("(+ 1 (* 2 3))"), Ok(Value::Number(7)));
        assert_eq!(run("((lambda (x y) (- y x)) 1 -1)"), Ok(Value::Number(-2)));
        assert_eq!(run("(+ x 1)"), Err("`x` is not defined".into()));
    }

    #[test]
    fn ast() {
        let name = |s: &str| Expr::Name(s.into());
        let parts = [name("a"), Expr::Number(1), Expr::Bool(false)];
        let program = |expr| Expr::Sequence(vec![expr]);
        assert_eq!(parse("(if a 1 #f)").unwrap(), program(Expr::If(Box::new(parts))));
        let call = Expr::Call(vec![name("iffy"), name("a"), Expr::Number(1)]);
        assert_eq!(parse("(iffy a 1)").unwrap(), program(call));
    }

    #[test]
    fn unambiguous() {
        assert_eq!(PARSER.parses(SAMPLE).unwrap().count(), 1);
        assert!(PARSER.parse("(if)").is_err());
        assert!(PARSER.parse("(+ 1 2").is_err());
    }
}
