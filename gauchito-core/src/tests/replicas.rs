use crate::buffer::{Buffer, Refused};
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

struct Replica {
    buf: Buffer,
    marks: Marks<()>,
    ns: Namespace,
    pins: Vec<MarkId>,
    mine: Vec<u64>,
    sent: Vec<Vec<u8>>,
    got: Vec<usize>,
    at: String,
}

fn text(buf: &Buffer) -> String {
    buf.text().to_string()
}

fn copy_of(source: &Buffer) -> Buffer {
    let mut buf = Buffer::new();

    buf.merge(&source.ops("").unwrap()).unwrap();

    buf
}

fn replica(source: &Buffer, peers: usize) -> Replica {
    let buf = copy_of(source);
    let ns = Namespace::new();
    let mut marks = Marks::default();
    let mut specs = Vec::new();

    for at in 0..=buf.text().len() {
        specs.push(Spec { from: at, to: at, gravity: (Gravity::Left, Gravity::Left), data: None });
        specs.push(Spec { from: at, to: at, gravity: (Gravity::Right, Gravity::Right), data: None });
    }

    let pins = marks.mark(&buf, &ns, specs);
    let at = buf.vector();

    Replica { buf, marks, ns, pins, mine: Vec::new(), sent: Vec::new(), got: vec![0; peers], at }
}

fn batch(rng: &mut Rng, len: usize, ch: char) -> Vec<Splice> {
    let mut cuts: Vec<usize> = (0..2 * (1 + rng.next(3))).map(|_| rng.next(len + 1)).collect();
    let mut out = Vec::new();

    cuts.sort();

    for c in cuts.chunks(2) {
        let q = if rng.next(2) == 0 { c[0] } else { c[1].min(c[0] + 6) };

        out.push(Splice::new(c[0], q, ch.to_string().repeat(rng.next(4))));
    }

    out
}

fn act(rng: &mut Rng, r: &mut Replica, ch: char) {
    if rng.next(4) == 0 && !r.mine.is_empty() {
        let v = r.mine[rng.next(r.mine.len())];

        if let Some((undone, _)) = r.buf.undo(&[v]) {
            r.mine.push(undone);
        }

        return;
    }

    if let Some((v, _)) = r.buf.apply(&batch(rng, r.buf.text().len(), ch)) {
        r.mine.push(v);
    }
}

fn publish(r: &mut Replica) {
    if r.buf.vector() == r.at {
        return;
    }

    r.sent.push(r.buf.ops(&r.at).unwrap());
    r.at = r.buf.vector();
}

fn deliver(replicas: &mut [Replica], to: usize, from: usize) -> bool {
    let next = replicas[to].got[from];

    if to == from || next == replicas[from].sent.len() {
        return false;
    }

    let ops = replicas[from].sent[next].clone();

    if replicas[to].buf.merge(&ops) == Err(Refused::OutOfOrder) {
        return false;
    }

    replicas[to].got[from] += 1;
    replicas[to].at = replicas[to].buf.vector();

    true
}

fn places(r: &Replica) -> Vec<usize> {
    r.marks.marks(&r.buf, &r.ns, &r.pins).unwrap().iter().map(|read| read.from).collect()
}

#[test]
fn replicas_that_merge_the_same_ops_in_any_order_agree() {
    for seed in 1..60 {
        let mut rng = Rng(0x9e3779b97f4a7c15 ^ seed);
        let source = Buffer::from_rope("b".repeat(40).as_str().into());
        let mut replicas: Vec<Replica> = (0..3).map(|_| replica(&source, 3)).collect();
        let letters = ['x', 'y', 'z'];

        for _ in 0..120 {
            let who = rng.next(3);

            match rng.next(3) {
                0 => {
                    act(&mut rng, &mut replicas[who], letters[who]);
                    publish(&mut replicas[who]);
                }
                _ => {
                    deliver(&mut replicas, who, rng.next(3));
                }
            }
        }

        let mut moved = true;

        while moved {
            moved = false;

            for to in 0..3 {
                for from in 0..3 {
                    moved |= deliver(&mut replicas, to, from);
                }
            }
        }

        for r in &replicas[1..] {
            assert_eq!(text(&r.buf), text(&replicas[0].buf), "seed {seed}");
            assert_eq!(places(r), places(&replicas[0]), "seed {seed}");
        }

        for r in &replicas {
            r.buf.check();
        }
    }
}

#[test]
fn a_replica_made_late_from_all_the_ops_agrees() {
    for seed in 1..30 {
        let mut rng = Rng(0x2545f4914f6cdd1d ^ seed);
        let source = Buffer::from_rope("b".repeat(40).as_str().into());
        let mut replicas: Vec<Replica> = (0..2).map(|_| replica(&source, 2)).collect();

        for _ in 0..80 {
            let who = rng.next(2);

            act(&mut rng, &mut replicas[who], ['x', 'y'][who]);
            publish(&mut replicas[who]);

            if rng.next(3) == 0 {
                deliver(&mut replicas, who, 1 - who);
            }
        }

        while deliver(&mut replicas, 0, 1) || deliver(&mut replicas, 1, 0) {}

        let late = copy_of(&replicas[1].buf);

        assert_eq!(text(&late), text(&replicas[0].buf), "seed {seed}");
        assert_eq!(late.ops("").unwrap(), replicas[1].buf.ops("").unwrap(), "seed {seed}");
    }
}

#[test]
fn an_undo_of_mine_after_a_merge_takes_out_only_mine() {
    for seed in 1..40 {
        let mut rng = Rng(0x7a3c1f5e9b2d4c68 ^ seed);
        let base = "b".repeat(60);
        let source = Buffer::from_rope(base.as_str().into());
        let mut replicas: Vec<Replica> = (0..2).map(|_| replica(&source, 2)).collect();
        let mut typed = 0;

        for _ in 0..40 {
            let len = replicas[0].buf.text().len();

            if let Some((v, _)) = replicas[0].buf.apply(&batch(&mut rng, len, 'm')) {
                replicas[0].mine.push(v);
            }

            let len = replicas[1].buf.text().len();
            let theirs: Vec<Splice> = batch(&mut rng, len, 'o')
                .into_iter()
                .map(|s| Splice::new(s.from(), s.from(), s.text().into()))
                .collect();

            typed += theirs.iter().map(|s| s.text().len()).sum::<usize>();
            replicas[1].buf.apply(&theirs);

            for r in replicas.iter_mut() {
                publish(r);
            }

            if rng.next(2) == 0 {
                deliver(&mut replicas, rng.next(2), rng.next(2));
            }
        }

        let mine = replicas[0].mine.clone();

        replicas[0].buf.undo(&mine);
        publish(&mut replicas[0]);

        while deliver(&mut replicas, 0, 1) || deliver(&mut replicas, 1, 0) {}

        for r in &replicas {
            let text = text(&r.buf);

            assert!(!text.contains('m'), "seed {seed}: {text}");
            assert_eq!(text.matches('o').count(), typed, "seed {seed}");
            assert_eq!(text.replace('o', ""), base, "seed {seed}");
        }
    }
}

#[test]
fn two_inserts_at_one_place_land_in_the_same_order_everywhere() {
    let source = Buffer::from_rope("ab".into());
    let mut left = copy_of(&source);
    let mut right = copy_of(&source);
    let from_left = left.vector();
    let from_right = right.vector();

    left.apply(&[Splice::new(1, 1, "LL".into())]);
    right.apply(&[Splice::new(1, 1, "RR".into())]);

    let lefts = left.ops(&from_left).unwrap();
    let rights = right.ops(&from_right).unwrap();

    left.merge(&rights).unwrap();
    right.merge(&lefts).unwrap();

    assert_eq!(text(&left), text(&right));
    assert!(text(&left) == "aLLRRb" || text(&left) == "aRRLLb");
}

#[test]
fn a_merge_answers_the_edits_it_made_to_the_text() {
    let mut source = Buffer::from_rope("hola mundo".into());
    let mut copy = copy_of(&source);
    let since = source.vector();

    source.apply(&[Splice::new(0, 4, "chau".into()), Splice::new(10, 10, "!".into())]);

    let (versions, edits) = copy.merge(&source.ops(&since).unwrap()).unwrap();
    let mut mirror = String::from("hola mundo");

    for e in &edits {
        mirror.replace_range(e.from..e.from + e.removed.len(), &text(&copy)[e.from..e.new_to]);
    }

    assert_eq!(text(&copy), "chau mundo!");
    assert_eq!(mirror, "chau mundo!");
    assert_eq!(versions, [copy.version()]);
}

#[test]
fn ops_merged_twice_change_nothing_the_second_time() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);

    source.apply(&[Splice::new(3, 3, "d".into())]);

    assert_eq!(copy.merge(&source.ops("").unwrap()).unwrap().0.len(), 1);

    let version = copy.version();

    assert_eq!(copy.merge(&source.ops("").unwrap()), Ok((Vec::new(), Vec::new())));
    assert_eq!(copy.version(), version);
    assert_eq!(text(&copy), "abcd");
}

#[test]
fn ops_that_name_what_was_never_merged_are_out_of_order_and_change_nothing() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);

    source.apply(&[Splice::new(3, 3, "d".into())]);

    let skipped = source.vector();
    let (v, _) = source.apply(&[Splice::new(4, 4, "e".into())]).unwrap();
    let typed = source.ops(&skipped).unwrap();
    let late = source.vector();

    source.undo(&[v]);

    assert_eq!(copy.merge(&typed), Err(Refused::OutOfOrder));
    assert_eq!(copy.merge(&source.ops(&late).unwrap()), Err(Refused::OutOfOrder));
    assert_eq!(text(&copy), "abc");
    assert_eq!(Buffer::new().merge(&typed), Err(Refused::OutOfOrder));
}

#[test]
fn bytes_that_are_not_ops_change_nothing() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);
    let since = source.vector();

    source.apply(&[Splice::new(0, 3, "x".into())]);

    let ops = source.ops(&since).unwrap();

    assert_eq!(copy.merge(&ops[..ops.len() - 1]), Err(Refused::Malformed));
    assert_eq!(copy.merge(b"\xff\xff"), Err(Refused::Malformed));
    assert_eq!(text(&copy), "abc");
}

#[test]
fn two_buffers_made_from_the_same_text_are_two_documents() {
    let mut one = Buffer::from_rope("abc".into());
    let mut other = Buffer::from_rope("abc".into());
    let since = one.vector();

    one.apply(&[Splice::new(3, 3, "d".into())]);

    assert_eq!(other.merge(&one.ops(&since).unwrap()), Err(Refused::OutOfOrder));

    other.merge(&one.ops("").unwrap()).unwrap();
    one.merge(&other.ops("").unwrap()).unwrap();

    assert_eq!(text(&one), text(&other));
    assert_eq!(text(&one).len(), 7);
}

#[test]
fn ops_that_cut_inside_a_char_are_refused() {
    let source = Buffer::from_rope("año".into());
    let mut copy = copy_of(&source);
    let mut inside = copy_of(&source);
    let since = inside.vector();

    inside.apply(&[Splice::new(3, 3, "x".into())]);

    let ops = inside.ops(&since).unwrap();
    let at = ops.iter().rposition(|&byte| byte == 2).unwrap();
    let mut bent = ops.clone();

    bent[at] = 1;

    assert_eq!(copy.merge(&bent), Err(Refused::Malformed));
    assert_eq!(copy.merge(&ops).unwrap().0.len(), 1);
    assert_eq!(text(&copy), "añxo");
}

#[test]
fn a_pin_made_in_one_replica_lands_on_the_same_byte_in_another() {
    for seed in 1..40 {
        let mut rng = Rng(0x51a3c9e17b2d4f06 ^ seed);
        let source = Buffer::from_rope("abcdefghijklmnopqrstuvwxyz".into());
        let mut replicas: Vec<Replica> = (0..2).map(|_| replica(&source, 2)).collect();

        for _ in 0..30 {
            let who = rng.next(2);

            act(&mut rng, &mut replicas[who], ['X', 'Y'][who]);
            publish(&mut replicas[who]);
        }

        let len = replicas[0].buf.text().len();
        let at = rng.next(len + 1);
        let left = replicas[0].buf.pin(at, Gravity::Left);
        let right = replicas[0].buf.pin(at, Gravity::Right);

        assert_eq!(replicas[0].buf.place(&left), Ok(at), "seed {seed}");
        assert_eq!(replicas[0].buf.place(&right), Ok(at), "seed {seed}");

        while deliver(&mut replicas, 0, 1) || deliver(&mut replicas, 1, 0) {}

        for pin in [&left, &right] {
            assert_eq!(replicas[1].buf.place(pin), replicas[0].buf.place(pin), "seed {seed}");
        }
    }
}

#[test]
fn a_pin_on_what_was_never_merged_or_that_is_not_one_is_refused() {
    let mut source = Buffer::from_rope("año".into());
    let copy = copy_of(&source);

    source.apply(&[Splice::new(4, 4, "!".into())]);

    assert_eq!(copy.place(&source.pin(5, Gravity::Left)), Err(Refused::OutOfOrder));
    assert_eq!(copy.place(&source.pin(4, Gravity::Left)), Ok(4));
    assert_eq!(copy.place(&source.pin(0, Gravity::Left)), Ok(0));
    assert_eq!(copy.place(&source.pin(4, Gravity::Right)), Err(Refused::OutOfOrder));
    assert_eq!(copy.place(""), Err(Refused::Malformed));
    assert_eq!(copy.place("somewhere"), Err(Refused::Malformed));

    let mut bent = source.pin(1, Gravity::Right);

    bent.pop();
    bent.push('2');
    assert_eq!(copy.place(&bent), Err(Refused::Malformed));
}

#[test]
fn each_op_a_merge_takes_in_is_a_batch_an_undo_can_name() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);
    let since = source.vector();

    source.apply(&[Splice::new(0, 0, "1".into())]);
    source.apply(&[Splice::new(4, 4, "2".into())]);

    let (versions, _) = copy.merge(&source.ops(&since).unwrap()).unwrap();

    assert_eq!(versions.len(), 2);
    copy.undo(&[versions[0]]);
    assert_eq!(text(&copy), "abc2");
    source.merge(&copy.ops("").unwrap()).unwrap();
    assert_eq!(text(&source), "abc2");
}

fn sync(one: &mut Buffer, other: &mut Buffer) {
    let for_other = one.ops(&other.vector()).unwrap();
    let for_one = other.ops(&one.vector()).unwrap();

    other.merge(&for_other).unwrap();
    one.merge(&for_one).unwrap();
}

#[test]
fn two_replicas_that_swap_what_the_other_s_vector_lacks_agree() {
    for seed in 1..40 {
        let mut rng = Rng(seed);
        let source = Buffer::from_rope("xxxxxxxxxxxxx".into());
        let mut replicas = [copy_of(&source), copy_of(&source), copy_of(&source)];

        for _ in 0..30 {
            let r = rng.next(3);
            let len = replicas[r].text().len();

            replicas[r].apply(&batch(&mut rng, len, ['a', 'b', 'c'][r]));

            if rng.next(3) == 0 {
                let (a, b) = (rng.next(3), rng.next(3));

                if a != b {
                    let [one, other] = replicas.get_disjoint_mut([a, b]).unwrap();

                    sync(one, other);
                }
            }
        }

        let [a, b, c] = &mut replicas;

        sync(a, b);
        sync(b, c);
        sync(a, b);

        assert_eq!(text(a), text(b), "seed {seed}");
        assert_eq!(text(b), text(c), "seed {seed}");
        assert_eq!(a.vector(), b.vector(), "seed {seed}");
        assert_eq!(b.vector(), c.vector(), "seed {seed}");
        assert_eq!(a.ops(&b.vector()).unwrap(), Vec::<u8>::new(), "seed {seed}");
    }
}

#[test]
fn a_vector_says_what_a_buffer_has_and_changes_with_every_op() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);
    let empty = Buffer::new();

    assert_eq!(empty.vector(), "");
    assert_eq!(copy.vector(), source.vector());

    let before = source.vector();
    let (v, _) = source.apply(&[Splice::new(0, 0, "1".into())]).unwrap();

    assert_ne!(source.vector(), before);

    source.undo(&[v]);
    assert_ne!(source.vector(), before);
    assert_eq!(source.ops("not a vector"), Err(Refused::Malformed));

    copy.merge(&source.ops(&copy.vector()).unwrap()).unwrap();
    assert_eq!(copy.vector(), source.vector());
    assert_eq!(text(&copy), "abc");
}

#[test]
fn the_ops_of_one_replica_are_merged_in_the_order_it_made_them() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);
    let start = source.vector();

    source.apply(&[Splice::new(0, 0, "1".into())]);

    let first = source.vector();

    source.apply(&[Splice::new(4, 4, "2".into())]);

    assert_eq!(copy.merge(&source.ops(&first).unwrap()), Err(Refused::OutOfOrder));
    assert_eq!(text(&copy), "abc");

    copy.merge(&source.ops(&start).unwrap()).unwrap();
    assert_eq!(text(&copy), "1abc2");
}

#[test]
fn a_buffer_that_starts_empty_has_no_op_until_it_is_edited() {
    let mut empty = Buffer::new();
    let mut other = Buffer::new();

    assert_eq!(empty.ops("").unwrap(), Vec::<u8>::new());
    assert_eq!(empty.undo(&[0]), None);

    let (typed, _) = empty.apply(&[Splice::new(0, 0, "a".into())]).unwrap();

    other.merge(&empty.ops("").unwrap()).unwrap();
    empty.undo(&[0, typed]);
    other.merge(&empty.ops(&other.vector()).unwrap()).unwrap();

    assert_eq!(text(&other), "");
}

#[test]
fn a_batch_has_the_same_name_in_every_replica() {
    let mut source = Buffer::from_rope("abc".into());
    let mut copy = copy_of(&source);
    let since = source.vector();
    let (typed, _) = source.apply(&[Splice::new(3, 3, "1".into())]).unwrap();
    let op = source.name_of(typed).unwrap();

    assert_eq!(copy.version_of(&op), Err(Refused::OutOfOrder));
    assert_eq!(copy.version_of("abc"), Err(Refused::Malformed));

    let (versions, _) = copy.merge(&source.ops(&since).unwrap()).unwrap();

    assert_eq!(copy.version_of(&op), Ok(versions[0]));
    assert_eq!(copy.name_of(versions[0]), Some(op));
    assert_eq!(source.version_of(&source.name_of(1).unwrap()), Ok(1));
    assert_eq!(source.name_of(0), None);
    assert_eq!(Buffer::new().name_of(0), None);
}

#[test]
fn the_text_a_buffer_starts_with_is_its_first_op_and_an_empty_buffer_has_none() {
    let source = Buffer::from_rope("abc".into());
    let copy = copy_of(&source);

    assert_eq!(Buffer::new().version(), 0);
    assert_eq!(Buffer::from_rope("".into()).version(), 0);
    assert_eq!(source.version(), 1);
    assert_eq!(copy.version(), 1);
    assert_eq!(copy.vector(), source.vector());
    assert_eq!(copy.name_of(1), source.name_of(1));
}

#[test]
fn a_pin_before_or_after_a_char_of_several_bytes_lands_on_it() {
    let source = Buffer::from_rope("año €!".into());
    let copy = copy_of(&source);

    for at in [0, 1, 3, 4, 5, 8, 9] {
        for gravity in [Gravity::Left, Gravity::Right] {
            assert_eq!(copy.place(&source.pin(at, gravity)), Ok(at), "{at} {gravity:?}");
        }
    }
}

#[test]
fn a_batch_answers_the_same_edits_where_it_is_made_and_where_it_is_merged() {
    let mut source = Buffer::from_rope("abcdef".into());
    let mut copy = copy_of(&source);
    let since = source.vector();
    let (_, made) = source.apply(&[Splice::new(3, 3, "X".into()), Splice::new(3, 5, "Y".into())]).unwrap();
    let (_, merged) = copy.merge(&source.ops(&since).unwrap()).unwrap();

    assert_eq!(text(&source), "abcXYf");
    assert_eq!(made, [Edit { from: 3, removed: "de".into(), new_to: 5 }]);
    assert_eq!(merged, made);
}

#[test]
fn a_text_typed_elsewhere_inside_a_cut_lands_after_the_text_put_in_before_that_cut() {
    let source = Buffer::from_rope("abcd".into());
    let mut here = copy_of(&source);
    let mut there = copy_of(&source);
    let (from_here, from_there) = (here.vector(), there.vector());

    here.apply(&[Splice::new(0, 2, "J".into()), Splice::new(2, 4, String::new())]);
    there.apply(&[Splice::new(3, 3, "Z".into())]);

    let (ours, theirs) = (here.ops(&from_here).unwrap(), there.ops(&from_there).unwrap());

    here.merge(&theirs).unwrap();
    there.merge(&ours).unwrap();

    assert_eq!(text(&here), "JZ");
    assert_eq!(text(&there), "JZ");
}
