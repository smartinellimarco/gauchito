use std::path::Path;

use gauchito_core::disk;
use mlua::prelude::*;

use super::Request;
use crate::ports::LuaPort;
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let dir: String = request.at(2)?;
    let filter = filter_of(request)?;
    let into = LuaPort::into(request, "walk")?;

    request.finish()?;

    let Some(into) = into else {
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

    rt.host.stream(
        co,
        move |stop, each| disk::walk(Path::new(&dir), filter, stop, each),
        move |paths: Vec<String>| into.channel().is_some_and(|channel| channel.push(Answer::value(paths))),
    );

    Ok(None)
}

pub(crate) fn filter_of(request: &Request) -> LuaResult<disk::Filter> {
    let depth: Option<usize> = request.field("depth")?;
    let exclude: Option<Vec<String>> = request.field("exclude")?;

    let filter = disk::Filter {
        depth,
        ignore: request.flag("ignore")?,
        skip_hidden: request.flag("skip_hidden")?,
        exclude: exclude.unwrap_or_default(),
    };

    Ok(filter)
}
