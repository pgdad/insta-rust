//! Implementation of `instaparse::defparser!`. Use it through the `instaparse` crate.

use std::path::Path;

use instaparse_core::{AutoWhitespace, InputFormat, Parser as Grammar};
use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Error, Expr, Ident, LitBool, LitStr, Result, Token, Visibility};

/// See the documentation of `instaparse::defparser!`.
#[proc_macro]
pub fn defparser(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    syn::parse::<Definitions>(input)
        .and_then(|Definitions(all)| all.iter().map(Definition::expand).collect::<Result<_>>())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

struct Definitions(Vec<Definition>);

/// `pub static NAME = "grammar", option = value;`
struct Definition {
    attributes: Vec<Attribute>,
    visibility: Visibility,
    name: Ident,
    source: Source,
    options: Options,
}

enum Source {
    Text(LitStr),
    File(LitStr),
}

#[derive(Default)]
struct Options {
    input_format: InputFormat,
    output_format: Option<Ident>,
    start: Option<LitStr>,
    string_ci: Option<bool>,
    allow_namespaced_nts: bool,
    abnf_case_insensitive: bool,
    auto_whitespace: Option<Whitespace>,
}

enum Whitespace {
    Predefined(AutoWhitespace, TokenStream),
    Custom(Box<Expr>),
}

impl Parse for Definitions {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let mut definitions = Vec::new();
        while !input.is_empty() {
            definitions.push(input.parse()?);
            if !input.is_empty() {
                input.parse::<Token![;]>()?;
            }
        }
        Ok(Self(definitions))
    }
}

impl Parse for Definition {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let attributes = input.call(Attribute::parse_outer)?;
        let visibility = input.parse()?;
        input.parse::<Token![static]>()?;
        let name = input.parse()?;
        input.parse::<Token![=]>()?;
        let source = if input.peek(LitStr) {
            Source::Text(input.parse()?)
        } else {
            let keyword: Ident = input.parse()?;
            if keyword != "file" {
                return Err(Error::new(keyword.span(), "expected a string or `file(\"path\")`"));
            }
            let content;
            syn::parenthesized!(content in input);
            Source::File(content.parse()?)
        };
        let mut options = Options::default();
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() || input.peek(Token![;]) {
                break;
            }
            options.parse_one(input)?;
        }
        Ok(Self { attributes, visibility, name, source, options })
    }
}

impl Options {
    fn parse_one(&mut self, input: ParseStream<'_>) -> Result<()> {
        let key: Ident = input.parse()?;
        input.parse::<Token![=]>()?;
        let flag = || input.parse::<LitBool>().map(|lit| lit.value);
        match key.to_string().as_str() {
            "input_format" => {
                let value: Ident = input.parse()?;
                self.input_format = match value.to_string().as_str() {
                    "ebnf" => InputFormat::Ebnf,
                    "abnf" => InputFormat::Abnf,
                    _ => return Err(Error::new(value.span(), "expected `ebnf` or `abnf`")),
                };
            }
            "output_format" => {
                let value: Ident = input.parse()?;
                let variant = match value.to_string().as_str() {
                    "hiccup" => "Hiccup",
                    "enlive" => "Enlive",
                    _ => return Err(Error::new(value.span(), "expected `hiccup` or `enlive`")),
                };
                self.output_format = Some(Ident::new(variant, Span::call_site()));
            }
            "start" => self.start = Some(input.parse()?),
            "string_ci" => self.string_ci = Some(flag()?),
            "allow_namespaced_nts" => self.allow_namespaced_nts = flag()?,
            "abnf_case_insensitive" => self.abnf_case_insensitive = flag()?,
            "auto_whitespace" => {
                let value: Expr = input.parse()?;
                let is = |name: &str| matches!(&value, Expr::Path(p) if p.path.is_ident(name));
                self.auto_whitespace = Some(if is("standard") {
                    Whitespace::Predefined(AutoWhitespace::Standard, quote!(Standard))
                } else if is("comma") {
                    Whitespace::Predefined(AutoWhitespace::Comma, quote!(Comma))
                } else {
                    Whitespace::Custom(Box::new(value))
                });
            }
            _ => return Err(Error::new(key.span(), format!("unknown option `{key}`"))),
        }
        Ok(())
    }
}

impl Definition {
    fn expand(&self) -> Result<TokenStream> {
        let Self { attributes, visibility, name, source, options } = self;
        let (literal, text, dependency) = match source {
            Source::Text(literal) => (literal, literal.value(), None),
            Source::File(literal) => {
                let root = std::env::var_os("CARGO_MANIFEST_DIR").unwrap_or_default();
                let path = Path::new(&root).join(literal.value());
                let text = std::fs::read_to_string(&path).map_err(|e| {
                    Error::new(literal.span(), format!("cannot read {}: {e}", path.display()))
                })?;
                let path = path.to_string_lossy().into_owned();
                // Makes the compiler notice when the file changes.
                (
                    literal,
                    text,
                    Some(quote!(
                        const _: &str = ::core::include_str!(#path);
                    )),
                )
            }
        };
        let error = |e: &dyn std::fmt::Display| Error::new(literal.span(), e.to_string());

        let mut builder = Grammar::builder()
            .input_format(options.input_format)
            .allow_namespaced_nts(options.allow_namespaced_nts)
            .abnf_case_insensitive(options.abnf_case_insensitive);
        if let Some(string_ci) = options.string_ci {
            builder = builder.string_ci(string_ci);
        }
        if let Some(start) = &options.start {
            builder = builder.start(start.value());
        }
        let grammar = builder.build(&text).map_err(|e| error(&e))?;

        let start = grammar.start();
        let rules = grammar.grammar().iter().map(|(name, rule)| {
            let rule = rule.to_rust_source("::instaparse::combinators");
            let rule: TokenStream = rule.parse().expect("combinators print as valid Rust");
            quote!((#name, #rule))
        });
        let mut calls = quote!(.start(#start));
        if let Some(format) = &options.output_format {
            calls.extend(quote!(.output_format(::instaparse::OutputFormat::#format)));
        }
        match &options.auto_whitespace {
            None => {}
            Some(Whitespace::Predefined(whitespace, variant)) => {
                // Report conflicts between the rules right away.
                let builder = builder.auto_whitespace(whitespace.clone()).start(start);
                builder.build(&text).map_err(|e| error(&e))?;
                calls.extend(quote!(.auto_whitespace(::instaparse::AutoWhitespace::#variant)));
            }
            Some(Whitespace::Custom(parser)) => calls.extend(quote!(.auto_whitespace(#parser))),
        }
        Ok(quote! {
            #dependency
            #(#attributes)*
            #visibility static #name: ::std::sync::LazyLock<::instaparse::Parser> =
                ::std::sync::LazyLock::new(|| {
                    ::instaparse::Parser::builder()
                        #calls
                        .build_grammar(::instaparse::Grammar::from_iter([#(#rules),*]))
                        .expect("the grammar was checked at compile time")
                });
        })
    }
}
