use std::cell::RefCell;

use mlua::prelude::*;

use crate::objects::known;

// A request parsed as it is read (https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/):
// the fields a handler asked for are the ones that exist, and `finish`, called before anything
// happens, refuses the rest.
pub(crate) struct Request {
    table: LuaTable,
    name: String,
    asked: RefCell<Vec<&'static str>>,
}

impl Request {
    pub(crate) fn new(table: LuaTable) -> LuaResult<Request> {
        let name: Option<String> = table.get(1)?;
        let Some(name) = name else {
            return Err(LuaError::runtime("unknown request: a table without a name"));
        };

        Ok(Request { table, name, asked: RefCell::default() })
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn at<T: FromLua>(&self, place: usize) -> LuaResult<T> {
        self.table.get(place)
    }

    pub(crate) fn rest(&self) -> LuaResult<Vec<String>> {
        self.table.sequence_values().skip(1).collect()
    }

    pub(crate) fn field<T: FromLua>(&self, field: &'static str) -> LuaResult<T> {
        self.asked.borrow_mut().push(field);

        self.table.get(field)
    }

    pub(crate) fn flag(&self, field: &'static str) -> LuaResult<bool> {
        let flag: Option<bool> = self.field(field)?;

        Ok(flag == Some(true))
    }

    pub(crate) fn finish(&self) -> LuaResult<()> {
        known(&self.table, &self.name, &self.asked.borrow())
    }
}
