use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use ignore::WalkBuilder;

use super::dir;
use crate::disk::{Filter, walk};

fn project() -> Filter {
    Filter { ignore: true, exclude: vec![".git".into()], ..Filter::default() }
}

fn listed(root: &Path, filter: Filter) -> Vec<String> {
    let mut paths = Vec::new();

    walk(root, filter, &AtomicBool::new(false), |path| paths.push(path)).unwrap();

    paths
}

fn tree(root: &Path, entries: &[(&str, &str)]) {
    for (path, text) in entries {
        let full = root.join(path);

        fs::create_dir_all(full.parent().unwrap()).unwrap();

        if path.ends_with('/') {
            fs::create_dir_all(&full).unwrap();
        } else {
            fs::write(&full, text).unwrap();
        }
    }
}

#[test]
fn walk_leaves_out_what_its_filter_says() {
    let root = dir("walk");

    tree(
        &root,
        &[
            ("a.txt", ""),
            ("sub/b.txt", ""),
            (".hidden", ""),
            (".git/config", ""),
            ("build.log", ""),
            (".ignore", "*.log\n"),
        ],
    );

    assert_eq!(listed(&root, project()), [".hidden", ".ignore", "a.txt", "sub/", "sub/b.txt"]);
    assert_eq!(listed(&root, Filter { depth: Some(1), ..project() }), [".hidden", ".ignore", "a.txt", "sub/"]);
    assert_eq!(listed(&root, Filter { depth: Some(0), ..project() }), Vec::<String>::new());
    assert_eq!(
        listed(&root, Filter { skip_hidden: true, ..Filter::default() }),
        ["a.txt", "build.log", "sub/", "sub/b.txt"]
    );
    assert_eq!(listed(&root, Filter::default()).len(), 8);

    let missing = walk(&root.join("nope"), Filter::default(), &AtomicBool::new(false), |_| {}).unwrap_err();

    assert_eq!(missing.to_string(), "missing");
}

#[test]
fn a_walk_stops_once_cancelled() {
    let root = dir("walk-cancel");

    tree(&root, &[("a.txt", ""), ("b.txt", ""), ("c.txt", "")]);

    let cancelled = AtomicBool::new(false);
    let mut paths = Vec::new();

    walk(&root, Filter::default(), &cancelled, |path| {
        paths.push(path);
        cancelled.store(true, Ordering::Relaxed);
    })
    .unwrap();

    assert_eq!(paths, ["a.txt"]);
}

#[test]
fn an_ignore_file_above_keeps_what_a_gitignore_leaves_out() {
    let top = dir("walk-ignore-above");

    tree(
        &top,
        &[(".ignore", "!secret.env\n"), ("repo/.git/", ""), ("repo/.gitignore", "*.env\n"), ("repo/secret.env", "")],
    );

    assert_eq!(listed(&top.join("repo"), project()), [".gitignore", "secret.env"]);
}

#[test]
fn a_gitignore_counts_only_inside_a_repository() {
    let top = dir("walk-no-repository");

    tree(&top, &[(".gitignore", "*.log\n"), ("a.log", "")]);

    assert_eq!(listed(&top, project()), [".gitignore", "a.log"]);

    tree(&top, &[(".git/", "")]);

    assert_eq!(listed(&top, project()), [".gitignore"]);
}

#[test]
fn a_repository_inside_another_reads_only_its_own_gitignores() {
    let top = dir("walk-nested");

    tree(&top, &[(".git/", ""), (".gitignore", "*.log\n"), ("inner/.git/", ""), ("inner/a.log", ""), ("b.log", "")]);

    assert_eq!(listed(&top, project()), [".gitignore", "inner/", "inner/a.log"]);
}

#[test]
fn a_worktree_reads_the_exclude_of_its_repository() {
    let top = dir("walk-worktree");

    tree(
        &top,
        &[
            ("main/.git/info/exclude", "*.secret\n"),
            ("main/.git/worktrees/wt/commondir", "../..\n"),
            ("wt/.git", "gitdir: ../main/.git/worktrees/wt\n"),
            ("wt/a.secret", ""),
            ("wt/b.txt", ""),
        ],
    );

    assert_eq!(listed(&top.join("wt"), project()), ["b.txt"]);
}

#[test]
fn a_hidden_name_stays_out_even_when_an_ignore_file_keeps_it() {
    let root = dir("walk-hidden-kept");

    tree(&root, &[(".ignore", "!.env\n"), (".env", ""), ("a.txt", "")]);

    assert_eq!(listed(&root, Filter { skip_hidden: true, ..project() }), ["a.txt"]);
}

#[test]
fn the_walk_lists_what_the_walker_of_the_ignore_crate_lists() {
    let top = dir("walk-as-the-crate");

    tree(
        &top,
        &[
            (".ignore", "!keep.log\n"),
            ("repo/.git/info/exclude", "*.excluded\n"),
            ("repo/.gitignore", "*.log\n/build\nnode_modules/\n!important.log\n"),
            ("repo/a.rs", ""),
            ("repo/a.log", ""),
            ("repo/keep.log", ""),
            ("repo/important.log", ""),
            ("repo/x.excluded", ""),
            ("repo/.hidden", ""),
            ("repo/build/out.o", ""),
            ("repo/src/.gitignore", "*.tmp\n!a.log\n"),
            ("repo/src/a.log", ""),
            ("repo/src/t.tmp", ""),
            ("repo/src/main.rs", ""),
            ("repo/src/build/b.rs", ""),
            ("repo/src/node_modules/pkg.js", ""),
            ("repo/docs/.ignore", "*.md\n"),
            ("repo/docs/x.md", ""),
            ("repo/docs/y.txt", ""),
            ("repo/nested/.git/", ""),
            ("repo/nested/.gitignore", "*.rs\n"),
            ("repo/nested/lib.rs", ""),
            ("repo/nested/n.log", ""),
        ],
    );

    let repo = top.join("repo");
    let theirs: Vec<String> = WalkBuilder::new(&repo)
        .hidden(false)
        .filter_entry(|entry| entry.file_name() != ".git")
        .sort_by_file_name(Ord::cmp)
        .build()
        .flatten()
        .filter(|entry| entry.depth() > 0)
        .map(|entry| {
            let path = entry.path().strip_prefix(&repo).unwrap().to_string_lossy().into_owned();

            if entry.file_type().is_some_and(|kind| kind.is_dir()) { path + "/" } else { path }
        })
        .collect();

    assert_eq!(listed(&repo, project()), theirs);
}
