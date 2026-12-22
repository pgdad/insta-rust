# 6. Transforming trees

Previous: [Errors, partial and total parsing](05-errors.md) |
[Contents](../../README.md#learning-more) |
Next: [Combinators](07-combinators.md)

A parse tree is seldom what a program needs in the end. `Transform` turns it
into something else, from the bottom up. You supply functions for the tags.
Each one receives the children of an element, after they have been transformed,
and returns what is to take the element's place:

```rust
use instaparse::{Parser, Transform};

let parser = Parser::new(
    "<sum> = add | number
     add = sum <'+'> number
     number = #'[0-9]+'",
).unwrap();
let tree = parser.parse("1+20+300").unwrap();
assert_eq!(
    tree.to_string(),
    r#"([:add [:add [:number "1"] [:number "20"]] [:number "300"]])"#,
);

let evaluate = Transform::<i64>::new()
    .on("number", |args| Ok(args.text().parse()?))
    .on("add", |args| {
        let [a, b] = args.data()?;
        Ok(a + b)
    });
assert_eq!(evaluate.eval(&tree).unwrap(), 321);
```

`i64` is the type of the result. All functions return this type, wrapped in a
`Result`, so that any kind of error can be passed on with `?`.

The functions have these ways to look at their arguments:

- `args.text()` is the text of the element, for the leaves of the tree.
- `args.data()` gives you the results for the children as an array. It is an
  error if their number isn't what you ask for, or if some of them are text or
  elements without a function.
- `args.into_data()` does the same for any number of children, as a `Vec`.
- `args.values()` and `args.into_values()` are the most general. A `Value` is
  data, text, or an element that was left as it was.
- `args.element()` is the original element, before the transformation.

It is easier if the tree contains nothing superfluous. Had the `+` above not
been hidden, `data` would have reported an error.

## Producing an AST

The usual result type for a language is an enum:

```rust
use instaparse::{Parser, Transform};

#[derive(Debug, PartialEq)]
enum Expr {
    Number(f64),
    Variable(String),
    Call(String, Vec<Expr>),
}

let parser = Parser::new(
    "<expr> = number | variable | call
     number = #'[0-9]+(?:[.][0-9]+)?'
     variable = name
     call = name <'('> [expr (<', '> expr)*] <')'>
     <name> = #'[a-z]+'",
).unwrap();

let to_expr = Transform::new()
    .on("number", |args| Ok(Expr::Number(args.text().parse()?)))
    .on("variable", |args| Ok(Expr::Variable(args.text())))
    .on("call", |args| {
        // The first child is text, and the others have become expressions.
        let mut values = args.into_iter();
        let name = values.next().ok_or("no name")?;
        let name = name.as_text().ok_or("the name isn't text")?.to_owned();
        let arguments = values.map(|value| value.into_data()).collect::<Result<_, _>>()?;
        Ok(Expr::Call(name, arguments))
    });

let tree = parser.parse("max(x, 1.5)").unwrap();
assert_eq!(
    to_expr.eval(&tree).unwrap(),
    Expr::Call("max".into(), vec![Expr::Variable("x".into()), Expr::Number(1.5)]),
);
```

If some rules don't correspond to the result type, there are several options:

- hide their tags, so that their children go to the parent;
- give them no function, and have the parent pick them out of `args.element()`,
  as in the [`filter`](../../crates/instaparse/examples/filter.rs) example;
- add a variant to the enum for them, as in the
  [`lisp`](../../crates/instaparse/examples/lisp.rs) example.

The [`json`](../../crates/instaparse/examples/json.rs) example is another
complete program.

## Errors

If a function fails, the transformation stops. The error says which element
caused it, and where in the text that is:

```rust
use instaparse::{Parser, Transform};

let parser = Parser::new("sum = number <'+'> number; number = #'[0-9]+'").unwrap();
let evaluate = Transform::<u8>::new()
    .on("number", |args| Ok(args.text().parse()?))
    .on("sum", |args| {
        let [a, b] = args.data()?;
        a.checked_add(b).ok_or_else(|| "the sum is too large".into())
    });

let text = "1+1000";
let error = evaluate.eval(&parser.parse(text).unwrap()).unwrap_err();
assert_eq!(error.tag(), "number");
assert_eq!(&text[error.span().unwrap().range()], "1000");
assert_eq!(
    error.to_string(),
    "cannot transform `number` at 2..6: number too large to fit in target type",
);

let error = evaluate.eval(&parser.parse("200+100").unwrap()).unwrap_err();
assert_eq!(error.to_string(), "cannot transform `sum` at 0..7: the sum is too large");
```

## Partial transformations

`eval` expects a single piece of data at the end. `apply` accepts anything.
Elements without a function stay in place, with their children transformed:

```rust
use instaparse::{Parser, Transform, Value};

let parser = Parser::new(
    "sentence = (word | number) (<' '> (word | number))*
     word = #'[a-z]+'
     number = #'[0-9]+'",
).unwrap();
let tree = parser.parse("abc 123").unwrap();

let numbers = Transform::<u32>::new().on("number", |args| Ok(args.text().parse()?));
let value = numbers.apply(&tree).unwrap();
let sentence = value.as_element().unwrap();
assert_eq!(sentence.tag(), "sentence");
assert_eq!(sentence.children()[0].as_element().unwrap().tag(), "word");
assert_eq!(sentence.children()[1], Value::Data(123));
```

With `on_value` instead of `on`, a function can also return text or an element.

## Several parses

A transform works on one tree at a time. For all parses, use `map`:

```rust
use instaparse::{Parser, Transform};

let parser = Parser::new("S = A A; A = 'a'*").unwrap();
let lengths = Transform::<Vec<usize>>::new()
    .on("A", |args| Ok(vec![args.text().len()]))
    .on("S", |args| Ok(args.into_data()?.concat()));
let mut all: Vec<_> =
    parser.parses("aa").unwrap().map(|tree| lengths.eval(&tree).unwrap()).collect();
all.sort();
assert_eq!(all, [[0, 2], [1, 1], [2, 0]]);
```

## Doing without

For simple jobs, `child`, `elements` and `descendants` from
[chapter 1](01-getting-started.md#looking-at-trees) are all you need:

```rust
use instaparse::Parser;

let parser = Parser::new(
    "pairs = pair (<','> pair)*
     pair = key <'='> value
     key = #'[a-z]+'
     value = #'[0-9]+'",
).unwrap();
let tree = parser.parse("a=1,b=22").unwrap();
let pairs: Vec<(String, u32)> = tree
    .root()
    .unwrap()
    .elements()
    .map(|pair| {
        let text = |tag| pair.child(tag).unwrap().text().into_owned();
        (text("key"), text("value").parse().unwrap())
    })
    .collect();
assert_eq!(pairs, [("a".into(), 1), ("b".into(), 22)]);
```

Next: [Combinators](07-combinators.md)
