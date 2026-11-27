use std::collections::HashMap;

use crate::buffer::Buffer;
use crate::pins::Pin;
use crate::splice::{Author, Gravity, Splice};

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

// One to three splices over `len` bytes of ASCII, none overlapping, in any order, inserting `ch`.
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

fn undo(buf: &mut Buffer, versions: &[u64], by: Option<Author>) -> Option<u64> {
    let (splices, back) = buf.inverse(versions).unwrap();
    buf.apply(&splices, by, &back)
}

// Alone, undoing the last few batches gives back the text and every pin that was there, swallowed
// ones too, through undos of undos. A cursor's pin is left out: it moves after text its own author
// puts back where it is, as typing does, and the config sets the selection on an undo anyway.
#[test]
fn alone_an_undo_of_the_last_batches_is_exact() {
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let me = Author::next();
    let mut buf = Buffer::from_rope("b".repeat(300).as_str().into());
    let mut pins: Vec<Pin> = Vec::new();
    let gravities = [Gravity::Left, Gravity::Right, Gravity::Author(me)];
    let snapshot = |buf: &Buffer, pins: &[Pin]| -> (String, HashMap<usize, usize>) {
        let at = pins.iter().enumerate().map(|(i, p)| (i, buf.pins.offset(p))).collect();
        (buf.text.to_string(), at)
    };
    let mut seen = HashMap::from([(0u64, snapshot(&buf, &pins))]);
    let mut checked = 0;
    for _ in 0..3_000 {
        if rng.next(3) == 0 && pins.len() < 300 {
            let len = buf.text.len();
            for _ in 0..1 + rng.next(4) {
                pins.push(buf.pins.add(rng.next(len + 1), gravities[rng.next(3)]));
            }
        }
        let v = if rng.next(4) == 0 && buf.version > 0 {
            let k = 1 + rng.next(buf.version.min(6) as usize);
            let versions: Vec<u64> = (buf.version - k as u64 + 1..=buf.version).collect();
            let (text, at) = &seen[&(buf.version - k as u64)];
            let had = at.len();
            let v = undo(&mut buf, &versions, Some(me));
            assert_eq!(&buf.text.to_string(), text, "undo of {versions:?}");
            for (i, pin) in pins.iter().take(had).enumerate() {
                if !matches!(buf.pins.gravity(pin), Gravity::Author(_)) {
                    assert_eq!(buf.pins.offset(pin), at[&i], "pin {i} after undo of {versions:?}");
                }
            }
            checked += 1;
            v
        } else {
            let batch = batch(&mut rng, buf.text.len(), 'x');
            buf.apply(&batch, [None, Some(me)][rng.next(2)], &[])
        };
        if v.is_some() {
            seen.insert(buf.version, snapshot(&buf, &pins));
        }
    }
    assert!(checked > 500);
}

// With someone else inserting all along, undoing everything of mine leaves exactly what they typed
// on the text I started from.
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
                let len = buf.text.len();
                let batch: Vec<Splice> =
                    batch(&mut rng, len, 'o').into_iter().map(|s| Splice::new(s.p(), s.p(), s.text().into())).collect();
                typed += batch.iter().map(|s| s.text().len()).sum::<usize>();
                buf.apply(&batch, Some(them), &[]);
            } else if let Some(v) = buf.apply(&batch(&mut rng, buf.text.len(), 'm'), Some(me), &[]) {
                mine.push(v);
            }
        }
        undo(&mut buf, &mine, Some(me));
        let text = buf.text.to_string();
        assert!(!text.contains('m'), "seed {seed}: {text}");
        assert_eq!(text.matches('o').count(), typed, "seed {seed}");
        assert_eq!(text.replace('o', ""), base, "seed {seed}");
    }
}

// When they delete too, nothing of mine survives an undo of all of it.
#[test]
fn undoing_all_of_mine_takes_out_all_i_typed() {
    for seed in 1..40 {
        let mut rng = Rng(0x7a3c1f5e9b2d4c68 ^ seed);
        let (me, them) = (Author::next(), Author::next());
        let mut buf = Buffer::from_rope("b".repeat(100).as_str().into());
        let mut mine = Vec::new();
        for _ in 0..60 {
            if rng.next(2) == 0 {
                buf.apply(&batch(&mut rng, buf.text.len(), 'o'), Some(them), &[]);
            } else if let Some(v) = buf.apply(&batch(&mut rng, buf.text.len(), 'm'), Some(me), &[]) {
                mine.push(v);
            }
        }
        undo(&mut buf, &mine, Some(me));
        assert!(!buf.text.to_string().contains('m'), "seed {seed}");
    }
}

#[test]
fn a_pin_moved_by_hand_or_let_go_stays_out() {
    let mut buf = Buffer::from_rope("hola mundo".into());
    let moved = buf.pins.add(6, Gravity::Left);
    let kept = buf.pins.add(7, Gravity::Left);
    let gone = buf.pins.add(8, Gravity::Left);
    let v = buf.apply(&[Splice::new(5, 10, String::new())], None, &[]).unwrap();
    buf.pins.set_offset(&moved, 0);
    let gone_id = gone.id();
    drop(gone);
    let (splices, back) = buf.inverse(&[v]).unwrap();
    assert!(back.iter().any(|b| b.pin == gone_id) || back.len() == 2);
    buf.apply(&splices, None, &back);
    assert_eq!(buf.text.to_string(), "hola mundo");
    assert_eq!(buf.pins.offset(&moved), 0);
    assert_eq!(buf.pins.offset(&kept), 7);
}

#[test]
fn an_undo_of_another_buffer_s_edit_through_a_reload_holds() {
    let mut buf = Buffer::from_rope("uno\ndos\n".into());
    let mark = buf.pins.add(5, Gravity::Left);
    let v = buf.apply(&[Splice::new(4, 8, String::new())], None, &[]).unwrap();
    buf.replace(b"cero\nuno\n").unwrap();
    let (splices, back) = buf.inverse(&[v]).unwrap();
    buf.apply(&splices, None, &back);
    assert_eq!(buf.text.to_string(), "cero\nuno\ndos\n");
    assert_eq!(buf.pins.offset(&mark), 10);
}

#[test]
fn map_follows_the_batches_after_a_version() {
    let mut buf = Buffer::from_rope("hola mundo".into());
    let v = buf.version;
    buf.apply(&[Splice::new(0, 0, "ay ".into())], None, &[]);
    buf.apply(&[Splice::new(2, 2, "!".into())], None, &[]);
    assert_eq!(buf.map(5, v, Gravity::Left), Ok(9));
    assert_eq!(buf.map(0, v, Gravity::Left), Ok(0));
    assert_eq!(buf.map(0, v, Gravity::Right), Ok(4));
}

#[test]
fn forget_drops_the_log_up_to_a_version() {
    let mut buf = Buffer::from_rope("hola".into());
    let a = buf.apply(&[Splice::new(0, 0, "a".into())], None, &[]).unwrap();
    let b = buf.apply(&[Splice::new(0, 0, "b".into())], None, &[]).unwrap();
    buf.forget(a);
    assert_eq!(buf.inverse(&[a]).unwrap_err(), Missing::Forgotten);
    assert_eq!(buf.map(0, 0, Gravity::Left), Err(Missing::Forgotten));
    assert_eq!(buf.map(0, a, Gravity::Right), Ok(1));
    assert!(buf.inverse(&[b]).is_ok());
    assert_eq!(buf.inverse(&[0]).unwrap_err(), Missing::Start);
}

#[test]
fn an_empty_batch_has_no_version_and_an_undo_of_nothing_is_empty() {
    let mut buf = Buffer::from_rope("hola".into());
    assert_eq!(buf.apply(&[], None, &[]), None);
    let v = buf.apply(&[Splice::new(0, 4, String::new())], None, &[]).unwrap();
    buf.apply(&[Splice::new(0, 0, "x".into())], None, &[]);
    let (splices, _) = buf.inverse(&[]).unwrap();
    assert!(splices.is_empty());
    assert!(buf.inverse(&[v]).is_ok());
}


// micro: type, enter, undo the enter, undo the typing, redo both. The redo of the enter goes past an
// undo and a redo of the typing, which cancel out, and lands after it.
#[test]
fn a_redo_past_an_undo_and_redo_of_another_step_lands_where_it_was() {
    let mut buf = Buffer::from_rope("line 0".into());
    let hola = buf.apply(&[Splice::new(0, 0, "hola".into())], None, &[]).unwrap();
    let enter = buf.apply(&[Splice::new(4, 4, "\n".into())], None, &[]).unwrap();
    let undone_enter = undo(&mut buf, &[enter], None).unwrap();
    let undone_hola = undo(&mut buf, &[hola], None).unwrap();
    undo(&mut buf, &[undone_hola], None);
    undo(&mut buf, &[undone_enter], None);
    assert_eq!(buf.text.to_string(), "hola\nline 0");
}

// The undo tree helix.lua keeps, walked at random: steps of a few batches, undo, redo along the last
// child, and jumps to any node through their common ancestor. Wherever it lands, the text is the one
// that node was made with.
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
        undo(buf, versions, None).into_iter().collect()
    }
    for seed in 1..30 {
        let mut rng = Rng(0x51af2c7d93e04b18 ^ seed);
        let mut buf = Buffer::from_rope("b".repeat(80).as_str().into());
        let mut nodes = vec![Node { parent: 0, last: None, versions: Vec::new(), undone: Vec::new(), text: buf.text.to_string() }];
        let mut at = 0;
        for step in 0..400 {
            match rng.next(6) {
                0 | 1 => {
                    let mut versions = Vec::new();
                    for _ in 0..1 + rng.next(3) {
                        versions.extend(buf.apply(&batch(&mut rng, buf.text.len(), 'x'), None, &[]));
                    }
                    nodes.push(Node { parent: at, last: None, versions, undone: Vec::new(), text: buf.text.to_string() });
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
            assert_eq!(buf.text.to_string(), nodes[at].text, "seed {seed} step {step} at node {at}");
        }
    }
}

