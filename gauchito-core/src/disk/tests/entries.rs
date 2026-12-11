use std::os::unix::fs::symlink;
use std::path::Path;

use super::*;
use crate::disk::{copy, create_folder, locked_all, remove, rename};

fn error(result: anyhow::Result<()>) -> String {
    result.unwrap_err().to_string()
}

#[test]
fn a_folder_is_made_once_and_its_parents_only_when_asked() {
    let dir = dir("entries-mkdir");

    create_folder(&dir.join("a"), false).unwrap();
    assert_eq!(error(create_folder(&dir.join("a"), false)), "exists");
    assert_eq!(error(create_folder(&dir.join("x/y"), false)), "no folder");

    create_folder(&dir.join("x/y"), true).unwrap();
    assert!(dir.join("x/y").is_dir());
}

#[test]
fn a_rename_moves_an_entry_and_never_lands_on_another() {
    let dir = dir("entries-rename");

    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();

    assert_eq!(error(rename(&dir.join("a.txt"), &dir.join("b.txt"), false)), "exists");
    assert_eq!(error(rename(&dir.join("none"), &dir.join("c.txt"), false)), "missing");
    assert_eq!(error(rename(&dir.join("a.txt"), &dir.join("sub/a.txt"), false)), "no folder");

    rename(&dir.join("a.txt"), &dir.join("sub/a.txt"), true).unwrap();
    assert_eq!(fs::read_to_string(dir.join("sub/a.txt")).unwrap(), "a");
    assert_eq!(fs::read_to_string(dir.join("b.txt")).unwrap(), "b");
    assert_eq!(entries(&dir), vec!["b.txt", "sub"]);
}

#[test]
fn a_rename_that_only_changes_case_goes_through() {
    let dir = dir("entries-case");

    fs::write(dir.join("readme"), "r").unwrap();

    rename(&dir.join("readme"), &dir.join("README"), false).unwrap();
    assert_eq!(entries(&dir), vec!["README"]);
}

#[test]
fn a_folder_never_moves_or_copies_into_itself() {
    let dir = dir("entries-itself");

    fs::create_dir(dir.join("a")).unwrap();

    assert_eq!(error(rename(&dir.join("a"), &dir.join("a/b"), false)), "inside itself");
    assert_eq!(error(copy(&dir.join("a"), &dir.join("a/b"), false)), "inside itself");
}

#[test]
fn a_copy_takes_a_folder_whole_and_keeps_links_as_links() {
    let dir = dir("entries-copy");

    fs::create_dir_all(dir.join("src/inner")).unwrap();
    fs::write(dir.join("src/inner/f.txt"), "f").unwrap();
    symlink("inner/f.txt", dir.join("src/link")).unwrap();

    copy(&dir.join("src"), &dir.join("dst"), false).unwrap();
    assert_eq!(fs::read_to_string(dir.join("dst/inner/f.txt")).unwrap(), "f");
    assert_eq!(fs::read_link(dir.join("dst/link")).unwrap(), Path::new("inner/f.txt"));
    assert_eq!(error(copy(&dir.join("src"), &dir.join("dst"), false)), "exists");
    assert_eq!(fs::read_to_string(dir.join("src/inner/f.txt")).unwrap(), "f");
}

#[test]
fn a_remove_takes_a_folder_with_everything_inside_and_a_link_without_its_target() {
    let dir = dir("entries-remove");

    fs::create_dir_all(dir.join("full/inner")).unwrap();
    fs::write(dir.join("full/inner/f.txt"), "f").unwrap();
    fs::create_dir(dir.join("target")).unwrap();
    symlink(dir.join("target"), dir.join("link")).unwrap();

    remove(&dir.join("full")).unwrap();
    remove(&dir.join("link")).unwrap();
    assert_eq!(error(remove(&dir.join("full"))), "missing");
    assert_eq!(entries(&dir), vec!["target"]);
}

#[test]
fn locking_two_folders_waits_for_either_one() {
    let dir = dir("entries-lock");
    let held = dir.join("b/f.txt");

    fs::create_dir_all(dir.join("a")).unwrap();
    fs::create_dir_all(dir.join("b")).unwrap();

    let (taken, is_taken) = std::sync::mpsc::channel();
    let first = std::thread::spawn(move || {
        crate::disk::locked(&held, || {
            taken.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));

            Ok(())
        })
    });

    is_taken.recv().unwrap();

    let start = std::time::Instant::now();

    locked_all(&[&dir.join("a/x"), &dir.join("b/y")], || Ok(())).unwrap();
    assert!(start.elapsed() >= std::time::Duration::from_millis(200));
    first.join().unwrap().unwrap();
}
