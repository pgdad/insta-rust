//! Times some typical and some nasty grammars: `cargo bench`.

use std::hint::black_box;
use std::time::{Duration, Instant};

use instaparse::{ParseOptions, Parser};

const ARITHMETIC: &str = "
    expr = add-sub
    <add-sub> = mul-div | add | sub
    add = add-sub <'+'> mul-div
    sub = add-sub <'-'> mul-div
    <mul-div> = term | mul | div
    mul = mul-div <'*'> term
    div = mul-div <'/'> term
    <term> = number | <'('> add-sub <')'>
    number = #'[0-9]+'";
const WORDS: &str = r"
    text = (word | number)*
    word = #'[a-z]+' <#'\s+'>
    number = #'\d+' <#'\s+'>";

fn main() {
    let words = "abc 123 ".repeat(10_000);
    let sums = "1-2/(3-4)+5*6*".repeat(2_000) + "1";
    let deep = "(".repeat(5_000) + "1" + &")".repeat(5_000);
    let a = |n| "a".repeat(n);
    let normal = ParseOptions::new();
    let chunked = ParseOptions::new().optimize_memory(true);

    bench("words", WORDS, &words, &normal);
    bench("words, optimizing memory", WORDS, &words, &chunked);
    bench("arithmetic", ARITHMETIC, &sums, &normal);
    bench("arithmetic, deeply nested", ARITHMETIC, &deep, &normal);
    bench("character repetition", "S = AB*; AB = 'a'+ 'b'+", &(a(20_000) + "b"), &normal);
    bench("right recursion", "S = 'a' S | ε", &a(50_000), &normal);
    bench("left recursion", "S = S 'a' | ε", &a(50_000), &normal);
    bench("highly ambiguous", "S = S S | 'a'", &a(100), &normal);
    bench("highly ambiguous failure", "S = S S | 'a'", &(a(60) + "b"), &normal);
}

/// Reports the fastest of several runs, as the others were disturbed.
fn bench(name: &str, grammar: &str, text: &str, options: &ParseOptions) {
    let parser = Parser::new(grammar).expect("the grammar is valid");
    let begin = Instant::now();
    let mut best = Duration::MAX;
    let mut runs = 0;
    while runs < 3 || begin.elapsed() < Duration::from_millis(500) {
        let start = Instant::now();
        let _ = black_box(parser.parse_with(black_box(text), options));
        best = best.min(start.elapsed());
        runs += 1;
    }
    println!("{name:28} {:>7} bytes  {best:>10.2?}  ({runs} runs)", text.len());
}
