//! Prints the tree-sitter tree of a masked C++ file: `cargo run -p fennec-index --example dump_tree -- <file>`.
fn main() {
    let path = std::env::args().nth(1).expect("path");
    let src = std::fs::read_to_string(path).expect("read");
    let masked = fennec_index::mask(&src, &[]);
    let mut parser = tree_sitter::Parser::new();
    parser
        .set_language(&tree_sitter_cpp::LANGUAGE.into())
        .expect("language");
    let tree = parser.parse(&masked, None).expect("parse");
    fn walk(n: tree_sitter::Node, depth: usize, src: &str) {
        if !n.is_named() {
            return;
        }
        let text: String = src[n.byte_range()]
            .chars()
            .take(40)
            .collect::<String>()
            .replace('\n', " ");
        println!(
            "{}{} [{}] {}",
            "  ".repeat(depth),
            n.kind(),
            n.start_position().row + 1,
            if n.child_count() == 0 || n.kind().ends_with("identifier") {
                text
            } else {
                String::new()
            }
        );
        let mut c = n.walk();
        for ch in n.children(&mut c) {
            walk(ch, depth + 1, src);
        }
    }
    walk(tree.root_node(), 0, &masked);
}
