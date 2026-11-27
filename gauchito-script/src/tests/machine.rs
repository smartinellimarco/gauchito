// The file machine: every editor process, the disk and anyone else, as one model whose reachable
// states are all checked. A peer is the host and a config that keeps its file's stamp, the version
// it saved and the change it was last told. The kernel is a black box: a rename is atomic, a sync
// makes a file whole, and a stamp sees every write.

use super::*;
use std::collections::{BTreeMap, HashMap, VecDeque};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Who {
    Peer(usize),
    Outsider,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct File {
    ino: u16,
    mtime: u16,
    content: u16,
    whole: bool,
    by: Who,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Step {
    Check,
    Backup,
    Recheck,
    Create,
    Sync,
    Stamp,
    Drop,
    Restore,
    Stat,
    Read,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Snap {
    text: u16,
    version: u16,
    expected: Option<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Op {
    save: bool,
    force: bool,
    step: Step,
    snap: Option<Snap>,
    backup: Option<File>,
    ino: Option<u16>,
    wrote: Option<u16>,
    stamp: Option<Option<u16>>,
    read: Option<(u16, bool)>,
    was: Who,
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct Peer {
    text: u16,
    half: bool,
    version: u16,
    saved: u16,
    stamp: Option<u16>,
    reported: Option<Option<u16>>,
    asking: bool,
    pending: bool,
    ops: Vec<Op>,
    used: [u8; 4],
}

#[derive(Clone, PartialEq, Eq, Hash, Debug)]
struct World {
    path: Option<File>,
    orphans: Vec<File>,
    last_by: Who,
    latest: Option<u16>,
    peers: Vec<Peer>,
    next: u16,
    outsider: u8,
    fails: u8,
    lock: Option<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Action {
    Edit(usize),
    Save(usize, bool),
    Reload(usize),
    Step(usize, usize, bool),
    Ask(usize),
    Event(usize),
    InPlace,
    RenameOver,
    Delete,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Rule {
    // 3: the newest whole content is always somewhere on disk.
    Unrecoverable,
    // 3: at rest, the file is whole and holds the newest content.
    NotWhole,
    // 4: a save only destroys what its buffer read, wrote, or was forced over.
    Lost,
    // 4: at rest, every change on disk was told.
    Silent,
    // 5: a clean buffer whose stamp matches the disk holds what the disk holds.
    Stale,
    // 2: a buffer never holds a half-written file.
    HalfRead,
    // 6: nothing loops in place.
    Spin,
    // A process is never told about, or refused by, its own write.
    OwnReported,
    OwnRefused,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Answer {
    Ok,
    Refused,
    Missing,
    Failed,
}

#[derive(Clone, Copy)]
struct Design {
    turn: bool,
    recheck: bool,
    saved_snapshot: bool,
    restore: bool,
    sync_before_drop: bool,
    stamp_before_read: bool,
    stamp_through_handle: bool,
    reported: bool,
    changed_takes_turn: bool,
    recheck_after_turn: bool,
    remove_partial: bool,
    lock: bool,
}

const BUILT: Design = Design {
    turn: true,
    recheck: true,
    saved_snapshot: true,
    restore: true,
    sync_before_drop: true,
    stamp_before_read: true,
    stamp_through_handle: true,
    reported: true,
    changed_takes_turn: true,
    recheck_after_turn: true,
    remove_partial: true,
    lock: true,
};

#[derive(Clone, Copy)]
struct Model {
    design: Design,
    peers: usize,
    // edits, saves, forced saves, reloads, per peer
    budget: [u8; 4],
    outsider: u8,
    fails: u8,
    gaps: bool,
}

impl Model {
    fn start(&self) -> World {
        let peer = Peer {
            text: 1,
            half: false,
            version: 0,
            saved: 0,
            stamp: Some(1),
            reported: None,
            asking: false,
            pending: false,
            ops: vec![],
            used: [0; 4],
        };
        World {
            path: Some(File {
                ino: 1,
                mtime: 1,
                content: 1,
                whole: true,
                by: Who::Outsider,
            }),
            orphans: vec![],
            last_by: Who::Outsider,
            latest: Some(1),
            peers: vec![peer; self.peers],
            next: 1,
            outsider: 0,
            fails: 0,
            lock: None,
        }
    }

    fn actions(&self, w: &World) -> Vec<Action> {
        let mut out = vec![];
        for (p, peer) in w.peers.iter().enumerate() {
            let has = |i: usize| peer.used[i] < self.budget[i];
            if has(0) {
                out.push(Action::Edit(p));
            }
            // A config never asks for a write while its last one hasn't answered.
            let writing = peer.ops.iter().any(|o| o.save);
            if has(1) && !writing {
                out.push(Action::Save(p, false));
            }
            if has(2) && !writing {
                out.push(Action::Save(p, true));
            }
            if has(3) {
                out.push(Action::Reload(p));
            }
            for (i, op) in peer.ops.iter().enumerate() {
                if self.design.turn && i > 0 {
                    break;
                }
                if op.snap.is_some() && w.lock.is_some_and(|l| l != p) {
                    continue;
                }
                out.push(Action::Step(p, i, false));
                if op.step == Step::Create && w.fails < self.fails {
                    out.push(Action::Step(p, i, true));
                }
            }
            if !peer.asking {
                out.push(Action::Ask(p));
            }
            if peer.asking && peer.pending {
                out.push(Action::Event(p));
            }
        }
        if w.outsider < self.outsider {
            // The known gap: a write by someone else while a save holds the name is lost.
            let ours = |f: File, restoring: bool| {
                w.peers.iter().flat_map(|p| &p.ops).any(|o| {
                    o.ino == Some(f.ino)
                        && o.stamp.is_none()
                        && (!restoring || o.step == Step::Restore)
                })
            };
            let missing = w.path.is_none()
                && w.peers
                    .iter()
                    .flat_map(|p| &p.ops)
                    .any(|o| o.backup.is_some());
            let held = |restoring: bool| missing || w.path.is_some_and(|f| ours(f, restoring));
            if self.gaps || !held(true) {
                out.push(Action::RenameOver);
            }
            if self.gaps || !held(false) {
                out.push(Action::InPlace);
            }
            if w.path.is_some() && (self.gaps || !held(true)) {
                out.push(Action::Delete);
            }
        }
        out
    }

    fn apply(&self, w: &World, a: Action) -> (World, Vec<Rule>, Option<Answer>) {
        let mut w = w.clone();
        let mut broken = vec![];
        let mut answer = None;
        match a {
            Action::Edit(p) => {
                let c = fresh(&mut w);
                let peer = &mut w.peers[p];
                peer.used[0] += 1;
                peer.text = c;
                peer.half = false;
                peer.version += 1;
            }
            Action::Save(p, force) => {
                let peer = &mut w.peers[p];
                peer.used[if force { 2 } else { 1 }] += 1;
                let snap = snap(peer);
                peer.ops.push(op(true, force, Step::Check, Some(snap)));
            }
            Action::Reload(p) => {
                let peer = &mut w.peers[p];
                peer.used[3] += 1;
                let first = if self.design.stamp_before_read {
                    Step::Stat
                } else {
                    Step::Read
                };
                peer.ops.push(op(false, false, first, None));
            }
            Action::Step(p, i, fail) => answer = self.step(&mut w, p, i, fail, &mut broken),
            Action::Ask(p) => {
                let busy = !w.peers[p].ops.is_empty();
                if reportable(self, &w, p) && !(self.design.changed_takes_turn && busy) {
                    self.report(&mut w, p, &mut broken);
                } else {
                    w.peers[p].asking = true;
                }
            }
            Action::Event(p) => {
                w.peers[p].pending = false;
                let busy = !w.peers[p].ops.is_empty();
                if !(self.design.changed_takes_turn && busy) && reportable(self, &w, p) {
                    self.report(&mut w, p, &mut broken);
                    w.peers[p].asking = false;
                }
            }
            Action::InPlace => {
                w.outsider += 1;
                let (c, g) = (fresh(&mut w), fresh(&mut w));
                let ino = match w.path {
                    Some(f) => f.ino,
                    None => fresh(&mut w),
                };
                w.path = Some(File {
                    ino,
                    mtime: g,
                    content: c,
                    whole: true,
                    by: Who::Outsider,
                });
                w.latest = Some(c);
                touch(&mut w, Who::Outsider);
            }
            Action::RenameOver => {
                w.outsider += 1;
                let (c, g, ino) = (fresh(&mut w), fresh(&mut w), fresh(&mut w));
                w.path = Some(File {
                    ino,
                    mtime: g,
                    content: c,
                    whole: true,
                    by: Who::Outsider,
                });
                w.latest = Some(c);
                touch(&mut w, Who::Outsider);
            }
            Action::Delete => {
                w.outsider += 1;
                w.path = None;
                w.latest = None;
                touch(&mut w, Who::Outsider);
            }
        }
        (w, broken, answer)
    }

    fn step(
        &self,
        w: &mut World,
        p: usize,
        i: usize,
        fail: bool,
        broken: &mut Vec<Rule>,
    ) -> Option<Answer> {
        let d = self.design;
        let mut o = w.peers[p].ops[i];
        if o.snap.is_none() {
            o.snap = Some(snap(&w.peers[p]));
            if d.lock {
                w.peers[p].ops[i] = o;
                return None;
            }
        }
        if d.lock && w.lock.is_none() {
            w.lock = Some(p);
            w.peers[p].ops[i] = o;
            return None;
        }
        let s = o.snap.unwrap();
        let mtime = w.path.map(|f| f.mtime);
        let next = match o.step {
            Step::Check if !o.force && mtime != s.expected => {
                own_refused(w, w.path, p, broken);
                return self.end(w, p, i, Answer::Refused);
            }
            Step::Check if w.path.is_some() => Step::Backup,
            Step::Check => Step::Create,
            Step::Backup => {
                let Some(f) = w.path.take() else {
                    return self.end(w, p, i, Answer::Failed);
                };
                o.backup = Some(f);
                touch(w, Who::Peer(p));
                if d.recheck && !o.force {
                    Step::Recheck
                } else {
                    Step::Create
                }
            }
            Step::Recheck if o.backup.map(|f| f.mtime) != s.expected => {
                own_refused(w, o.backup, p, broken);
                if let Some(f) = w.path {
                    destroy(&o, f, broken);
                }
                w.path = o.backup.take();
                touch(w, Who::Peer(p));
                w.peers[p].ops[i] = o;
                return self.end(w, p, i, Answer::Refused);
            }
            Step::Recheck => Step::Create,
            Step::Create => {
                o.was = w.last_by;
                if let Some(f) = w.path {
                    destroy(&o, f, broken);
                }
                let (ino, g) = (fresh(w), fresh(w));
                w.path = Some(File {
                    ino,
                    mtime: g,
                    content: s.text,
                    whole: false,
                    by: Who::Peer(p),
                });
                o.ino = Some(ino);
                o.wrote = Some(g);
                touch(w, Who::Peer(p));
                match (fail, d.sync_before_drop) {
                    (true, _) => Step::Restore,
                    (false, true) => Step::Sync,
                    (false, false) => Step::Drop,
                }
            }
            Step::Sync => {
                let backups = w
                    .peers
                    .iter_mut()
                    .flat_map(|p| p.ops.iter_mut().filter_map(|o| o.backup.as_mut()));
                let files = w.path.iter_mut().chain(w.orphans.iter_mut()).chain(backups);
                for f in files.filter(|f| Some(f.ino) == o.ino) {
                    f.whole = true;
                    w.latest = Some(f.content);
                }
                Step::Stamp
            }
            Step::Stamp => {
                let mine = w.path.filter(|f| Some(f.ino) == o.ino).map(|f| f.mtime);
                o.stamp = Some(if d.stamp_through_handle {
                    mine.or(o.wrote)
                } else {
                    mtime
                });
                if d.sync_before_drop {
                    Step::Drop
                } else {
                    return self.done(w, p, i, o);
                }
            }
            Step::Drop => {
                if let Some(f) = o.backup.take() {
                    destroy(&o, f, broken);
                }
                if d.sync_before_drop {
                    return self.done(w, p, i, o);
                } else {
                    Step::Sync
                }
            }
            Step::Restore => {
                if let Some(b) = o.backup.take() {
                    if d.restore {
                        if let Some(f) = w.path.filter(|f| Some(f.ino) != o.ino) {
                            destroy(&o, f, broken);
                        }
                        w.path = Some(b);
                        touch(w, Who::Peer(p));
                    } else {
                        w.orphans.push(b);
                    }
                } else if d.remove_partial && w.path.is_some_and(|f| Some(f.ino) == o.ino) {
                    w.path = None;
                    touch(w, o.was);
                }
                w.peers[p].ops[i] = o;
                return self.end(w, p, i, Answer::Failed);
            }
            Step::Stat if mtime.is_none() && o.read.is_none() => {
                return self.end(w, p, i, Answer::Missing);
            }
            Step::Stat => {
                o.stamp = Some(mtime);
                if o.read.is_some() {
                    return self.reloaded(w, p, i, o);
                } else {
                    Step::Read
                }
            }
            Step::Read if w.path.is_none() => return self.end(w, p, i, Answer::Failed),
            Step::Read => {
                o.read = w.path.map(|f| (f.content, f.whole));
                if o.stamp.is_some() {
                    return self.reloaded(w, p, i, o);
                } else {
                    Step::Stat
                }
            }
        };
        o.step = next;
        w.peers[p].ops[i] = o;
        None
    }

    fn done(&self, w: &mut World, p: usize, i: usize, o: Op) -> Option<Answer> {
        let peer = &mut w.peers[p];
        peer.stamp = o.stamp.unwrap();
        peer.saved = if self.design.saved_snapshot {
            o.snap.unwrap().version
        } else {
            peer.version
        };
        self.end(w, p, i, Answer::Ok)
    }

    fn reloaded(&self, w: &mut World, p: usize, i: usize, o: Op) -> Option<Answer> {
        let peer = &mut w.peers[p];
        let (content, whole) = o.read.unwrap();
        if content != peer.text {
            peer.text = content;
            peer.version += 1;
        }
        peer.half = !whole;
        peer.saved = peer.version;
        peer.stamp = o.stamp.unwrap();
        self.end(w, p, i, Answer::Ok)
    }

    fn end(&self, w: &mut World, p: usize, i: usize, answer: Answer) -> Option<Answer> {
        w.peers[p].ops.remove(i);
        w.lock = None;
        if self.design.recheck_after_turn {
            w.peers[p].pending = true;
        }
        Some(answer)
    }

    fn report(&self, w: &mut World, p: usize, broken: &mut Vec<Rule>) {
        if w.path.map_or(w.last_by, |f| f.by) == Who::Peer(p) {
            broken.push(Rule::OwnReported);
        }
        if self.design.reported {
            w.peers[p].reported = Some(w.path.map(|f| f.mtime));
        }
    }

    fn broken(&self, w: &World) -> Vec<Rule> {
        let mut out = vec![];
        let files = || {
            w.path.iter().chain(&w.orphans).chain(
                w.peers
                    .iter()
                    .flat_map(|p| p.ops.iter().filter_map(|o| o.backup.as_ref())),
            )
        };
        if let Some(c) = w.latest
            && !files().any(|f| f.whole && f.content == c)
        {
            out.push(Rule::Unrecoverable);
        }
        let idle = w.peers.iter().all(|p| p.ops.is_empty());
        if idle && w.latest != w.path.filter(|f| f.whole).map(|f| f.content) {
            out.push(Rule::NotWhole);
        }
        for peer in &w.peers {
            if peer.half {
                out.push(Rule::HalfRead);
            }
            let clean = peer.version == peer.saved;
            if let Some(f) = w.path.filter(|f| clean && Some(f.mtime) == peer.stamp)
                && f.content != peer.text
            {
                out.push(Rule::Stale);
            }
        }
        out
    }

    fn silent(&self, w: &World) -> bool {
        let mtime = w.path.map(|f| f.mtime);
        w.peers
            .iter()
            .any(|p| mtime != p.stamp && p.reported != Some(mtime))
    }

    // Every reachable state, breadth first, with the shortest way to the first break of each rule.
    fn check(&self) -> BTreeMap<Rule, Vec<Action>> {
        let start = self.start();
        let mut seen: HashMap<World, Option<(World, Action)>> =
            HashMap::from([(start.clone(), None)]);
        let mut queue = VecDeque::from([start]);
        let mut found = BTreeMap::new();
        let trace =
            |seen: &HashMap<World, Option<(World, Action)>>, mut w: World, last: Option<Action>| {
                let mut path: Vec<Action> = last.into_iter().collect();
                while let Some(Some((prev, a))) = seen.get(&w) {
                    path.push(*a);
                    w = prev.clone();
                }
                path.reverse();
                path
            };
        while let Some(w) = queue.pop_front() {
            assert!(seen.len() < 3_000_000, "too many states");
            for rule in self.broken(&w) {
                found
                    .entry(rule)
                    .or_insert_with(|| trace(&seen, w.clone(), None));
            }
            let actions = self.actions(&w);
            if actions.is_empty() && self.silent(&w) {
                found
                    .entry(Rule::Silent)
                    .or_insert_with(|| trace(&seen, w.clone(), None));
            }
            for a in actions {
                let (next, mut broken, _) = self.apply(&w, a);
                if next == w {
                    broken.push(Rule::Spin);
                }
                for rule in broken {
                    found
                        .entry(rule)
                        .or_insert_with(|| trace(&seen, w.clone(), Some(a)));
                }
                if !seen.contains_key(&next) {
                    seen.insert(next.clone(), Some((w.clone(), a)));
                    queue.push_back(next);
                }
            }
        }
        found
    }
}

fn fresh(w: &mut World) -> u16 {
    w.next += 1;
    w.next
}

fn touch(w: &mut World, by: Who) {
    w.last_by = by;
    for p in &mut w.peers {
        p.pending = true;
    }
}

fn snap(p: &Peer) -> Snap {
    Snap {
        text: p.text,
        version: p.version,
        expected: p.stamp,
    }
}

fn op(save: bool, force: bool, step: Step, snap: Option<Snap>) -> Op {
    Op {
        save,
        force,
        step,
        snap,
        backup: None,
        ino: None,
        wrote: None,
        stamp: None,
        read: None,
        was: Who::Outsider,
    }
}

fn reportable(m: &Model, w: &World, p: usize) -> bool {
    let mtime = w.path.map(|f| f.mtime);
    let peer = &w.peers[p];
    mtime != peer.stamp && (!m.design.reported || peer.reported != Some(mtime))
}

fn destroy(o: &Op, f: File, broken: &mut Vec<Rule>) {
    let verified = o.snap.is_some_and(|s| Some(f.mtime) == s.expected);
    if !(o.force || o.ino == Some(f.ino) || verified) {
        broken.push(Rule::Lost);
    }
}

const ONE: Model = Model {
    design: BUILT,
    peers: 1,
    budget: [1, 1, 1, 1],
    outsider: 1,
    fails: 1,
    gaps: false,
};

fn rules(found: &BTreeMap<Rule, Vec<Action>>) -> Vec<Rule> {
    found.keys().copied().collect()
}

#[test]
fn one_editor_keeps_every_rule() {
    let found = ONE.check();
    assert!(found.is_empty(), "{}", show(&found));
}

#[test]
fn the_known_gap_loses_a_write() {
    let found = Model { gaps: true, ..ONE }.check();
    assert!(rules(&found).contains(&Rule::Lost), "{}", show(&found));
}

// A decision by name, how to turn it off, and the rule that breaks without it.
type Decision = (&'static str, fn(&mut Design), Rule);

#[test]
fn every_decision_is_needed() {
    let cases: [Decision; 11] = [
        ("turn", |d| d.turn = false, Rule::HalfRead),
        ("recheck", |d| d.recheck = false, Rule::Lost),
        ("saved_snapshot", |d| d.saved_snapshot = false, Rule::Stale),
        ("restore", |d| d.restore = false, Rule::NotWhole),
        (
            "sync_before_drop",
            |d| d.sync_before_drop = false,
            Rule::Unrecoverable,
        ),
        (
            "stamp_before_read",
            |d| d.stamp_before_read = false,
            Rule::Stale,
        ),
        (
            "stamp_through_handle",
            |d| d.stamp_through_handle = false,
            Rule::Stale,
        ),
        ("reported", |d| d.reported = false, Rule::Spin),
        (
            "changed_takes_turn",
            |d| d.changed_takes_turn = false,
            Rule::OwnReported,
        ),
        (
            "recheck_after_turn",
            |d| d.recheck_after_turn = false,
            Rule::Silent,
        ),
        (
            "remove_partial",
            |d| d.remove_partial = false,
            Rule::HalfRead,
        ),
    ];
    for (name, change, rule) in cases {
        let mut design = BUILT;
        change(&mut design);
        let found = rules(&Model { design, ..ONE }.check());
        assert!(found.contains(&rule), "without {name}: {found:?}");
    }
}

const PEERS: Model = Model {
    peers: 2,
    budget: [1, 1, 0, 1],
    outsider: 0,
    fails: 0,
    ..ONE
};

#[test]
fn two_peers_keep_every_rule() {
    let found = PEERS.check();
    assert!(found.is_empty(), "{}", show(&found));
}

#[test]
fn two_peers_without_the_lock_read_a_half_written_file() {
    let design = Design {
        lock: false,
        ..BUILT
    };
    let found = Model { design, ..PEERS }.check();
    assert!(rules(&found).contains(&Rule::HalfRead), "{}", show(&found));
}

// The config side of a peer: the file module a config keeps, driven one command at a time.
const DRIVER: &str = r#"
    return function()
        local path = gauchito.argv[1]
        local bytes, stamp = coroutine.yield({ 'read', path })
        buf = gauchito.buf.new(bytes)
        file = { stamp = stamp, saved = buf.version }
        while cmd ~= 'quit' do
            while not cmd do coroutine.yield({ 'sleep', 1 }) end
            if cmd == 'edit' then
                buf:apply({ gauchito.splice.new(0, buf:len(), string.rep('x', size) .. '\n') })
            elseif cmd == 'save' then
                local version = buf.version
                local written, err = coroutine.yield({ 'write', path, buf:slice(0, buf:len()),
                                                       expected = file.stamp, force = force })
                if written then file.stamp, file.saved = written, version end
                answer = written and 'ok' or err
            elseif cmd == 'reload' then
                local bytes, stamp = coroutine.yield({ 'read', path })
                if bytes then
                    buf:replace(bytes)
                    file.stamp, file.saved = stamp, buf.version
                end
                answer = bytes and 'ok' or stamp
            end
            if cmd ~= 'quit' then cmd = nil end
        end
    end
"#;

fn content(c: u16) -> String {
    "x".repeat(c as usize) + "\n"
}

async fn until(rt: &ScriptRuntime, done: &str) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        rt.run_ready();
        assert_eq!(rt.error(), None);
        if eval::<bool>(rt, done) {
            return;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "still waiting for {done}"
        );
        let _ = tokio::time::timeout(Duration::from_millis(5), rt.woken()).await;
    }
}

#[test]
fn the_host_follows_the_machine() {
    run(async {
        let model = Model {
            design: BUILT,
            ..ONE
        };
        for seed in 1..=20u64 {
            let path = scratch_dir(&format!("machine-{seed}")).join("f.txt");
            std::fs::write(&path, content(1)).unwrap();
            let (rt, _keys) = runtime(vec![path.display().to_string()]);
            boot(&rt, DRIVER).unwrap();
            until(&rt, "return buf ~= nil").await;
            let mut w = model.start();
            let mut rng = seed;
            for _ in 0..40 {
                rng ^= rng << 13;
                rng ^= rng >> 7;
                rng ^= rng << 17;
                let mut choices = vec![
                    Action::Edit(0),
                    Action::Save(0, false),
                    Action::Save(0, true),
                    Action::Reload(0),
                    Action::InPlace,
                    Action::RenameOver,
                ];
                if w.path.is_some() {
                    choices.push(Action::Delete);
                }
                let a = choices[rng as usize % choices.len()];
                let (next, _, _) = model.apply(&w, a);
                w = next;
                let mut answer = None;
                while !w.peers[0].ops.is_empty() {
                    let (next, _, done) = model.apply(&w, Action::Step(0, 0, false));
                    w = next;
                    answer = done.or(answer);
                }
                let file = w.path.map(|f| content(f.content));
                match a {
                    Action::Edit(_) => {
                        eval::<()>(&rt, &format!("size = {}; cmd = 'edit'", w.peers[0].text));
                    }
                    Action::Save(_, force) => {
                        eval::<()>(&rt, &format!("force = {force}; cmd = 'save'"))
                    }
                    Action::Reload(_) => eval::<()>(&rt, "cmd = 'reload'"),
                    Action::InPlace => std::fs::write(&path, file.as_ref().unwrap()).unwrap(),
                    Action::RenameOver => {
                        let tmp = path.with_extension("tmp");
                        std::fs::write(&tmp, file.as_ref().unwrap()).unwrap();
                        std::fs::rename(&tmp, &path).unwrap();
                    }
                    Action::Delete => std::fs::remove_file(&path).unwrap(),
                    _ => unreachable!(),
                }
                until(&rt, "return cmd == nil").await;

                let said = eval::<Option<String>>(&rt, "local a = answer; answer = nil; return a");
                let expected = match answer {
                    None => None,
                    Some(Answer::Ok) => Some("ok".to_string()),
                    Some(Answer::Refused) => Some("changed on disk".to_string()),
                    Some(Answer::Missing) => Some("missing".to_string()),
                    Some(Answer::Failed) => Some("failed".to_string()),
                };
                let text = eval::<String>(&rt, "return buf:slice(0, buf:len())");
                let modified = eval::<bool>(&rt, "return buf.version ~= file.saved");
                let stamp = eval::<LuaValue>(&rt, "return file.stamp");
                let stamp = crate::lua::stamp_of(stamp, "file.stamp").unwrap();
                let peer = &w.peers[0];
                let at = format!("seed {seed}, after {a:?}");
                assert_eq!(said, expected, "{at}");
                assert_eq!(text, content(peer.text), "{at}");
                assert_eq!(modified, peer.version != peer.saved, "{at}");
                assert_eq!(std::fs::read_to_string(&path).ok(), file, "{at}");
                assert_eq!(
                    gauchito_core::disk::stamp(&path).unwrap() != stamp,
                    w.path.map(|f| f.mtime) != peer.stamp,
                    "{at}"
                );
            }
            eval::<()>(&rt, "cmd = 'quit'");
            until_done(&rt).await;
        }
    })
}

fn own_refused(w: &World, file: Option<File>, p: usize, broken: &mut Vec<Rule>) {
    if file.map_or(w.last_by, |f| f.by) == Who::Peer(p) {
        broken.push(Rule::OwnRefused);
    }
}

fn show(found: &BTreeMap<Rule, Vec<Action>>) -> String {
    found
        .iter()
        .map(|(r, t)| format!("\n{r:?}: {t:?}"))
        .collect()
}
