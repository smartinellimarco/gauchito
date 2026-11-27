use mlua::prelude::*;

use gauchito_core::movement::{CharClass, LINES, char_class, last_navigable_line, move_line_end, move_to_line};
use gauchito_core::{Indent, style};

use super::{LuaBuffer, boundary};

pub(super) fn add<M: LuaUserDataMethods<LuaBuffer>>(methods: &mut M) {
    methods.add_method("len", |_, this, ()| Ok(this.0.borrow().text().len()));
    methods.add_method("line_ending", |_, this, ()| Ok(style::line_ending(&this.0.borrow().text().slice(..))));
    methods.add_method("indent", |lua, this, ()| {
        let Some(indent) = style::indent(&this.0.borrow().text().slice(..)) else {
            return Ok(None);
        };
        let t = lua.create_table()?;

        match indent {
            Indent::Tabs => t.set("style", "tabs")?,
            Indent::Spaces(size) => {
                t.set("style", "spaces")?;
                t.set("size", size)?;
            }
        }

        Ok(Some(t))
    });
    methods
        .add_method("ends_with_newline", |_, this, ()| Ok(style::ends_with_newline(&this.0.borrow().text().slice(..))));
    methods.add_method("line_count", |_, this, ()| Ok(last_navigable_line(&this.0.borrow().text().slice(..)) + 1));
    methods.add_method("char", |_, this, pos: usize| {
        let buf = this.0.borrow();

        if pos >= buf.text().len() {
            return Ok(String::new());
        }

        Ok(buf.text().char(boundary(&buf, pos)?).to_string())
    });
    methods.add_method("slice", |_, this, (from, to): (usize, usize)| {
        let buf = this.0.borrow();
        let to = boundary(&buf, to.min(buf.text().len()))?;
        let from = boundary(&buf, from.min(to))?;

        Ok(buf.text().slice(from..to).to_string())
    });
    methods.add_method("line", |_, this, n: usize| {
        let buf = this.0.borrow();

        if n >= buf.text().len_lines(LINES) {
            return Ok(String::new());
        }

        let line: String = buf.text().line(n, LINES).chars().take_while(|&c| c != '\n').collect();

        Ok(line.trim_end_matches('\r').to_string())
    });
    methods.add_method("bol", |_, this, n: usize| Ok(move_to_line(&this.0.borrow().text().slice(..), n)));
    methods.add_method("eol", |_, this, n: usize| {
        let buf = this.0.borrow();
        let text = buf.text().slice(..);

        Ok(move_line_end(&text, move_to_line(&text, n)))
    });
    // At EOF after a final newline the cursor sits on the empty last line, not the one before.
    methods.add_method("line_at", |_, this, pos: usize| {
        let buf = this.0.borrow();
        let len = buf.text().len();

        if len == 0 {
            return Ok(0);
        }

        if pos >= len {
            let last = buf.text().byte(len - 1);

            if last == b'\n' || last == b'\r' {
                return Ok(buf.text().len_lines(LINES) - 1);
            }

            return Ok(buf.text().byte_to_line_idx(len - 1, LINES));
        }

        Ok(buf.text().byte_to_line_idx(boundary(&buf, pos)?, LINES))
    });
    methods.add_method("char_class", |_, this, (pos, word): (usize, Option<String>)| {
        let buf = this.0.borrow();

        if pos >= buf.text().len() {
            return Ok("eol");
        }

        Ok(match char_class(buf.text().char(boundary(&buf, pos)?), word.as_deref().unwrap_or("")) {
            CharClass::Eol => "eol",
            CharClass::Whitespace => "whitespace",
            CharClass::Word => "word",
            CharClass::Punct => "punct",
        })
    });
}
