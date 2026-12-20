use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use ropey::Rope;

use crate::buffer::Buffer;
use crate::disk::{self, Expected};
use crate::marks::{Marks, Namespace, Spec};
use crate::selection::{Range, Selection};
use crate::splice::{Gravity, Splice};

fn file(lines: usize) -> Buffer {
    Buffer::from_rope(Rope::from_str(&"let x = some_call(a, b);\n".repeat(lines)))
}

fn each(count: usize, mut work: impl FnMut(usize)) -> Duration {
    let start = Instant::now();

    for i in 0..count {
        work(i);
    }

    start.elapsed() / count as u32
}

fn report(what: &str, took: Duration, limit: Duration) {
    eprintln!("{what}: {took:?} (limit {limit:?})");
    assert!(took < limit, "{what} took {took:?}, over {limit:?}");
}

fn marked(buf: &Buffer, ns: &Namespace, count: usize) -> Marks<()> {
    let len = buf.text().len();
    let specs = (0..count)
        .map(|i| i * (len / count))
        .map(|at| Spec { from: at, to: at + 4, gravity: (Gravity::Right, Gravity::Left), data: None })
        .collect();
    let mut marks = Marks::default();

    marks.mark(buf, ns, specs);

    marks
}

#[test]
#[ignore]
fn a_key_stays_cheap_with_a_long_history() {
    let mut buf = file(10_000);

    for i in 0..20_000 {
        let at = (i * 7919) % buf.text().len();

        buf.apply(&[Splice::new(at, at, "x".into())]);
    }

    let took = each(1_000, |i| {
        let at = (i * 104_729) % buf.text().len();

        buf.apply(&[Splice::new(at, at, "y".into())]);
    });

    report("a key after 20k edits", took, Duration::from_micros(50));
}

#[test]
#[ignore]
fn sending_a_key_stays_cheap_with_a_long_history() {
    let mut buf = file(1);

    for _ in 0..100_000 {
        buf.apply(&[Splice::new(0, 0, "x".into())]);
    }

    let sent = buf.vector();

    buf.apply(&[Splice::new(0, 0, "y".into())]);

    let took = each(1_000, |_| {
        buf.ops(&sent).unwrap();
    });

    report("the ops of a key after 100k edits", took, Duration::from_micros(10));
}

#[test]
#[ignore]
fn a_merged_key_stays_cheap_with_a_long_history() {
    let mut there = file(10_000);
    let mut here = Buffer::new();

    for i in 0..20_000 {
        let at = (i * 7919) % there.text().len();

        there.apply(&[Splice::new(at, at + 3, "xy".into())]);
    }

    here.merge(&there.ops("").unwrap()).unwrap();

    let mut keys = Vec::new();

    for i in 0..1_000 {
        let at = (i * 104_729) % there.text().len();
        let since = there.vector();

        there.apply(&[Splice::new(at, at, "y".into())]);
        keys.push(there.ops(&since).unwrap());
    }

    let took = each(1_000, |i| {
        here.merge(&keys[i]).unwrap();
    });

    assert_eq!(here.text(), there.text());
    report("a merged key after 20k edits", took, Duration::from_micros(50));
}

#[test]
#[ignore]
fn a_thousand_cursors_type_together() {
    let mut buf = file(10_000);
    let mut sel = Selection::new(&buf, 0);
    let gravity = (Gravity::Left, Gravity::Left);
    let spans: Vec<Range> = (0..1_000).map(|i| Range { anchor: i * 250, head: i * 250, gravity }).collect();

    sel.set(&buf, &spans, 0);

    let took = each(100, |_| {
        let (spans, _) = sel.ranges(&buf);
        let batch: Vec<Splice> = spans.iter().map(|s| Splice::new(s.head, s.head, "x".into())).collect();

        buf.apply(&batch);
    });

    report("a key with 1000 cursors", took, Duration::from_millis(20));
}

#[test]
#[ignore]
fn fifty_thousand_marks() {
    let mut buf = file(50_000);
    let ns = Namespace::new();
    let start = Instant::now();

    let mut marks = marked(&buf, &ns, 50_000);

    report("marking 50k", start.elapsed(), Duration::from_millis(200));

    let took = each(1_000, |i| {
        let at = (i * 7919) % buf.text().len();

        buf.apply(&[Splice::new(at, at, "x".into())]);
    });

    report("a key with 50k marks", took, Duration::from_micros(50));

    let start = Instant::now();

    marks.marks_in(&buf, &ns, 0, 5_000);
    report("the first screen of 50k marks", start.elapsed(), Duration::from_millis(200));

    let took = each(100, |i| {
        let from = (i * 104_729) % buf.text().len();

        marks.marks_in(&buf, &ns, from, from + 5_000);
    });

    report("a screen of 50k marks", took, Duration::from_micros(500));
}

#[test]
#[ignore]
fn undo_and_map_stay_cheap_with_a_long_history() {
    let mut buf = file(10_000);
    let first = buf.version();
    let mut versions = Vec::new();

    for i in 0..20_000 {
        let at = (i * 7919) % buf.text().len();

        versions.extend(buf.apply(&[Splice::new(at, at + 3, "xy".into())]).map(|(v, _)| v));
    }

    let took = each(100, |i| {
        buf.undo(&[versions[versions.len() - 1 - i]]);
    });

    report("an undo after 20k edits", took, Duration::from_micros(50));

    let took = each(100, |i| {
        buf.map(i * 1_000, first, Gravity::Left);
    });

    report("a map across 20k edits", took, Duration::from_millis(5));
}

#[test]
#[ignore]
fn a_cut_of_everything_and_its_undo_stay_cheap_with_a_long_history() {
    let mut buf = file(10_000);

    for i in 0..20_000 {
        let at = (i * 7919) % buf.text().len();

        buf.apply(&[Splice::new(at, at, "x".into())]);
    }

    let len = buf.text().len();
    let start = Instant::now();
    let (v, _) = buf.apply(&[Splice::new(0, len, String::new())]).unwrap();

    report("cutting everything after 20k edits", start.elapsed(), Duration::from_millis(500));

    let start = Instant::now();
    let (u, _) = buf.undo(&[v]).unwrap();

    report("undoing that cut", start.elapsed(), Duration::from_millis(500));

    let start = Instant::now();

    buf.undo(&[u]);
    report("redoing that cut", start.elapsed(), Duration::from_millis(500));
    assert_eq!(buf.text().len(), 0);

    let mut small = file(10_000);

    for i in 0..20_000 {
        let at = (i * 7919) % small.text().len();

        small.apply(&[Splice::new(at, at, "x".into())]);
    }

    let took = each(1_000, |i| {
        let at = (i * 104_729) % (small.text().len() - 200);

        small.apply(&[Splice::new(at, at + 100, "y".into())]);
    });

    report("replacing 100 bytes after 20k edits", took, Duration::from_millis(5));
}

#[test]
#[ignore]
fn a_read_a_save_and_a_stat_of_a_file() {
    let dir = std::env::temp_dir().join(format!("gauchito-perf-disk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);

    std::fs::create_dir_all(&dir).unwrap();

    let path = dir.join("file.txt");
    let text = "let x = some_call(a, b);\n".repeat(40_000);

    std::fs::write(&path, &text).unwrap();

    let took = each(200, |_| {
        disk::read(&path).unwrap();
    });

    report("reading a megabyte", took, Duration::from_millis(50));

    let mut stamp = disk::stamp(&path).unwrap().unwrap();
    let took = each(20, |_| {
        stamp = disk::save(&path, &[text.as_bytes()], Expected::Stamp(stamp), false).unwrap();
    });

    report("saving a megabyte", took, Duration::from_millis(500));

    let took = each(1_000, |_| {
        disk::stamp(&path).unwrap();
    });

    report("a stat", took, Duration::from_millis(1));
}

#[test]
#[ignore]
fn a_walk_of_a_project() {
    let root = std::env::temp_dir().join(format!("gauchito-perf-walk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);

    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::write(root.join(".gitignore"), "/target\n*.log\n").unwrap();

    for folder in 0..50 {
        let dir = root.join(format!("src/m{folder}"));

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(".gitignore"), "*.tmp\n").unwrap();

        for file in 0..40 {
            std::fs::write(dir.join(format!("f{file}.rs")), "").unwrap();
            std::fs::write(dir.join(format!("f{file}.log")), "").unwrap();
            std::fs::write(root.join(format!("target/m{folder}f{file}.o")), "").unwrap();
        }
    }

    let filter = || disk::Filter { ignore: true, exclude: vec![".git".into()], ..disk::Filter::default() };
    let took = each(20, |_| {
        let mut count = 0;

        disk::Walk::new(&root, filter()).unwrap().run(&AtomicBool::new(false), |_| count += 1);
        assert_eq!(count, 2_102);
    });

    report("walking 2000 files", took, Duration::from_millis(100));
}
