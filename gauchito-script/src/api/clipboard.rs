use std::rc::Rc;

use mlua::prelude::*;

use crate::Host;
use crate::api::buf::text_of;

// One clipboard for the whole run: on X11 and Wayland whoever copies keeps serving the text, and
// dropping it loses what was copied.
pub(super) fn table(lua: &Lua, host: Rc<Host>) -> LuaResult<LuaTable> {
    fn with<T>(host: &Host, f: impl FnOnce(&mut arboard::Clipboard) -> Result<T, arboard::Error>) -> Result<T, String> {
        let mut clipboard = host.clipboard.borrow_mut();
        if clipboard.is_none() {
            *clipboard = Some(arboard::Clipboard::new().map_err(|e| e.to_string())?);
        }
        f(clipboard.as_mut().expect("just made")).map_err(|e| e.to_string())
    }

    let t = lua.create_table()?;
    let reader = host.clone();

    t.set(
        "get",
        lua.create_function(move |_, ()| {
            Ok(match with(&reader, |c| c.get_text()) {
                Ok(text) => (Some(text), None),
                Err(e) => (None, Some(e)),
            })
        })?,
    )?;
    t.set(
        "set",
        lua.create_function(move |_, text: LuaValue| {
            let Ok(text) = String::from_utf8(text_of(text, "clipboard.set")?.chunks().concat()) else {
                return Ok((None, Some("not utf-8".to_string())));
            };

            Ok(match with(&host, |c| c.set_text(text)) {
                Ok(()) => (Some(true), None),
                Err(e) => (None, Some(e)),
            })
        })?,
    )?;

    Ok(t)
}
