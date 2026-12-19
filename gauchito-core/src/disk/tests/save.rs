use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;

use super::*;
use crate::disk::{Expected, read, save, stamp};

fn known(path: &Path) -> Expected {
    Expected::Stamp(stamp(path).unwrap().unwrap())
}

#[test]
fn a_file_comes_back_byte_for_byte() {
    let dir = dir("roundtrip");
    let path = dir.join("mixed.txt");
    let original = "\u{feff}uno\r\ndos\ntres".as_bytes();

    fs::write(&path, original).unwrap();

    let (bytes, stamped) = read(&path).unwrap();

    save(&path, &[&bytes], Expected::Stamp(stamped), false).unwrap();
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(entries(&dir), vec!["mixed.txt"]);
}

#[test]
fn saving_over_a_file_changed_since_it_was_read_is_refused_unless_anything_goes() {
    let dir = dir("conflict");
    let path = dir.join("shared.txt");

    fs::write(&path, "mine\n").unwrap();

    let (_, stamped) = read(&path).unwrap();

    fs::write(&path, "theirs, and longer\n").unwrap();

    let refused = save(&path, &[b"mine\n"], Expected::Stamp(stamped), false);

    assert_eq!(refused.unwrap_err().to_string(), "changed on disk");
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs, and longer\n");

    save(&path, &[b"mine\n"], Expected::Anything, false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "mine\n");
}

#[test]
fn a_save_hands_back_the_stamp_the_next_save_expects() {
    let dir = dir("restamp");
    let path = dir.join("twice.txt");
    let first = save(&path, &[b"one\n"], Expected::Nothing, false).unwrap();
    let second = save(&path, &[b"one\ntwo\n"], Expected::Stamp(first), false).unwrap();

    assert_eq!(fs::read_to_string(&path).unwrap(), "one\ntwo\n");
    assert_eq!(Some(second), stamp(&path).unwrap());
}

#[test]
fn a_save_that_expects_no_file_creates_it_and_refuses_one_that_appeared() {
    let dir = dir("missing");
    let path = dir.join("new.txt");

    save(&path, &[b"hola\n"], Expected::Nothing, false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "hola\n");

    let refused = save(&path, &[b"again\n"], Expected::Nothing, false);

    assert_eq!(refused.unwrap_err().to_string(), "changed on disk");
}

#[test]
fn a_save_writes_into_the_file_it_found() {
    let dir = dir("in-place");
    let path = dir.join("same.txt");

    fs::write(&path, "old\n").unwrap();

    let before = fs::metadata(&path).unwrap().ino();

    save(&path, &[b"new\n"], known(&path), false).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().ino(), before);
    assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
}

#[test]
fn saving_keeps_the_permissions() {
    let dir = dir("permissions");
    let path = dir.join("script.sh");

    fs::write(&path, "echo hi\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o750)).unwrap();

    save(&path, &[b"echo hi\n"], known(&path), false).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o750);
}

#[test]
fn saving_keeps_a_hard_link_pointing_at_the_new_text() {
    let dir = dir("hardlink");
    let path = dir.join("a.txt");
    let link = dir.join("b.txt");

    fs::write(&path, "old\n").unwrap();
    fs::hard_link(&path, &link).unwrap();

    save(&path, &[b"new\n"], known(&path), false).unwrap();

    assert_eq!(fs::read_to_string(&link).unwrap(), "new\n");
    assert_eq!(fs::metadata(&path).unwrap().nlink(), 2);
    assert_eq!(entries(&dir), vec!["a.txt", "b.txt"]);
}

#[test]
fn a_file_in_a_folder_that_takes_no_new_entries_still_saves() {
    let dir = dir("closed-folder");
    let path = dir.join("keep.txt");

    fs::write(&path, "keep\n").unwrap();

    let expected = known(&path);

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();

    let result = save(&path, &[b"new\n"], expected, false);

    fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();

    result.unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "new\n");
    assert_eq!(entries(&dir), vec!["keep.txt"]);
}

#[test]
fn a_symlink_saves_into_the_file_it_points_at() {
    let dir = dir("symlink");
    let target = dir.join("target.txt");
    let link = dir.join("link.txt");

    fs::write(&target, "old\n").unwrap();
    std::os::unix::fs::symlink(&target, &link).unwrap();

    save(&link, &[b"new\n"], known(&link), false).unwrap();

    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "new\n");
}

#[test]
fn a_dangling_symlink_saves_through_the_link_and_creates_the_target() {
    let dir = dir("dangling");
    let target = dir.join("target.txt");
    let link = dir.join("link.txt");

    std::os::unix::fs::symlink(&target, &link).unwrap();

    save(&link, &[b"hola\n"], Expected::Nothing, false).unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "hola\n");
}

#[test]
fn a_missing_directory_refuses_the_save_unless_parents_makes_it() {
    let dir = dir("no-dir");
    let path = dir.join("missing").join("new.txt");
    let result = save(&path, &[b"hola"], Expected::Anything, false);

    assert_eq!(result.unwrap_err().to_string(), "no folder");
    assert_eq!(entries(&dir), Vec::<String>::new());

    save(&path, &[b"hola"], Expected::Nothing, true).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "hola");
}

#[test]
fn a_folder_that_cannot_be_looked_at_answers_the_systems_message() {
    let dir = dir("shut");
    let shut = dir.join("shut");

    fs::create_dir_all(shut.join("sub")).unwrap();
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();

    let result = save(&shut.join("sub/new.txt"), &[b"hola"], Expected::Nothing, false);

    fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(result.unwrap_err().downcast::<io::Error>().unwrap().kind(), io::ErrorKind::PermissionDenied);
}

#[test]
fn a_read_only_file_is_refused_and_left_alone() {
    let dir = dir("read-only");
    let path = dir.join("locked.txt");

    fs::write(&path, "locked\n").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();

    let result = save(&path, &[b"xlocked\n"], Expected::Anything, false);

    assert_eq!(result.unwrap_err().to_string(), "read only");
    assert_eq!(fs::read_to_string(&path).unwrap(), "locked\n");
    assert_eq!(entries(&dir), vec!["locked.txt"]);
}

#[test]
fn saving_keeps_the_group() {
    let dir = dir("group");
    let path = dir.join("shared.txt");

    fs::write(&path, "shared\n").unwrap();

    let gid = fs::metadata(&path).unwrap().gid();

    save(&path, &[b"shared\n"], known(&path), false).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().gid(), gid);
}

#[test]
fn chunks_are_written_one_after_the_other() {
    let dir = dir("chunks");
    let path = dir.join("f.txt");

    save(&path, &[b"ho", b"", "la ñ\n".as_bytes()], Expected::Nothing, false).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "hola ñ\n");
}
