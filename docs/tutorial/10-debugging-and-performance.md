# 10. Debugging and performance

Previous: [Automatic whitespace](09-auto-whitespace.md) |
[Contents](../../README.md#learning-more)

Earlier chapters introduced several ways to find out what is wrong with a
grammar: parsing with a [single rule](05-errors.md#trying-out-single-rules),
[total parsing](05-errors.md#total-parsing),
[listing all parses](03-ambiguity.md), and
[showing what is hidden](02-shaping-trees.md#showing-hidden-parts). Here are two
more.

## Drawing trees

If you have [Graphviz](https://graphviz.org) installed, `save_image` makes a
picture of a tree. The file extension determines the format:

```rust,no_run
use instaparse::Parser;

let parser = Parser::new("S = A B; A = 'a'+; B = 'b'+").unwrap();
parser.parse("aabb").unwrap().save_image("tree.svg").unwrap();
```

The picture shows tags, spans and text. `to_dot` returns the input for Graphviz
as a string, in case you want to run it some other way:

```rust
use instaparse::Parser;

let parser = Parser::new("S = 'a'").unwrap();
assert_eq!(parser.parse("a").unwrap().to_dot(), r#"
digraph parse_tree {
  node [shape=box];
  n0 [label="S\n[0 1]"];
  n1 [label="\"a\""];
  n0 -> n1;
}
"#.trim_start());
```

## Tracing

The `trace` option takes a function that is called for every step of the parser.
Usually you will want to print the steps, as in
`ParseOptions::new().trace(|event| println!("{event}"))`. Here, they are
collected in a string:

```rust
use std::sync::{Arc, Mutex};

use instaparse::{ParseOptions, Parser};

// The function has to be `Send + Sync + 'static`, hence the Arc and Mutex.
let log = Arc::new(Mutex::new(String::new()));
let sink = log.clone();
let options = ParseOptions::new().trace(move |event| {
    *sink.lock().unwrap() += &format!("{event}\n");
});

let parser = Parser::new("S = 'a' | 'b'").unwrap();
parser.parse_with("a", &options).unwrap();
assert_eq!(*log.lock().unwrap(), r#"
Initiating full parse: S at index 0 (a)
Initiating full parse: "a" | "b" at index 0 (a)
Initiating full parse: "b" at index 0 (a)
No result for "b" at index 0 (a)
Initiating full parse: "a" at index 0 (a)
Result for "a" at index 0 (a) => "a"
Result for "a" | "b" at index 0 (a) => "a"
Result for S at index 0 (a) => [:S "a"]
Successful parse.
Profile: {:push-message 3, :push-result 3, :push-listener 0, :push-stack 4, :push-full-listener 4, :create-node 4}
"#.trim_start());
```

The parentheses contain the text that comes next. A "full" parse has to extend
to the end of the text. The parser follows all alternatives, and goes back and
forth between them, so expect to see steps that don't contribute to the result.

An event is an enum, so that you can pick out what you are interested in:

```rust
use std::sync::{Arc, Mutex};

use instaparse::{ParseOptions, Parser, TraceEvent};

let parser = Parser::new("S = A B; A = 'a'+; B = 'b'").unwrap();

let results = Arc::new(Mutex::new(Vec::new()));
let sink = results.clone();
let options = ParseOptions::new().trace(move |event| {
    if let TraceEvent::Result { at, result } = event {
        if at.expression == "A" {
            sink.lock().unwrap().push(result.clone());
        }
    }
});
parser.parse_with("aab", &options).unwrap();

// `A` matched one a at first, and then two.
assert_eq!(*results.lock().unwrap(), [r#"[:A "a"]"#, r#"[:A "a" "a"]"#]);
```

The last event of a successful parse, `TraceEvent::Success`, contains counts of
the work done. They are a good way to compare grammars, as they don't depend on
the computer. If you double the length of the text, the numbers should about
double as well. If they grow much faster, there are too many possibilities to
consider. The [`debugging`](../../crates/instaparse/examples/debugging.rs)
example does such a comparison.

## Performance

The parser accepts any grammar, and pays for that by keeping track of many
possibilities at once. For typical grammars, the time needed is proportional to
the length of the text, but memory use is considerable.

If you need more speed, try the following, and measure the effect. Do so with
`--release`, since debug builds are much slower.

1. **Build parsers once.** Keep them in a `static`, with `defparser!` or
   `LazyLock`.
2. **Use regular expressions for whole tokens.** `#'[a-z][a-z0-9]*'` is much
   better than `letter (letter | digit)*`.
3. **Put repetition inside of regular expressions** if the greedy behaviour is
   what you want: `#'\s*'` rather than `#'\s'*`.
4. **Use strings for fixed text**: `'if'` rather than `#'if'`.
5. **Prefer `*` and `+` to recursion** for simple repetition.
6. **Remove ambiguity**, also that of hidden parts. See
   [chapter 3](03-ambiguity.md#hidden-ambiguity).
7. **Avoid ambiguity that is only resolved much later.** In
   `S = 'ab'+ | 'a' 'ba'+`, the parser can't tell before the end of the text
   which alternative is the right one, and must pursue both. To see how many
   options there are for a rule, parse with `partial` and that rule as the start.
8. **Parse in chunks**, as described below.

### Texts made up of records

Large texts are often a long series of small records, such as the lines of a log.
It takes less memory to parse them one by one. If you can split the text without
parsing it, do that:

```rust
use instaparse::{LineCol, Parser};

let line = Parser::new("line = time <' '> message; time = #'[0-9:]+'; message = #'.*'").unwrap();
let log = "12:01 started\n12:07 stopped";
for (i, text) in log.lines().enumerate() {
    // Positions can still be those in the whole document.
    let origin = LineCol { line: i + 1, column: 1 };
    let tree = line.parse(text).unwrap().with_line_col_from(text, origin);
    assert_eq!(tree.line_col().unwrap().start.line, i + 1);
}
```

If not, the option `optimize_memory` may help. It is made for grammars whose
start rule is a repetition, optionally with a header in front: `chunk*`,
`chunk+`, `header chunk*` or `header chunk+`. The chunks are then parsed
separately, and the parser forgets about each one before going on to the next:

```rust
use instaparse::{ParseOptions, Parser};

let parser = Parser::new(
    r"log = title entry+
      title = '# ' #'.*' <'\n'>
      entry = #'.+' <'\n'>",
).unwrap();
let options = ParseOptions::new().optimize_memory(true);
let tree = parser.parse_with("# Monday\nstarted\nstopped\n", &options).unwrap();
assert_eq!(
    tree.to_string(),
    r##"[:log [:title "# " "Monday"] [:entry "started"] [:entry "stopped"]]"##,
);
assert!(tree.used_memory_optimization());
```

If the grammar doesn't have this form, or if a chunk doesn't parse, the parser
starts over in the normal way. The result is correct in any case, but the time
for the first attempt is lost. `used_memory_optimization` tells you whether it
worked. The option has no effect on `parses` and on total parsing.

That's the end of the tutorial. The [examples](../../README.md#learning-more)
show how all of this comes together in complete programs.
