use std::sync::Arc;

use mlua::prelude::*;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;

use super::Port;
use crate::objects::Text;
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

pub(crate) type Source = Box<dyn AsyncRead + Send + Unpin>;
pub(crate) type Sink = Box<dyn AsyncWrite + Send + Unpin>;

enum Until {
    Arrived,
    Delimiter(Vec<u8>),
    Bytes(usize),
    End,
}

impl Until {
    fn of(request: &Request) -> LuaResult<Until> {
        let delimiter: Option<LuaString> = request.field("upto")?;
        let n: Option<usize> = request.field("n")?;
        let all = request.flag("all")?;

        match (delimiter, n, all) {
            (None, None, false) => Ok(Until::Arrived),
            (Some(delimiter), None, false) if !delimiter.as_bytes().is_empty() => {
                Ok(Until::Delimiter(delimiter.as_bytes().to_vec()))
            }
            (None, Some(n), false) => Ok(Until::Bytes(n)),
            (None, None, true) => Ok(Until::End),
            _ => Err(LuaError::runtime("recv: one of a non empty upto, n or all")),
        }
    }

    fn end(&self, pending: &[u8], ended: bool) -> Option<usize> {
        match self {
            Until::Arrived => (!pending.is_empty()).then_some(pending.len()),
            Until::End => ended.then_some(pending.len()),
            Until::Delimiter(delimiter) => {
                let at = pending.windows(delimiter.len()).position(|window| window == delimiter.as_slice())?;

                Some(at + delimiter.len())
            }
            Until::Bytes(n) => {
                if pending.len() < *n {
                    return None;
                }

                Some(*n)
            }
        }
    }
}

struct Reading {
    source: Source,
    pending: Vec<u8>,
}

pub(crate) struct Stream {
    sink: Arc<Mutex<Option<Sink>>>,
    reading: Arc<Mutex<Reading>>,
}

async fn write(sink: &mut Sink, text: &Text) -> Result<(), String> {
    for chunk in text.chunks() {
        sink.write_all(chunk).await.map_err(|e| e.to_string())?;
    }

    sink.flush().await.map_err(|e| e.to_string())
}

impl Stream {
    pub(crate) fn new(source: Source, sink: Sink) -> Stream {
        Stream {
            sink: Arc::new(Mutex::new(Some(sink))),
            reading: Arc::new(Mutex::new(Reading { source, pending: Vec::new() })),
        }
    }
}

impl Port for Stream {
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        let text = Text::read(request.at(3)?, "send")?;
        let sink = self.sink.clone();

        rt.host.scheduler.finish(co, async move {
            let mut sink = sink.lock().await;

            let result = match sink.as_mut() {
                Some(sink) => write(sink, &text).await,
                None => Err("closed".to_string()),
            };

            match result {
                Ok(()) => Answer::done(),
                Err(e) => Answer::failed(e),
            }
        });

        Ok(None)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        let until = Until::of(request)?;

        request.finish()?;

        let Ok(mut reading) = self.reading.clone().try_lock_owned() else {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        };

        rt.host.scheduler.wait(co, async move {
            let mut ended = false;

            loop {
                if let Some(end) = until.end(&reading.pending, ended) {
                    return Answer::of(move |lua| {
                        let found = lua.create_string(&reading.pending[..end])?;

                        reading.pending.drain(..end);

                        found.into_lua_multi(lua)
                    });
                }

                if ended {
                    return Answer::nothing();
                }

                let reading = &mut *reading;

                match reading.source.read_buf(&mut reading.pending).await {
                    Ok(read) => ended = read == 0,
                    Err(e) => return Answer::failed(e.to_string()),
                }
            }
        });

        Ok(None)
    }

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
        let sink = self.sink.clone();

        rt.host.scheduler.wait(co, async move {
            let closed = sink.lock().await.take();

            if let Some(mut closed) = closed {
                let _ = closed.shutdown().await;
            }

            Answer::done()
        });

        Ok(None)
    }
}
