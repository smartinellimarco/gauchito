use std::ffi::c_void;

use mlua::prelude::*;

use gauchito_core::Gravity;
use gauchito_core::marks::{Data, MarkId, Namespace, Read, Spec};

use crate::lua::{LuaBuffer, boundary, borrow_mut};

// A namespace for Lua: when the collector takes it, its marks go from every buffer.
pub(crate) struct LuaNamespace(Namespace);

impl LuaUserData for LuaNamespace {}

pub(crate) fn ns(_: &Lua, (): ()) -> LuaResult<LuaNamespace> {
    Ok(LuaNamespace(Namespace::new()))
}

pub(crate) fn add_methods<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M) {
    // All or none: every mark is checked before any is made.
    methods.add_method(
        "mark",
        |_, this, (ns, marks): (LuaUserDataRef<LuaNamespace>, Vec<LuaTable>)| {
            let mut buf = borrow_mut(this)?;
            let specs = marks
                .iter()
                .map(|mark| {
                    let from = boundary(&buf, mark.get("from")?)?;
                    let to = boundary(&buf, mark.get("to")?)?;
                    if from > to {
                        return Err(LuaError::runtime(format!("buf:mark: from {from} is past to {to}")));
                    }
                    Ok(Spec {
                        from,
                        to,
                        gravity: gravity(mark.get("gravity")?)?,
                        data: data(mark.get("data")?)?,
                    })
                })
                .collect::<LuaResult<Vec<_>>>()?;
            let buf = &mut *buf;
            let ids = buf.marks.mark(&mut buf.pins, ns.0.id(), specs);
            Ok(ids.into_iter().map(|id| id.0).collect::<Vec<_>>())
        },
    );

    methods.add_method(
        "unmark",
        |_, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
            let ids: Vec<MarkId> = ids.into_iter().map(MarkId).collect();
            borrow_mut(this)?
                .marks
                .unmark(ns.0.id(), &ids)
                .map_err(|id| LuaError::runtime(format!("buf:unmark: {} is not a mark of this namespace", id.0)))
        },
    );

    methods.add_method(
        "marks",
        |lua, this, (ns, ids): (LuaUserDataRef<LuaNamespace>, Vec<usize>)| {
            let ids: Vec<MarkId> = ids.into_iter().map(MarkId).collect();
            let mut buf = borrow_mut(this)?;
            let buf = &mut *buf;
            buf.marks
                .marks(&buf.pins, ns.0.id(), &ids)
                .map_err(|id| LuaError::runtime(format!("buf:marks: {} is not a mark of this namespace", id.0)))?
                .iter()
                .map(|read| mark_table(lua, read))
                .collect::<LuaResult<Vec<_>>>()
        },
    );

    methods.add_method("clear", |_, this, ns: LuaUserDataRef<LuaNamespace>| {
        borrow_mut(this)?.marks.clear(ns.0.id());
        Ok(())
    });

    methods.add_method(
        "marks_in",
        |lua, this, (ns, from, to): (LuaUserDataRef<LuaNamespace>, usize, usize)| {
            let mut buf = borrow_mut(this)?;
            let buf = &mut *buf;
            buf.marks
                .marks_in(&mut buf.pins, ns.0.id(), from, to)
                .iter()
                .map(|read| mark_table(lua, read))
                .collect::<LuaResult<Vec<_>>>()
        },
    );
}

fn mark_table(lua: &Lua, read: &Read) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set("id", read.id.0)?;
    t.set("from", read.from)?;
    t.set("to", read.to)?;
    t.set("data", read.data.map(|data| lua_of(lua, data)).transpose()?)?;
    Ok(t)
}

// Without one a mark doesn't grow: text typed at either edge stays out.
fn gravity(ends: Option<LuaTable>) -> LuaResult<(Gravity, Gravity)> {
    let Some(ends) = ends else { return Ok((Gravity::Right, Gravity::Left)) };
    let (from, to): (String, String) = (ends.get(1)?, ends.get(2)?);
    let end = |name: &str| match name {
        "left" => Ok(Gravity::Left),
        "right" => Ok(Gravity::Right),
        other => Err(LuaError::runtime(format!("buf:mark: unknown gravity {other}, 'left' or 'right'"))),
    };
    Ok((end(&from)?, end(&to)?))
}

fn data(value: LuaValue) -> LuaResult<Option<Data>> {
    match value {
        LuaNil => Ok(None),
        value => plain(value, &mut Vec::new()).map(Some),
    }
}

// `inside` holds the tables on the way down, so a table that holds itself is caught.
fn plain(value: LuaValue, inside: &mut Vec<*const c_void>) -> LuaResult<Data> {
    match value {
        LuaValue::Boolean(b) => Ok(Data::Boolean(b)),
        LuaValue::Integer(n) => Ok(Data::Integer(n)),
        LuaValue::Number(n) => Ok(Data::Number(n)),
        LuaValue::String(s) => Ok(Data::String(s.as_bytes().to_vec())),
        LuaValue::Table(t) => {
            if inside.contains(&t.to_pointer()) {
                return Err(LuaError::runtime("buf:mark: data holds itself"));
            }
            inside.push(t.to_pointer());
            let pairs = t
                .pairs::<LuaValue, LuaValue>()
                .map(|pair| {
                    let (k, v) = pair?;
                    Ok((plain(k, inside)?, plain(v, inside)?))
                })
                .collect::<LuaResult<Vec<_>>>()?;
            inside.pop();
            Ok(Data::Table(pairs))
        }
        other => Err(LuaError::runtime(format!(
            "buf:mark: data is booleans, numbers, strings and tables of those, not a {}",
            other.type_name()
        ))),
    }
}

fn lua_of(lua: &Lua, data: &Data) -> LuaResult<LuaValue> {
    Ok(match data {
        Data::Boolean(b) => LuaValue::Boolean(*b),
        Data::Integer(n) => LuaValue::Integer(*n),
        Data::Number(n) => LuaValue::Number(*n),
        Data::String(s) => LuaValue::String(lua.create_string(s)?),
        Data::Table(pairs) => {
            let t = lua.create_table()?;
            for (k, v) in pairs {
                t.raw_set(lua_of(lua, k)?, lua_of(lua, v)?)?;
            }
            LuaValue::Table(t)
        }
    })
}
