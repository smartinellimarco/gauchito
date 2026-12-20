mod buffer;
mod color;
mod frame;
mod matcher;
mod namespace;
mod selection;
mod splice;
mod stamp;
mod text;
mod version;

pub(crate) use buffer::LuaBuffer;
pub(crate) use frame::LuaFrame;
pub(crate) use matcher::LuaMatcher;
pub(crate) use namespace::LuaNamespace;
pub(crate) use selection::LuaSelection;
pub(crate) use splice::LuaSplice;
pub(crate) use stamp::LuaStamp;
pub(crate) use text::Text;
pub(crate) use version::LuaVersion;

use mlua::prelude::*;

pub(crate) fn equal<T: PartialEq + 'static>(_: &Lua, pair: (LuaAnyUserData, LuaAnyUserData)) -> LuaResult<bool> {
    match (pair.0.borrow::<T>(), pair.1.borrow::<T>()) {
        (Ok(one), Ok(other)) => Ok(*one == *other),
        _ => Ok(false),
    }
}

pub(crate) fn known(table: &LuaTable, who: &str, names: &[&str]) -> LuaResult<()> {
    for pair in table.pairs::<LuaValue, LuaValue>() {
        let (key, _) = pair?;

        if let LuaValue::String(name) = key {
            let name = name.to_string_lossy();

            if !names.contains(&name.as_str()) {
                return Err(LuaError::runtime(format!("{who}: unknown field {name}")));
            }
        }
    }

    Ok(())
}
