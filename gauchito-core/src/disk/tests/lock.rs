use super::*;
use crate::disk::locked;

#[test]
fn a_second_lock_on_the_folder_waits_for_the_first() {
    let path = dir("lock").join("f.txt");
    let held = path.clone();
    let first = std::thread::spawn(move || {
        locked(&held, || {
            std::thread::sleep(std::time::Duration::from_millis(300));

            Ok(())
        })
    });

    std::thread::sleep(std::time::Duration::from_millis(50));

    let start = std::time::Instant::now();

    locked(&path, || Ok(())).unwrap();
    assert!(start.elapsed() >= std::time::Duration::from_millis(200));
    first.join().unwrap().unwrap();
}
