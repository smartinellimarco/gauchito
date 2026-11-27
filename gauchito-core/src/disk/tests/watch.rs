use super::*;
use crate::disk::Watcher;

#[test]
fn a_folder_stays_watched_until_the_last_ask_lets_go() {
    let dir = dir("watch-count");
    let mut watcher = Watcher::new(|| {}).unwrap();

    watcher.watch(&dir).unwrap();
    watcher.watch(&dir).unwrap();
    watcher.unwatch(&dir);

    assert_eq!(watcher.watching(), 1);

    watcher.unwatch(&dir);

    assert_eq!(watcher.watching(), 0);
}

#[test]
fn a_write_in_a_watched_folder_is_told() {
    let dir = dir("watch-write");
    let (told, heard) = std::sync::mpsc::channel();
    let mut watcher = Watcher::new(move || {
        let _ = told.send(());
    })
    .unwrap();

    watcher.watch(&dir).unwrap();
    fs::write(dir.join("f.txt"), "x").unwrap();

    assert!(heard.recv_timeout(std::time::Duration::from_secs(5)).is_ok());
}
