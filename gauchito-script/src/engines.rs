use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use mlua::prelude::*;

use gauchito_core::{disk, fuzzy, search};

use crate::files::worker;
use crate::lua::{LuaBuffer, boundary};
use crate::{Answer, ScriptRuntime};

// The items live in the host, so a big list crosses into Rust once and never on each key.
pub(crate) struct LuaMatcher {
    items: Arc<Vec<String>>,
    paths: bool,
}

impl LuaUserData for LuaMatcher {
    fn add_fields<F: LuaUserDataFields<Self>>(fields: &mut F) {
        fields.add_field_method_get("len", |_, this| Ok(this.items.len()));
    }
}

pub(crate) fn matcher_table(lua: &Lua) -> LuaResult<LuaTable> {
    let t = lua.create_table()?;
    t.set(
        "new",
        lua.create_function(|_, (items, opts): (Vec<String>, Option<LuaTable>)| {
            let paths = match opts {
                Some(opts) => opts.get::<Option<bool>>("paths")?.unwrap_or(false),
                None => false,
            };
            Ok(LuaMatcher {
                items: Arc::new(items),
                paths,
            })
        })?,
    )?;
    Ok(t)
}

// Set when the coroutine that waits is cancelled, which drops the future holding this.
struct CancelOnDrop(Arc<AtomicBool>);

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

async fn cancellable<T: Send + 'static>(
    work: impl FnOnce(&AtomicBool) -> anyhow::Result<T> + Send + 'static,
) -> Result<T, String> {
    let flag = Arc::new(AtomicBool::new(false));
    let _cancel = CancelOnDrop(flag.clone());
    worker(move || work(&flag)).await
}

impl ScriptRuntime {
    // The worker gets a clone of the rope, which costs a pointer, so typing goes on meanwhile.
    pub(crate) fn wait_search(&self, co: LuaThread, request: &LuaTable) -> LuaResult<()> {
        let buf: LuaUserDataRef<LuaBuffer> = request.get(2)?;
        let pattern: String = request.get(3)?;
        let (rope, from, to) = {
            let buf = buf.0.borrow();
            let len = buf.text().len();
            let to = boundary(&buf, request.get::<Option<usize>>(5)?.unwrap_or(len).min(len))?;
            let from = boundary(&buf, request.get::<Option<usize>>(4)?.unwrap_or(0).min(to))?;
            (buf.text().clone(), from, to)
        };
        self.answer_later(co, async move {
            match cancellable(move |c| search::search(&rope, &pattern, from, to, c)).await {
                Ok(spans) => Answer::Spans(spans),
                Err(e) => Answer::Failed(e),
            }
        });
        Ok(())
    }

    pub(crate) fn wait_match(&self, co: LuaThread, request: &LuaTable) -> LuaResult<()> {
        let matcher: LuaUserDataRef<LuaMatcher> = request.get(2)?;
        let query: String = request.get(3)?;
        let n: usize = request.get(4)?;
        let (items, paths) = (matcher.items.clone(), matcher.paths);
        self.answer_later(co, async move {
            let best = cancellable(move |c| Ok(fuzzy::best(&items, paths, &query, n, c))).await;
            match best {
                Ok((hits, total)) => Answer::Matches(hits, total),
                Err(e) => Answer::Failed(e),
            }
        });
        Ok(())
    }

    pub(crate) fn wait_grep(
        &self,
        co: LuaThread,
        dir: String,
        pattern: String,
        filter: disk::Filter,
        skip_binary: bool,
    ) {
        self.answer_later(co, async move {
            let grep = move |c: &AtomicBool| disk::grep(Path::new(&dir), &pattern, filter, skip_binary, c);
            match cancellable(grep).await {
                Ok(hits) => Answer::Lines(hits),
                Err(e) => Answer::Failed(e),
            }
        });
    }

    fn answer_later(&self, co: LuaThread, answer: impl Future<Output = Answer> + 'static) {
        let host = self.host.clone();
        let waiting = co.clone();
        self.host.work(&waiting, async move {
            let answer = answer.await;
            host.answer(co, answer);
        });
    }
}

pub(crate) fn hits_table(lua: &Lua, hits: Vec<fuzzy::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for hit in hits {
        let t = lua.create_table()?;
        t.set("index", hit.index + 1)?;
        t.set("positions", hit.positions)?;
        list.push(t)?;
    }
    Ok(list)
}

pub(crate) fn lines_table(lua: &Lua, hits: Vec<disk::Hit>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for hit in hits {
        let t = lua.create_table()?;
        t.set("path", hit.path)?;
        t.set("line", hit.line)?;
        t.set("column", hit.column)?;
        t.set("text", hit.text)?;
        list.push(t)?;
    }
    Ok(list)
}

pub(crate) fn spans_table(lua: &Lua, spans: Vec<(usize, usize)>) -> LuaResult<LuaTable> {
    let list = lua.create_table()?;
    for (from, to) in spans {
        let t = lua.create_table()?;
        t.set("from", from)?;
        t.set("to", to)?;
        list.push(t)?;
    }
    Ok(list)
}
