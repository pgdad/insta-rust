//! Compiles and runs the code in the README and in `docs/` as doctests.

macro_rules! doctests {
    ($($name:ident: $path:literal,)*) => {
        $(#[doc = include_str!(concat!("../../../", $path))] mod $name {})*
    };
}

doctests! {
    readme: "README.md",
    from_clojure: "docs/from-clojure.md",
    getting_started: "docs/tutorial/01-getting-started.md",
    shaping_trees: "docs/tutorial/02-shaping-trees.md",
    ambiguity: "docs/tutorial/03-ambiguity.md",
    beyond_context_free: "docs/tutorial/04-regexes-lookahead-ordered-choice.md",
    errors: "docs/tutorial/05-errors.md",
    transforming: "docs/tutorial/06-transforming.md",
    combinators: "docs/tutorial/07-combinators.md",
    abnf: "docs/tutorial/08-abnf.md",
    auto_whitespace: "docs/tutorial/09-auto-whitespace.md",
    debugging: "docs/tutorial/10-debugging-and-performance.md",
}
