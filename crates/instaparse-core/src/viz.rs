//! Drawing parse trees with [Graphviz](https://graphviz.org).

use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, Write as _};
use std::path::Path;
use std::process::{Command, Stdio};

use crate::combinators::write_quoted;
use crate::tree::{Node, Tree};

impl Tree {
    /// Describes the tree as a graph in Graphviz's DOT language.
    pub fn to_dot(&self) -> String {
        let mut dot = String::from("digraph parse_tree {\n  node [shape=box];\n");
        // Every node gets the number under which it was scheduled.
        let mut count = 0;
        let mut pending = Vec::new();
        if self.root().is_none() && !self.nodes().is_empty() {
            dot.push_str("  n0 [label=\"hidden-root-tag\"];\n");
            count = 1;
        }
        let parent = (count == 1).then_some(0);
        for node in self.nodes() {
            pending.push((parent, count, node));
            count += 1;
        }
        pending.reverse();
        while let Some((parent, id, node)) = pending.pop() {
            let mut label = String::new();
            let children: &[Node] = match node {
                Node::Text(text) => {
                    write_quoted(&mut label, text).expect("writing to a string succeeds");
                    &[]
                }
                Node::Element(element) => {
                    label.push_str(element.tag());
                    if let Some(span) = element.span() {
                        write!(label, "\n[{} {}]", span.start, span.end)
                            .expect("writing to a string succeeds");
                    }
                    element.children()
                }
            };
            let label = label.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n");
            writeln!(dot, "  n{id} [label=\"{label}\"];").expect("writing to a string succeeds");
            if let Some(parent) = parent {
                writeln!(dot, "  n{parent} -> n{id};").expect("writing to a string succeeds");
            }
            let first = count;
            count += children.len();
            let children = children.iter().enumerate().rev();
            pending.extend(children.map(|(i, child)| (Some(id), first + i, child)));
        }
        dot.push_str("}\n");
        dot
    }

    /// Draws the tree and saves the image to `path`.
    ///
    /// The image format follows from the file extension: `png`, `svg`, `pdf`
    /// and so on. This runs the `dot` program, so Graphviz must be installed.
    ///
    /// # Errors
    ///
    /// Fails if `dot` can't be run or reports an error.
    pub fn save_image(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let path = path.as_ref();
        let format = path.extension().and_then(|e| e.to_str()).unwrap_or("png");
        // As one argument, so that the path may begin with a dash.
        let mut output = OsString::from("-o");
        output.push(path);
        let mut child = Command::new("dot")
            .arg(format!("-T{format}"))
            .arg(output)
            .stdin(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| io::Error::new(e.kind(), format!("cannot run Graphviz's `dot`: {e}")))?;
        let written =
            child.stdin.take().expect("stdin is piped").write_all(self.to_dot().as_bytes());
        let output = child.wait_with_output()?;
        if !output.status.success() {
            let message = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(format!("`dot` failed: {}", message.trim())));
        }
        written
    }
}
