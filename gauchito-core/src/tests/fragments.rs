use std::collections::HashMap;

use crate::buffer::Buffer;
use crate::marks::{MarkId, Namespace, Spec};
use crate::splice::{Author, Edit, Gravity, Splice};

use super::Missing;

struct Rng(u64);

impl Rng {
    fn next(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;

        (self.0 % n as u64) as usize
    }
}

fn batch(rng: &mut Rng, len: usize, ch: char) -> Vec<Splice> {
    let mut cuts: Vec<usize> = (0..2 * (1 + rng.next(3))).map(|_| rng.next(len + 1)).collect();

    cuts.sort();

    let mut out: Vec<Splice> = cuts
        .chunks(2)
        .map(|c| {
            let q = if rng.next(2) == 0 { c[0] } else { c[1].min(c[0] + 8) };

            Splice::new(c[0], q, ch.to_string().repeat(rng.next(4)))
        })
        .collect();

    out.reverse();

    out
}

fn pin(buf: &mut Buffer, ns: &Namespace, at: usize, gravity: Gravity) -> MarkId {
    buf.mark(ns, vec![Spec { from: at, to: at, gravity: (gravity, gravity), data: None }])[0]
}

fn undo(buf: &mut Buffer, versions: &[u64]) -> Option<u64> {
    buf.undo(versions).unwrap().map(|(v, _)| v)
}

#[test]
fn alone_an_undo_of_the_last_batches_is_exact() {
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let me = Author::next();
    let mut buf = Buffer::from_rope("b".repeat(300).as_str().into());
    let ns = Namespace::new();
    let mut pins: Vec<(MarkId, Gravity)> = Vec::new();
    let gravities = [Gravity::Left, Gravity::Right, Gravity::Author(me)];
    let snapshot = |buf: &Buffer, pins: &[(MarkId, Gravity)]| -> (String, HashMap<usize, usize>) {
        let at = pins.iter().enumerate().map(|(i, &(p, _))| (i, buf.ends(p).0)).collect();
        (buf.text().to_string(), at)
    };
    let mut seen = HashMap::from([(0u64, snapshot(&buf, &pins))]);
    let mut checked = 0;

    for _ in 0..3_000 {
        if rng.next(3) == 0 && pins.len() < 300 {
            let len = buf.text().len();

            for _ in 0..1 + rng.next(4) {
                let (at, gravity) = (rng.next(len + 1), gravities[rng.next(3)]);

                pins.push((pin(&mut buf, &ns, at, gravity), gravity));
            }
        }

        let v = if rng.next(4) == 0 && buf.version() > 0 {
            let k = 1 + rng.next(buf.version().min(6) as usize);
            let versions: Vec<u64> = (buf.version() - k as u64 + 1..=buf.version()).collect();
            let (text, at) = &seen[&(buf.version() - k as u64)];
            let had = at.len();
            let v = undo(&mut buf, &versions);
            assert_eq!(&buf.text().to_string(), text, "undo of {versions:?}");
            for (i, &(pin, gravity)) in pins.iter().take(had).enumerate() {
                if !matches!(gravity, Gravity::Author(_)) {
                    assert_eq!(buf.ends(pin).0, at[&i], "pin {i} after undo of {versions:?}");
                }
            }
            checked += 1;
            v
        } else {
            let batch = batch(&mut rng, buf.text().len(), 'x');

            buf.apply(&batch, [None, Some(me)][rng.next(2)]).map(|(v, _)| v)
        };

        if v.is_some() {
            seen.insert(buf.version(), snapshot(&buf, &pins));
        }
    }

    assert!(checked > 500);
}

#[test]
fn undoing_all_of_mine_keeps_every_insert_of_theirs() {
    for seed in 1..40 {
        let mut rng = Rng(0x2545f4914f6cdd1d ^ seed);
        let (me, them) = (Author::next(), Author::next());
        let base = "b".repeat(100);
        let mut buf = Buffer::from_rope(base.as_str().into());
        let mut mine = Vec::new();
        let mut typed = 0;

        for _ in 0..60 {
            if rng.next(2) == 0 {
                let len = buf.text().len();
                let batch: Vec<Splice> =
                    batch(&mut rng, len, 'o').into_iter().map(|s| Splice::new(s.p(), s.p(), s.text().into())).collect();

                typed += batch.iter().map(|s| s.text().len()).sum::<usize>();
                buf.apply(&batch, Some(them));
            } else if let Some((v, _)) = buf.apply(&batch(&mut rng, buf.text().len(), 'm'), Some(me)) {
                mine.push(v);
            }
        }

        undo(&mut buf, &mine);

        let text = buf.text().to_string();

        assert!(!text.contains('m'), "seed {seed}: {text}");
        assert_eq!(text.matches('o').count(), typed, "seed {seed}");
        assert_eq!(text.replace('o', ""), base, "seed {seed}");
    }
}

#[test]
fn undoing_all_of_mine_takes_out_all_i_typed() {
    for seed in 1..40 {
        let mut rng = Rng(0x7a3c1f5e9b2d4c68 ^ seed);
        let (me, them) = (Author::next(), Author::next());
        let mut buf = Buffer::from_rope("b".repeat(100).as_str().into());
        let mut mine = Vec::new();

        for _ in 0..60 {
            if rng.next(2) == 0 {
                buf.apply(&batch(&mut rng, buf.text().len(), 'o'), Some(them));
            } else if let Some((v, _)) = buf.apply(&batch(&mut rng, buf.text().len(), 'm'), Some(me)) {
                mine.push(v);
            }
        }

        undo(&mut buf, &mine);
        assert!(!buf.text().to_string().contains('m'), "seed {seed}");
    }
}

#[test]
fn a_pin_let_go_stays_out() {
    let mut buf = Buffer::from_rope("hola mundo".into());
    let ns = Namespace::new();
    let kept = pin(&mut buf, &ns, 7, Gravity::Left);
    let gone = pin(&mut buf, &ns, 8, Gravity::Left);
    let v = buf.apply(&[Splice::new(5, 10, String::new())], None).unwrap().0;

    buf.unmark(&ns, &[gone]).unwrap();
    buf.undo(&[v]).unwrap();
    assert_eq!(buf.text().to_string(), "hola mundo");
    assert_eq!(buf.ends(kept).0, 7);
    assert!(buf.marks(&ns, &[gone]).is_err());
}

#[test]
fn an_undo_of_another_buffer_s_edit_through_a_reload_holds() {
    let mut buf = Buffer::from_rope("uno\ndos\n".into());
    let ns = Namespace::new();
    let mark = pin(&mut buf, &ns, 5, Gravity::Left);
    let v = buf.apply(&[Splice::new(4, 8, String::new())], None).unwrap().0;

    buf.replace(b"cero\nuno\n").unwrap();
    buf.undo(&[v]).unwrap();
    assert_eq!(buf.text().to_string(), "cero\nuno\ndos\n");
    assert_eq!(buf.ends(mark).0, 10);
}

#[test]
fn map_follows_the_batches_after_a_version() {
    let mut buf = Buffer::from_rope("hola mundo".into());
    let v = buf.version();

    buf.apply(&[Splice::new(0, 0, "ay ".into())], None);
    buf.apply(&[Splice::new(2, 2, "!".into())], None);
    assert_eq!(buf.map(5, v, Gravity::Left), Ok(9));
    assert_eq!(buf.map(0, v, Gravity::Left), Ok(0));
    assert_eq!(buf.map(0, v, Gravity::Right), Ok(4));
}

#[test]
fn forget_drops_the_log_up_to_a_version() {
    let mut buf = Buffer::from_rope("hola".into());
    let a = buf.apply(&[Splice::new(0, 0, "a".into())], None).unwrap().0;
    let b = buf.apply(&[Splice::new(0, 0, "b".into())], None).unwrap().0;

    buf.forget(a);
    assert_eq!(buf.undo(&[a]).unwrap_err(), Missing::Forgotten);
    assert_eq!(buf.map(0, 0, Gravity::Left), Err(Missing::Forgotten));
    assert_eq!(buf.map(0, a, Gravity::Right), Ok(1));
    assert!(buf.undo(&[b]).is_ok());
    assert_eq!(buf.undo(&[0]).unwrap_err(), Missing::Start);
}

#[test]
fn an_empty_batch_has_no_version_and_an_undo_of_nothing_is_empty() {
    let mut buf = Buffer::from_rope("hola".into());

    assert_eq!(buf.apply(&[], None), None);

    let v = buf.apply(&[Splice::new(0, 4, String::new())], None).unwrap().0;

    buf.apply(&[Splice::new(0, 0, "x".into())], None);
    assert_eq!(buf.undo(&[]), Ok(None));
    assert!(buf.undo(&[v]).is_ok());
}

#[test]
fn a_redo_past_an_undo_and_redo_of_another_step_lands_where_it_was() {
    let mut buf = Buffer::from_rope("line 0".into());
    let hola = buf.apply(&[Splice::new(0, 0, "hola".into())], None).unwrap().0;
    let enter = buf.apply(&[Splice::new(4, 4, "\n".into())], None).unwrap().0;
    let undone_enter = undo(&mut buf, &[enter]).unwrap();
    let undone_hola = undo(&mut buf, &[hola]).unwrap();

    undo(&mut buf, &[undone_hola]);
    undo(&mut buf, &[undone_enter]);
    assert_eq!(buf.text().to_string(), "hola\nline 0");
}

#[test]
fn an_undo_tree_walked_at_random_gives_each_node_its_text() {
    struct Node {
        parent: usize,
        last: Option<usize>,
        versions: Vec<u64>,
        undone: Vec<u64>,
        text: String,
    }
    fn revert(buf: &mut Buffer, versions: &[u64]) -> Vec<u64> {
        if versions.is_empty() {
            return Vec::new();
        }

        undo(buf, versions).into_iter().collect()
    }

    for seed in 1..30 {
        let mut rng = Rng(0x51af2c7d93e04b18 ^ seed);
        let mut buf = Buffer::from_rope("b".repeat(80).as_str().into());
        let mut nodes = vec![Node {
            parent: 0,
            last: None,
            versions: Vec::new(),
            undone: Vec::new(),
            text: buf.text().to_string(),
        }];
        let mut at = 0;

        for step in 0..400 {
            match rng.next(6) {
                0 | 1 => {
                    let mut versions = Vec::new();

                    for _ in 0..1 + rng.next(3) {
                        versions.extend(buf.apply(&batch(&mut rng, buf.text().len(), 'x'), None).map(|(v, _)| v));
                    }

                    nodes.push(Node {
                        parent: at,
                        last: None,
                        versions,
                        undone: Vec::new(),
                        text: buf.text().to_string(),
                    });

                    let new = nodes.len() - 1;

                    nodes[at].last = Some(new);
                    at = new;
                }
                2 if at != 0 => {
                    nodes[at].undone = revert(&mut buf, &nodes[at].versions.clone());
                    at = nodes[at].parent;
                }
                3 => {
                    if let Some(i) = nodes[at].last {
                        nodes[i].versions = revert(&mut buf, &nodes[i].undone.clone());
                        at = i;
                    }
                }
                _ => {
                    let to = rng.next(nodes.len());
                    let mut up = std::collections::HashSet::new();
                    let mut n = to;

                    while n != 0 {
                        up.insert(n);
                        n = nodes[n].parent;
                    }

                    up.insert(0);

                    let mut lca = at;

                    while !up.contains(&lca) {
                        lca = nodes[lca].parent;
                    }

                    while at != lca {
                        nodes[at].undone = revert(&mut buf, &nodes[at].versions.clone());
                        at = nodes[at].parent;
                    }

                    let mut down = Vec::new();
                    let mut n = to;

                    while n != lca {
                        down.push(n);
                        n = nodes[n].parent;
                    }

                    for i in down.into_iter().rev() {
                        nodes[i].versions = revert(&mut buf, &nodes[i].undone.clone());
                        at = i;
                    }
                }
            }

            assert_eq!(buf.text().to_string(), nodes[at].text, "seed {seed} step {step} at node {at}");
        }
    }
}

fn replay(old: &str, now: &str, edits: &[Edit]) -> String {
    let mut text = old.to_string();

    for edit in edits {
        let old_to = edit.from + edit.removed.len();

        assert_eq!(&text[edit.from..old_to], edit.removed);
        text.replace_range(edit.from..old_to, &now[edit.from..edit.new_to]);
    }

    text
}

#[test]
fn the_edits_of_an_apply_an_undo_or_a_reload_take_the_old_text_to_the_new_one() {
    let mut rng = Rng(0x2545f4914f6cdd1d);
    let mut buf = Buffer::from_rope("hola mundo\nchau mundo\n".into());
    let mut versions = Vec::new();

    for _ in 0..2000 {
        let old = buf.text().to_string();

        let done = match rng.next(4) {
            0 if !versions.is_empty() => buf.undo(&[versions[rng.next(versions.len())]]).unwrap(),
            1 => {
                let mut new = old.clone();

                new.insert_str(rng.next(old.len() + 1), "r\n");
                buf.replace(new.as_bytes()).unwrap()
            }
            _ => buf.apply(&batch(&mut rng, old.len(), 'x'), None),
        };

        let Some((v, edits)) = done else {
            continue;
        };

        versions.push(v);
        assert_eq!(replay(&old, &buf.text().to_string(), &edits), buf.text().to_string());
    }
}

#[test]
fn the_edits_of_a_batch_go_left_to_right_each_on_the_text_the_one_before_left() {
    let mut buf = Buffer::from_rope("abcdef".into());

    let (_, edits) = buf.apply(&[Splice::new(4, 5, "XY".into()), Splice::new(1, 1, "Z".into())], None).unwrap();

    assert_eq!(
        edits,
        vec![Edit { from: 1, removed: String::new(), new_to: 2 }, Edit { from: 5, removed: "e".into(), new_to: 7 },]
    );
    assert_eq!(buf.text().to_string(), "aZbcdXYf");
}
