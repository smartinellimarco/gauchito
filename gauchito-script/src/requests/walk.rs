use std::path::Path;

use gauchito_core::disk;
use mlua::prelude::*;
use tokio::sync::mpsc;

use super::Request;
use crate::host::on_worker;
use crate::ports::{Found, LuaPort};
use crate::{Answer, ScriptRuntime};

pub(super) fn ask(rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
    let dir: String = request.at(2)?;
    let filter = filter_of(request)?;

    request.finish()?;

    rt.host.work(
        co,
        move |_| disk::Walk::new(Path::new(&dir), filter),
        |walk| {
            let (sender, paths) = mpsc::unbounded_channel();
            let walking = on_worker(move |stop| {
                walk.run(stop, |path| {
                    let _ = sender.send(path);
                });

                Ok(())
            });

            Answer::value(LuaPort::new(Found::new(walking, paths, |lua, paths| lua.create_sequence_from(paths))))
        },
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
