use mlua::prelude::*;

use gauchito_core::{Buffer, BufferId, Gravity, Missing, Splice, is_batch};

use super::{LuaBuffer, boundary, text_of};
use crate::api::selection::LuaSelection;
use crate::api::splice::LuaSplice;

pub(super) fn add<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M) {
    methods.add_method(
        "apply",
        |_, this, (splices, by): (Vec<LuaUserDataRef<LuaSplice>>, Option<LuaUserDataRef<LuaSelection>>)| {
            let mut buf = this.0.borrow_mut();
            let batch: Vec<Splice> = splices.iter().map(|s| s.0.clone()).collect();
            for s in &batch {
                boundary(&buf, s.p())?;
                boundary(&buf, s.q())?;
            }
            if !is_batch(&batch) {
                return Err(LuaError::runtime("buf:apply: the splices of a batch overlap"));
            }
            let version = buf.apply(&batch, by.map(|sel| sel.selection.borrow().author()));
            Ok(version.map(|n| LuaVersion { buf: buf.id, n }))
        },
    );
    methods.add_method("undo", |_, this, versions: Vec<LuaUserDataRef<LuaVersion>>| {
        let mut buf = this.0.borrow_mut();
        let versions = versions_of(&buf, &versions, "buf:undo")?;
        let version = buf.undo(&versions).map_err(|e| missing(e, "buf:undo"))?;

        Ok(version.map(|n| LuaVersion { buf: buf.id, n }))
    });
    methods.add_method("map", |_, this, (pos, v, gravity): (usize, LuaUserDataRef<LuaVersion>, String)| {
        let buf = this.0.borrow();
        let v = versions_of(&buf, &[v], "buf:map")?[0];
        let gravity = match gravity.as_str() {
            "left" => Gravity::Left,
            "right" => Gravity::Right,
            other => {
                return Err(LuaError::runtime(format!("buf:map: gravity is 'left' or 'right', not '{other}'")));
            }
        };

        buf.map(pos, v, gravity).map_err(|e| missing(e, "buf:map"))
    });
    methods.add_method("forget", |_, this, v: LuaUserDataRef<LuaVersion>| {
        let mut buf = this.0.borrow_mut();
        let v = versions_of(&buf, &[v], "buf:forget")?[0];

        buf.forget(v);

        Ok(())
    });
    methods.add_method("replace", |_, this, source: LuaValue| {
        let bytes = text_of(source, "buf:replace")?.chunks().concat();

        Ok(match this.0.borrow_mut().replace(&bytes) {
            Ok(()) => (Some(true), None),
            Err(e) => (None, Some(e.to_string())),
        })
    });
}

// Opaque on purpose: Lua compares it and nothing else, so it can become a CRDT frontier. It names
// its buffer, so a version of one is never taken for a version of another.
pub(super) struct LuaVersion {
    pub(super) buf: BufferId,
    pub(super) n: u64,
}

impl LuaUserData for LuaVersion {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_method(LuaMetaMethod::Eq, |_, this, other: LuaUserDataRef<LuaVersion>| {
            Ok(this.buf == other.buf && this.n == other.n)
        });
    }
}

fn versions_of(buf: &Buffer, versions: &[LuaUserDataRef<LuaVersion>], name: &str) -> LuaResult<Vec<u64>> {
    versions
        .iter()
        .map(|v| {
            if v.buf == buf.id {
                Ok(v.n)
            } else {
                Err(LuaError::runtime(format!("{name}: a version of another buffer")))
            }
        })
        .collect()
}

fn missing(e: Missing, name: &str) -> LuaError {
    LuaError::runtime(match e {
        Missing::Start => format!("{name}: the version a buffer starts at has no batch"),
        Missing::Forgotten => format!("{name}: that version was forgotten"),
    })
}
