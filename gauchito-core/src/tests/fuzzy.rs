use std::sync::atomic::AtomicBool;

use super::best;

fn ranked(items: &[&str], paths: bool, query: &str, n: usize) -> (Vec<(usize, Vec<usize>)>, usize) {
    let items: Vec<String> = items.iter().map(|s| s.to_string()).collect();
    let (hits, total) = best(&items, paths, query, n, &AtomicBool::new(false));

    (hits.into_iter().map(|h| (h.index, h.positions)).collect(), total)
}

#[test]
fn the_best_come_first_with_where_they_matched() {
    let items = ["src/lib.rs", "gauchito-core/src/lib.rs", "README.md", "src/main.rs"];
    let (hits, total) = ranked(&items, true, "lib", 2);

    assert_eq!(total, 2);
    assert_eq!(hits[0], (0, vec![4, 5, 6]));
    assert_eq!(hits[1].0, 1);
}

#[test]
fn an_empty_query_keeps_the_order_and_n_cuts_it() {
    let (hits, total) = ranked(&["b", "a", "c"], false, "", 2);

    assert_eq!(total, 3);
    assert_eq!(hits, [(0, vec![]), (1, vec![])]);
}

#[test]
fn positions_are_bytes_past_wide_chars() {
    let (hits, _) = ranked(&["añob"], false, "ob", 1);

    assert_eq!(hits, [(0, vec![3, 4])]);
}

#[test]
fn smart_case_and_fzf_syntax() {
    let (hits, total) = ranked(&["Main", "main", "domain"], false, "Main", 5);

    assert_eq!((total, hits[0].0), (1, 0));

    let (_, total) = ranked(&["main", "domain"], false, "^main", 5);

    assert_eq!(total, 1);
}
