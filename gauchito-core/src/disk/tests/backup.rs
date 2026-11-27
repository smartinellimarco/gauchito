use super::*;
use crate::disk::backup::Backup;

#[test]
fn restoring_a_moved_backup_puts_the_old_file_back() {
    let dir = dir("restore-moved");
    let path = dir.join("keep.txt");

    fs::write(&path, "old\n").unwrap();

    let backup = Backup::take(&path).unwrap();

    fs::write(&path, "half").unwrap();
    backup.restore(&path);

    assert_eq!(fs::read_to_string(&path).unwrap(), "old\n");
    assert_eq!(entries(&dir), vec!["keep.txt"]);
}

#[test]
fn restoring_a_copied_backup_puts_the_old_text_back_in_place() {
    let dir = dir("restore-copied");
    let path = dir.join("a.txt");
    let link = dir.join("b.txt");

    fs::write(&path, "old\n").unwrap();
    fs::hard_link(&path, &link).unwrap();

    let backup = Backup::take(&path).unwrap();

    fs::write(&path, "half").unwrap();
    backup.restore(&path);

    assert_eq!(fs::read_to_string(&link).unwrap(), "old\n");
    assert_eq!(entries(&dir), vec!["a.txt", "b.txt"]);
}

#[test]
fn aborting_a_backup_leaves_the_file_as_it_was() {
    let dir = dir("abort");
    let path = dir.join("a.txt");
    let link = dir.join("b.txt");

    fs::write(&path, "theirs\n").unwrap();

    Backup::take(&path).unwrap().abort(&path);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
    assert_eq!(entries(&dir), vec!["a.txt"]);

    fs::hard_link(&path, &link).unwrap();
    Backup::take(&path).unwrap().abort(&path);
    assert_eq!(fs::read_to_string(&path).unwrap(), "theirs\n");
    assert_eq!(entries(&dir), vec!["a.txt", "b.txt"]);
}
