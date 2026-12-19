use std::cell::RefCell;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;

use mlua::prelude::*;
use tokio::sync::Mutex;
use tokio::sync::mpsc::UnboundedReceiver;

use super::Port;
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

type Finding = Pin<Box<dyn Future<Output = anyhow::Result<()>>>>;

struct Reading<T> {
    source: UnboundedReceiver<T>,
    pending: Vec<T>,
}

// What some work finds, read in lists: each is what was found since the last one, so the reader sets
// the pace (https://en.wikipedia.org/wiki/Producer%E2%80%93consumer_problem). Dropping the work
// stops it.
pub(crate) struct Found<T> {
    finding: Rc<RefCell<Option<Finding>>>,
    reading: Arc<Mutex<Reading<T>>>,
    list: fn(&Lua, Vec<T>) -> LuaResult<LuaTable>,
}

impl<T> Found<T> {
    pub(crate) fn new(
        finding: impl Future<Output = anyhow::Result<()>> + 'static,
        source: UnboundedReceiver<T>,
        list: fn(&Lua, Vec<T>) -> LuaResult<LuaTable>,
    ) -> Found<T> {
        Found {
            finding: Rc::new(RefCell::new(Some(Box::pin(finding)))),
            reading: Arc::new(Mutex::new(Reading { source, pending: Vec::new() })),
            list,
        }
    }
}

impl<T: 'static> Port for Found<T> {
    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        let all = request.flag("all")?;

        request.finish()?;

        let reading = self.reading.clone().lock_owned();
        let finding = self.finding.clone();
        let list = self.list;

        rt.host.scheduler.wait(co, async move {
            let mut reading = reading.await;
            let mut ended = false;

            while !ended && (all || reading.pending.is_empty()) {
                let Reading { source, pending } = &mut *reading;

                ended = source.recv_many(pending, usize::MAX).await == 0;
            }

            if ended {
                let finding = finding.borrow_mut().take();

                if let Some(finding) = finding
                    && let Err(e) = finding.await
                {
                    return Answer::failed(e.to_string());
                }
            }

            if ended && !all {
                return Answer::nothing();
            }

            Answer::table(move |lua| list(lua, std::mem::take(&mut reading.pending)))
        });

        Ok(None)
    }

    fn close(&self, _rt: &ScriptRuntime, _co: LuaThread) -> LuaResult<Option<Answer>> {
        self.finding.borrow_mut().take();

        Ok(Some(Answer::done()))
    }
}
