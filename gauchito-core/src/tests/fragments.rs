use std::collections::{HashMap, HashSet};

use super::{Fragments, shown_at};
use crate::buffer::Buffer;
use crate::marks::{MarkId, Marks, Namespace, Spec};
use crate::splice::{Edit, Gravity, Splice};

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

impl Fragments {
    pub(crate) fn check(&self, out: &HashSet<u64>) {
        let ids = self.seq.ids();
        let mut shown = 0;
        let mut hidden = 0;
        let mut last = None;

        for &id in &ids {
            let f = self.seq.get(id);

            assert!(f.len > 0, "no fragment is empty");
            assert_eq!(f.visible, shown_at(f, u64::MAX, out), "a fragment shows when the log says it does");
            assert_eq!(self.by_char.get(&(f.insert, f.start)), Some(&id), "a fragment is found by its first byte");

            if f.visible {
                shown += f.len;
            } else {
                hidden += f.len;
            }
        }

        for (&(insert, start), &id) in &self.by_char {
            let follows = match last {
                Some((before, end)) if before == insert => end,
                _ => 0,
            };

            assert_eq!(start, follows, "the fragments of an insert hold every byte of it, in order");
            last = Some((insert, start + self.seq.get(id).len));
        }

        assert_eq!(self.by_char.len(), ids.len(), "the index holds the fragments and nothing else");
        assert_eq!(self.visible.len(), shown, "the shown rope holds the bytes of the fragments that show");
        assert_eq!(self.hidden.len(), hidden, "the hidden rope holds the bytes of the ones that don't");
    }
}

fn place_of(marks: &Marks<()>, buf: &Buffer, ns: &Namespace, pin: MarkId) -> usize {
    marks.marks(buf, ns, &[pin]).unwrap()[0].from
}

fn pin(marks: &mut Marks<()>, buf: &Buffer, ns: &Namespace, at: usize, gravity: Gravity) -> MarkId {
    marks.mark(buf, ns, vec![Spec { from: at, to: at, gravity: (gravity, gravity), data: None }])[0]
}

fn undo(buf: &mut Buffer, versions: &[u64]) -> Option<u64> {
    buf.undo(versions).map(|(v, _)| v)
}

#[test]
fn alone_an_undo_of_the_last_batches_is_exact() {
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let mut buf = Buffer::from_rope("b".repeat(300).as_str().into());
    let ns = Namespace::new();
    let mut marks = Marks::default();
    let mut pins: Vec<(MarkId, Gravity)> = Vec::new();
    let gravities = [Gravity::Left, Gravity::Right];
    let snapshot = |marks: &Marks<()>, buf: &Buffer, pins: &[(MarkId, Gravity)]| -> (String, HashMap<usize, usize>) {
        let at = pins.iter().enumerate().map(|(i, &(p, _))| (i, place_of(marks, buf, &ns, p))).collect();
        (buf.text().to_string(), at)
    };
    let start = buf.version();
    let mut seen = HashMap::from([(start, snapshot(&marks, &buf, &pins))]);
    let mut checked = 0;

    for step in 0..3_000 {
        if rng.next(3) == 0 && pins.len() < 300 {
            let len = buf.text().len();

            for _ in 0..1 + rng.next(4) {
                let (at, gravity) = (rng.next(len + 1), gravities[rng.next(2)]);

                pins.push((pin(&mut marks, &buf, &ns, at, gravity), gravity));
            }
        }

        let v = if rng.next(4) == 0 && buf.version() > start {
            let k = 1 + rng.next((buf.version() - start).min(6) as usize);
            let versions: Vec<u64> = (buf.version() - k as u64 + 1..=buf.version()).collect();
            let (text, at) = &seen[&(buf.version() - k as u64)];
            let had = at.len();
            let v = undo(&mut buf, &versions);
            assert_eq!(&buf.text().to_string(), text, "undo of {versions:?}");
            for (i, &(pin, _)) in pins.iter().take(had).enumerate() {
                assert_eq!(place_of(&marks, &buf, &ns, pin), at[&i], "pin {i} after undo of {versions:?}");
            }
            checked += 1;
            v
        } else {
            let batch = batch(&mut rng, buf.text().len(), 'x');

            buf.apply(&batch).map(|(v, _)| v)
        };

        if v.is_some() {
            seen.insert(buf.version(), snapshot(&marks, &buf, &pins));
        }

        if step % 16 == 0 {
            buf.check();
        }
    }

    assert!(checked > 500);
}

#[test]
fn undoing_all_of_mine_keeps_every_insert_of_theirs() {
    for seed in 1..40 {
        let mut rng = Rng(0x2545f4914f6cdd1d ^ seed);
        let base = "b".repeat(100);
        let mut buf = Buffer::from_rope(base.as_str().into());
        let mut mine = Vec::new();
        let mut typed = 0;

        for _ in 0..60 {
            if rng.next(2) == 0 {
                let len = buf.text().len();
                let batch: Vec<Splice> = batch(&mut rng, len, 'o')
                    .into_iter()
                    .map(|s| Splice::new(s.from(), s.from(), s.text().into()))
                    .collect();

                typed += batch.iter().map(|s| s.text().len()).sum::<usize>();
                buf.apply(&batch);
            } else if let Some((v, _)) = buf.apply(&batch(&mut rng, buf.text().len(), 'm')) {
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
        let mut buf = Buffer::from_rope("b".repeat(100).as_str().into());
        let mut mine = Vec::new();

        for _ in 0..60 {
            if rng.next(2) == 0 {
                buf.apply(&batch(&mut rng, buf.text().len(), 'o'));
            } else if let Some((v, _)) = buf.apply(&batch(&mut rng, buf.text().len(), 'm')) {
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
    let mut marks = Marks::default();
    let kept = pin(&mut marks, &buf, &ns, 7, Gravity::Left);
    let gone = pin(&mut marks, &buf, &ns, 8, Gravity::Left);
    let v = buf.apply(&[Splice::new(5, 10, String::new())]).unwrap().0;

    marks.unmark(&ns, &[gone]).unwrap();
    buf.undo(&[v]);
    assert_eq!(buf.text().to_string(), "hola mundo");
    assert_eq!(place_of(&marks, &buf, &ns, kept), 7);
    assert!(marks.marks(&buf, &ns, &[gone]).is_err());
}

#[test]
fn an_undo_of_another_buffer_s_edit_through_a_reload_holds() {
    let mut buf = Buffer::from_rope("uno\ndos\n".into());
    let ns = Namespace::new();
    let mut marks = Marks::default();
    let mark = pin(&mut marks, &buf, &ns, 5, Gravity::Left);
    let v = buf.apply(&[Splice::new(4, 8, String::new())]).unwrap().0;

    buf.replace(b"cero\nuno\n").unwrap();
    buf.undo(&[v]);
    assert_eq!(buf.text().to_string(), "cero\nuno\ndos\n");
    assert_eq!(place_of(&marks, &buf, &ns, mark), 10);
}

#[test]
fn map_follows_the_batches_after_a_version() {
    let mut buf = Buffer::from_rope("hola mundo".into());
    let v = buf.version();

    buf.apply(&[Splice::new(0, 0, "ay ".into())]);
    buf.apply(&[Splice::new(2, 2, "!".into())]);
    assert_eq!(buf.map(5, v, Gravity::Left), 9);
    assert_eq!(buf.map(0, v, Gravity::Left), 0);
    assert_eq!(buf.map(0, v, Gravity::Right), 4);
}

#[test]
fn the_text_a_buffer_starts_with_is_a_batch_an_undo_takes_out() {
    let mut buf = Buffer::from_rope("hola".into());

    buf.apply(&[Splice::new(2, 2, "X".into())]);

    let (undone, _) = buf.undo(&[1]).unwrap();

    assert_eq!(buf.text().to_string(), "X");
    buf.undo(&[undone]);
    assert_eq!(buf.text().to_string(), "hoXla");
}

#[test]
fn an_empty_batch_has_no_version_and_an_undo_of_nothing_is_empty() {
    let mut buf = Buffer::from_rope("hola".into());

    assert_eq!(buf.apply(&[]), None);

    let v = buf.apply(&[Splice::new(0, 4, String::new())]).unwrap().0;

    buf.apply(&[Splice::new(0, 0, "x".into())]);
    assert_eq!(buf.undo(&[]), None);
    assert!(buf.undo(&[v]).is_some());
}

#[test]
fn a_redo_past_an_undo_and_redo_of_another_step_lands_where_it_was() {
    let mut buf = Buffer::from_rope("line 0".into());
    let hola = buf.apply(&[Splice::new(0, 0, "hola".into())]).unwrap().0;
    let enter = buf.apply(&[Splice::new(4, 4, "\n".into())]).unwrap().0;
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
                        versions.extend(buf.apply(&batch(&mut rng, buf.text().len(), 'x')).map(|(v, _)| v));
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
            0 if !versions.is_empty() => buf.undo(&[versions[rng.next(versions.len())]]),
            1 => {
                let mut new = old.clone();

                new.insert_str(rng.next(old.len() + 1), "r\n");
                buf.replace(new.as_bytes()).unwrap()
            }
            _ => buf.apply(&batch(&mut rng, old.len(), 'x')),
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

    let (_, edits) = buf.apply(&[Splice::new(4, 5, "XY".into()), Splice::new(1, 1, "Z".into())]).unwrap();

    assert_eq!(
        edits,
        vec![Edit { from: 1, removed: String::new(), new_to: 2 }, Edit { from: 5, removed: "e".into(), new_to: 7 },]
    );
    assert_eq!(buf.text().to_string(), "aZbcdXYf");
}

#[test]
fn a_position_mapped_from_a_version_lands_where_a_mark_made_then_is_now() {
    let gravities = [Gravity::Left, Gravity::Right];
    let mut checked = 0;
    let mut past_an_undo = 0;

    for seed in 1..80u64 {
        let mut rng = Rng(0x2545f4914f6cdd1d ^ seed);
        let mut buf = Buffer::from_rope("b".repeat(30).as_str().into());
        let mut other = Buffer::new();
        let ns = Namespace::new();
        let mut marks = Marks::default();
        let mut held: Vec<(u64, usize, Gravity, MarkId)> = Vec::new();
        let mut versions = Vec::new();
        let mut undos = 0;

        other.merge(&buf.ops(None)).unwrap();

        for round in 0..50 {
            let len = buf.text().len();
            let (pos, gravity) = (rng.next(len + 1), gravities[rng.next(2)]);

            held.push((buf.version(), pos, gravity, pin(&mut marks, &buf, &ns, pos, gravity)));

            match rng.next(5) {
                0 | 1 if !versions.is_empty() => {
                    let v = versions[rng.next(versions.len())];

                    versions.extend(undo(&mut buf, &[v]));
                    undos += 1;
                }
                2 => {
                    let at = rng.next(other.text().len() + 1);

                    other.apply(&[Splice::new(at, at, "o".repeat(1 + rng.next(2)))]);
                    buf.merge(&other.ops_past(&buf.vector()).unwrap()).unwrap();
                    other.merge(&buf.ops_past(&other.vector()).unwrap()).unwrap();
                }
                3 => {
                    let p = rng.next(len + 1);
                    let q = (p + rng.next(4)).min(len);

                    versions.extend(buf.apply(&[Splice::new(p, q, String::new())]).map(|(v, _)| v));
                }
                _ => {
                    let at = rng.next(len + 1);

                    versions.extend(buf.apply(&[Splice::new(at, at, "x".repeat(1 + rng.next(2)))]).map(|(v, _)| v));
                }
            }

            buf.check();

            for &(v, pos, gravity, id) in &held {
                let now = place_of(&marks, &buf, &ns, id);

                assert_eq!(buf.map(pos, v, gravity), now, "seed {seed} round {round}: {pos} of {v} {gravity:?}");
                checked += 1;
                past_an_undo += usize::from(undos > 0);
            }
        }
    }

    assert!(checked > 50_000 && past_an_undo > 20_000, "{checked} {past_an_undo}");
}
