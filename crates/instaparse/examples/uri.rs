//! Splits URIs into their components, using the ABNF grammar of RFC 3986.
//!
//! Shows how little a grammar from an RFC has to be changed, how the angle
//! brackets that instaparse adds to ABNF keep the tree small, and how to pick
//! information out of a tree without a `Transform`.
//!
//! ```text
//! cargo run --example uri
//! cargo run --example uri -- 'https://example.org/a?b#c'
//! ```

use instaparse::{Failure, ParseOptions, Tree, defparser};

defparser! {
    /// Appendix A of RFC 3986, without IPv6 and relative references. Changes:
    ///
    /// * Tags of rules for single characters are hidden, as are the delimiters
    ///   between components.
    /// * The RFC says in prose that something that looks like an IPv4 address
    ///   is one. Here, a negative lookahead says so.
    /// * `0<pchar>` in the RFC stands for nothing at all. Instaparse uses angle
    ///   brackets for hiding, so this became `""`.
    static URI = r##"
        URI           = scheme <":"> hier-part [ <"?"> query ] [ <"#"> fragment ]
        <hier-part>   = "//" authority path-abempty
                      / path-absolute
                      / path-rootless
                      / path-empty

        scheme        = ALPHA *( ALPHA / DIGIT / "+" / "-" / "." )

        authority     = [ userinfo <"@"> ] host [ <":"> port ]
        userinfo      = *( unreserved / pct-encoded / sub-delims / ":" )
        host          = IPv4address / !(IPv4address !reg-char) reg-name
        port          = *DIGIT

        IPv4address   = dec-octet "." dec-octet "." dec-octet "." dec-octet
        <dec-octet>   = DIGIT                 ; 0-9
                      / %x31-39 DIGIT         ; 10-99
                      / "1" 2DIGIT            ; 100-199
                      / "2" %x30-34 DIGIT     ; 200-249
                      / "25" %x30-35          ; 250-255
        reg-name      = *reg-char
        <reg-char>    = unreserved / pct-encoded / sub-delims

        path-abempty  = *( "/" segment )
        path-absolute = "/" [ segment-nz *( "/" segment ) ]
        path-rootless = segment-nz *( "/" segment )
        path-empty    = ""
        <segment>     = *pchar
        <segment-nz>  = 1*pchar
        <pchar>       = unreserved / pct-encoded / sub-delims / ":" / "@"

        query         = *( pchar / "/" / "?" )
        fragment      = *( pchar / "/" / "?" )

        <pct-encoded> = "%" HEXDIG HEXDIG
        <unreserved>  = ALPHA / DIGIT / "-" / "." / "_" / "~"
        <sub-delims>  = "!" / "$" / "&" / "'" / "(" / ")" / "*" / "+" / "," / ";" / "="

        ; These are predefined, but would add a node for every character.
        <ALPHA>       = %x41-5A / %x61-7A
        <DIGIT>       = %x30-39
        <HEXDIG>      = DIGIT / %x41-46 / %x61-66
    "##, input_format = abnf;
}

#[derive(Debug, Default, PartialEq)]
struct Uri {
    scheme: String,
    userinfo: Option<String>,
    host: Option<String>,
    port: Option<u16>,
    path: String,
    query: Option<String>,
    fragment: Option<String>,
}

impl From<&Tree> for Uri {
    fn from(tree: &Tree) -> Self {
        let mut uri = Self::default();
        for element in tree.descendants() {
            let text = || element.text().into_owned();
            match element.tag() {
                "scheme" => uri.scheme = text(),
                "userinfo" => uri.userinfo = Some(text()),
                "host" => uri.host = Some(text()),
                // The grammar allows an empty port, and any number of digits.
                "port" => uri.port = text().parse().ok(),
                "path-abempty" | "path-absolute" | "path-rootless" => uri.path = text(),
                "query" => uri.query = Some(text()),
                "fragment" => uri.fragment = Some(text()),
                _ => {}
            }
        }
        uri
    }
}

fn parse(text: &str) -> Result<Uri, Failure> {
    Ok(Uri::from(&URI.parse(text)?))
}

/// Any rule can serve as the start rule.
fn is_ipv4_address(text: &str) -> bool {
    URI.parse_with(text, &ParseOptions::new().start("IPv4address")).is_ok()
}

fn main() {
    let mut texts: Vec<_> = std::env::args().skip(1).collect();
    if texts.is_empty() {
        texts = [
            "https://user@example.org:8080/docs/index.html?lang=en#top",
            "http://127.0.0.1/",
            "mailto:someone@example.org",
            "http://not a uri",
        ]
        .map(String::from)
        .to_vec();
    }
    for text in texts {
        match parse(&text) {
            Ok(uri) => println!("{uri:#?}"),
            Err(failure) => {
                println!("{text}: not a URI because of character {}", failure.column());
            }
        }
    }
    println!("Is 127.0.0.1 an address? {}", is_ipv4_address("127.0.0.1"));
    println!("Is 127.0.0.256 an address? {}", is_ipv4_address("127.0.0.256"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_components() {
        let uri = parse("https://me:pw@example.org:8080/a/b%20c?d=e/f#g").unwrap();
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(
            uri,
            Uri {
                scheme: "https".into(),
                userinfo: some("me:pw"),
                host: some("example.org"),
                port: Some(8080),
                path: "/a/b%20c".into(),
                query: some("d=e/f"),
                fragment: some("g"),
            }
        );
    }

    #[test]
    fn without_authority() {
        let uri = parse("urn:isbn:0451450523").unwrap();
        assert_eq!((uri.host, uri.path.as_str()), (None, "isbn:0451450523"));
    }

    #[test]
    fn addresses_are_not_names() {
        let kind = |text: &str| {
            let trees: Vec<_> = URI.parses(text).unwrap().collect();
            assert_eq!(trees.len(), 1, "{text} is ambiguous");
            let host = trees[0].descendants().find(|e| e.tag() == "host").unwrap();
            host.elements().next().unwrap().tag().to_owned()
        };
        assert_eq!(kind("http://127.0.0.1:80/"), "IPv4address");
        assert_eq!(kind("http://127.0.0.256"), "reg-name");
        assert_eq!(kind("http://127.0.0.1.example.org"), "reg-name");
    }

    #[test]
    fn bad_uris() {
        assert_eq!(parse("http://not a uri").unwrap_err().column(), 11);
        assert!(parse("no-scheme").is_err());
        assert!(is_ipv4_address("255.0.10.199") && !is_ipv4_address("1.2.3"));
    }
}
