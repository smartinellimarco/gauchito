use super::*;
use crate::disk::{read, resolve, stamp};

#[test]
fn a_missing_file_resolves_through_its_directory() {
    let dir = dir("resolve");
    let link = dir.join("link");

    std::os::unix::fs::symlink(&dir, &link).unwrap();
    assert_eq!(resolve(&link.join("new.txt")).unwrap(), fs::canonicalize(&dir).unwrap().join("new.txt"));
}

#[test]
fn a_file_under_missing_folders_resolves_through_the_folder_that_is_there() {
    let dir = dir("deep-resolve");
    let link = dir.join("link");

    std::os::unix::fs::symlink(&dir, &link).unwrap();
    assert_eq!(resolve(&link.join("a/b.txt")).unwrap(), fs::canonicalize(&dir).unwrap().join("a/b.txt"));
}

#[test]
fn a_dangling_symlink_resolves_to_the_file_it_names() {
    let dir = dir("dangling-resolve");
    let near = dir.join("near.txt");
    let far = dir.join("far.txt");

    fs::create_dir(dir.join("sub")).unwrap();
    std::os::unix::fs::symlink("sub/target.txt", &near).unwrap();
    std::os::unix::fs::symlink(&near, &far).unwrap();

    assert_eq!(resolve(&far).unwrap(), fs::canonicalize(&dir).unwrap().join("sub/target.txt"));
}

#[test]
fn read_hands_back_the_bytes_as_they_are_and_their_stamp() {
    let dir = dir("read");
    let path = dir.join("history.bin");

    fs::write(&path, [0xef, 0xbb, 0xbf, 0, 0xff]).unwrap();

    let (bytes, stamped) = read(&path).unwrap();

    assert_eq!(bytes, [0xef, 0xbb, 0xbf, 0, 0xff]);
    assert_eq!(Some(stamped), stamp(&path).unwrap());
}

#[test]
fn an_empty_file_reads_with_a_stamp() {
    let dir = dir("empty");
    let path = dir.join("empty.txt");

    fs::write(&path, "").unwrap();
    assert!(read(&path).unwrap().0.is_empty());
}

#[test]
fn read_tells_a_missing_file_and_a_directory_apart() {
    let dir = dir("read-errors");
    let missing = read(&dir.join("none")).unwrap_err();

    assert_eq!(missing.to_string(), "missing");

    let folder = read(&dir).unwrap_err();

    assert_eq!(folder.to_string(), "is not a file");
}

#[test]
fn a_path_under_a_file_is_missing() {
    let dir = dir("under-a-file");
    let file = dir.join("a.txt");

    fs::write(&file, "x").unwrap();

    assert_eq!(read(&file.join("b.txt")).unwrap_err().to_string(), "missing");
    assert_eq!(stamp(&file.join("b.txt")).unwrap(), None);
}

#[test]
fn a_chain_of_symlinks_resolves_to_the_file_at_its_end() {
    let dir = dir("chain-resolve");
    let file = dir.join("file.txt");
    let near = dir.join("near.txt");
    let far = dir.join("far.txt");

    fs::write(&file, "x").unwrap();
    std::os::unix::fs::symlink("file.txt", &near).unwrap();
    std::os::unix::fs::symlink(&near, &far).unwrap();

    assert_eq!(resolve(&far).unwrap(), fs::canonicalize(&file).unwrap());
}

#[test]
fn a_symlink_that_loops_is_an_error() {
    let dir = dir("loop-resolve");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");

    std::os::unix::fs::symlink(&b, &a).unwrap();
    std::os::unix::fs::symlink(&a, &b).unwrap();

    assert!(resolve(&a).is_err());
}
