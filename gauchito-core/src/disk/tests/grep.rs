use std::fs;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use super::dir;
use crate::disk::{Filter, Grep, Hit};

fn found(root: &Path, pattern: &str, filter: Filter, skip_binary: bool) -> anyhow::Result<Vec<Hit>> {
    let mut hits = Vec::new();

    Grep::new(root, pattern, filter, skip_binary)?.run(&AtomicBool::new(false), |hit| hits.push(hit));

    Ok(hits)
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

    let hits = found(&root, r"\buno\b", Filter { ignore: true, ..Filter::default() }, true).unwrap();
    let seen: Vec<_> = hits.iter().map(|h| (h.path.as_str(), h.line, h.column, h.text.as_str())).collect();

    assert_eq!(seen, [("a.txt", 0, 0, "uno"), ("a.txt", 1, 4, "dos uno"), ("sub/b.txt", 1, 2, "  uno"),]);

    let raw = found(&root, r"\buno\b", Filter::default(), false).unwrap();

    assert_eq!(raw.len(), 5);
    assert!(found(&root, "(", Filter::default(), false).is_err());
}

#[test]
fn a_missing_folder_is_told_before_a_pattern_that_does_not_parse() {
    let root = dir("grep-missing");
    let refused = found(&root.join("nope"), "(", Filter::default(), false).err().unwrap();

    assert_eq!(refused.to_string(), "missing");
}
