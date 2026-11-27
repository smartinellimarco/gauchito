use std::fs;
use std::sync::atomic::AtomicBool;

use super::dir;
use crate::disk::{Filter, grep, walk};

// What a project picker lists.
fn project() -> Filter {
    Filter { ignore: true, exclude: vec![".git".into()], ..Filter::default() }
}

#[test]
fn walk_leaves_out_what_its_filter_says() {
    let root = dir("walk");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::create_dir_all(root.join(".git")).unwrap();
    for (path, text) in [
        ("a.txt", ""),
        ("sub/b.txt", ""),
        (".hidden", ""),
        (".git/config", ""),
        ("build.log", ""),
        (".ignore", "*.log\n"),
    ] {
        fs::write(root.join(path), text).unwrap();
    }
    let all = walk(&root, project()).unwrap();
    assert_eq!(all, [".hidden", ".ignore", "a.txt", "sub/", "sub/b.txt"]);
    let top = walk(&root, Filter { depth: Some(1), ..project() }).unwrap();
    assert_eq!(top, [".hidden", ".ignore", "a.txt", "sub/"]);
    let visible = walk(&root, Filter { skip_hidden: true, ..Filter::default() }).unwrap();
    assert_eq!(visible, ["a.txt", "build.log", "sub/", "sub/b.txt"]);
    let everything = walk(&root, Filter::default()).unwrap();
    assert_eq!(everything.len(), 8);
    let missing = walk(&root.join("nope"), Filter::default()).unwrap_err();
    assert_eq!(missing.to_string(), "missing");
}

#[test]
fn grep_finds_lines_in_the_files_walk_lists() {
    let root = dir("grep");
    fs::create_dir_all(root.join("sub")).unwrap();
    fs::write(root.join("a.txt"), "uno\ndos uno\n").unwrap();
    fs::write(root.join("sub/b.txt"), "nada\r\n  uno\r\n").unwrap();
    fs::write(root.join("bin"), "uno\0").unwrap();
    fs::write(root.join(".ignore"), "skip.txt\n").unwrap();
    fs::write(root.join("skip.txt"), "uno\n").unwrap();
    let no = AtomicBool::new(false);
    let hits = grep(&root, r"\buno\b", Filter { ignore: true, ..Filter::default() }, true, &no).unwrap();
    let seen: Vec<_> = hits
        .iter()
        .map(|h| (h.path.as_str(), h.line, h.column, h.text.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("a.txt", 0, 0, "uno"),
            ("a.txt", 1, 4, "dos uno"),
            ("sub/b.txt", 1, 2, "  uno"),
        ]
    );
    let raw = grep(&root, r"\buno\b", Filter::default(), false, &no).unwrap();
    assert_eq!(raw.len(), 5);
    assert!(grep(&root, "(", Filter::default(), false, &no).is_err());
}
