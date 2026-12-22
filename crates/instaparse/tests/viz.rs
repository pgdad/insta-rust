//! The trees of instaparse's `viz_test`, as Graphviz source.

mod common;

use common::{ebnf, enlive, squish};

/// The labels of a node and of everything below it, according to the edges.
fn outline(dot: &str) -> String {
    let mut nodes = Vec::new();
    let mut edges = Vec::new();
    for line in dot.lines().skip(2).map(str::trim).filter(|line| *line != "}") {
        if let Some((from, to)) = line.trim_end_matches(';').split_once(" -> ") {
            edges.push((from.to_owned(), to.to_owned()));
        } else {
            let (id, rest) = line.split_once(" [").unwrap();
            let label = rest.split_once("label=\"").unwrap().1;
            let label = label.rsplit_once('"').unwrap().0;
            nodes.push((id.to_owned(), label.to_owned()));
        }
    }
    fn show(id: &str, nodes: &[(String, String)], edges: &[(String, String)]) -> String {
        let label = &nodes.iter().find(|(node, _)| node == id).unwrap().1;
        let children: Vec<_> = edges
            .iter()
            .filter(|(from, _)| from == id)
            .map(|(_, to)| show(to, nodes, edges))
            .collect();
        if children.is_empty() { label.clone() } else { format!("{label}({})", children.join(" ")) }
    }
    nodes.first().map_or(String::new(), |(root, _)| show(root, &nodes, &edges))
}

const TREE: &str = "tree: node*
    node: leaf | <'('> node (<'('> node <')'>)* node* <')'>
    leaf: #'a+'";

#[test]
fn trees() {
    let nodes = r#"node\n[0 10](node\n[1 4](node\n[2 3](leaf\n[2 3](\"a\")))
        node\n[4 9](node\n[5 8](node\n[6 7](leaf\n[6 7](\"a\")))))
        node\n[10 13](node\n[11 12](leaf\n[11 12](\"a\")))"#;
    let hidden = TREE.replacen("tree", "<tree>", 1);
    for (grammar, root) in [(TREE, r"tree\n[0 13]"), (&hidden, "hidden-root-tag")] {
        for parser in [ebnf(grammar), enlive(grammar)] {
            let tree = parser.parse("((a)((a)))(a)").unwrap();
            assert_eq!(outline(&tree.to_dot()), format!("{root}({})", squish(nodes)));
        }
    }
}

#[test]
fn empty_trees() {
    let hidden = TREE.replacen("tree", "<tree>", 1);
    let tree = ebnf(TREE).parse("").unwrap();
    assert_eq!(outline(&tree.to_dot()), r"tree\n[0 0]");
    let tree = ebnf(&hidden).parse("").unwrap();
    assert_eq!(outline(&tree.to_dot()), "");
}

#[test]
fn whole_output() {
    let tree = ebnf("S = 'a' B; B = #'(.|\\n)+'").parse("a\"\\\n").unwrap();
    let expected = r#"digraph parse_tree {
  node [shape=box];
  n0 [label="S\n[0 4]"];
  n1 [label="\"a\""];
  n0 -> n1;
  n2 [label="B\n[1 4]"];
  n0 -> n2;
  n3 [label="\"\\\"\\\\\\n\""];
  n2 -> n3;
}
"#;
    assert_eq!(tree.to_dot(), expected);
}

#[test]
fn images() {
    let tree = ebnf("S = 'a'+").parse("aa").unwrap();
    let path = std::env::temp_dir().join(format!("instaparse-{}.svg", std::process::id()));
    match tree.save_image(&path) {
        Ok(()) => {
            let image = std::fs::read_to_string(&path).unwrap();
            std::fs::remove_file(&path).unwrap();
            assert!(image.contains("<svg") && image.contains("[0 2]"));
        }
        // Graphviz isn't installed.
        Err(error) => assert_eq!(error.kind(), std::io::ErrorKind::NotFound, "{error}"),
    }
}
