use std::path::Path;

use gauchito_core::disk;
use mlua::prelude::*;

use super::Answer;
use crate::ScriptRuntime;
use crate::ports::LuaPort;

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &LuaTable) -> LuaResult<Option<Answer>> {
    let dir: String = request.get(2)?;
    let filter = filter_of(request)?;
    let Some(into) = LuaPort::into(request, "walk")? else {
        rt.host.work(
            co,
            move |stop| {
                let mut paths = Vec::new();

                disk::walk(Path::new(&dir), filter, stop, |path| paths.push(path))?;

                Ok(paths)
            },
            Answer::value,
        );

        return Ok(None);
    };
    let host = rt.host.clone();

    rt.host.stream(
        co,
        move |stop, each| disk::walk(Path::new(&dir), filter, stop, each),
        move |paths: Vec<String>| into.channel().is_some_and(|channel| channel.push(&host, Answer::value(paths))),
    );

    Ok(None)
}

pub(crate) fn filter_of(request: &LuaTable) -> LuaResult<disk::Filter> {
    let depth: Option<usize> = request.get("depth")?;
    let ignore: Option<bool> = request.get("ignore")?;
    let skip_hidden: Option<bool> = request.get("skip_hidden")?;
    let exclude: Option<Vec<String>> = request.get("exclude")?;

    let filter = disk::Filter {
        depth,
        ignore: ignore == Some(true),
        skip_hidden: skip_hidden == Some(true),
        exclude: exclude.unwrap_or_default(),
    };

    Ok(filter)
}
