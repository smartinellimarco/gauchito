use super::*;
use crate::disk::locked;

#[test]
fn a_second_lock_on_the_folder_waits_for_the_first() {
    let path = dir("lock").join("f.txt");
    let held = path.clone();
    let (taken, is_taken) = std::sync::mpsc::channel();
    let first = std::thread::spawn(move || {
        locked(&held, || {
            taken.send(()).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(300));

            Ok(())
        })
    });

    is_taken.recv().unwrap();

    let start = std::time::Instant::now();

    locked(&path, || Ok(())).unwrap();
    assert!(start.elapsed() >= std::time::Duration::from_millis(200));
    first.join().unwrap().unwrap();
}
