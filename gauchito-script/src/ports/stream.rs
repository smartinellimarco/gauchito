use std::sync::Arc;

use mlua::prelude::*;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::Mutex;

use crate::objects::Text;
use crate::requests::Request;
use crate::{Answer, ScriptRuntime};

pub(crate) type Source = Box<dyn AsyncRead + Send + Unpin>;
pub(crate) type Sink = Box<dyn AsyncWrite + Send + Unpin>;

enum Until {
    Delimiter(Vec<u8>),
    Bytes(usize),
}

impl Until {
    fn end(&self, pending: &[u8]) -> Option<usize> {
        match self {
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
    pub(crate) fn new(source: Source, sink: Option<Sink>) -> Stream {
        Stream {
            sink: Arc::new(Mutex::new(sink)),
            reading: Arc::new(Mutex::new(Reading { source, pending: Vec::new() })),
        }
    }

    pub(crate) fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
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

    pub(crate) fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        let delimiter: Option<LuaString> = request.field("upto")?;
        let n: Option<usize> = request.field("n")?;

        let until = match (delimiter, n) {
            (Some(delimiter), None) if !delimiter.as_bytes().is_empty() => {
                Until::Delimiter(delimiter.as_bytes().to_vec())
            }
            (None, Some(n)) => Until::Bytes(n),
            _ => return Err(LuaError::runtime("recv: either a non empty upto or n")),
        };

        request.finish()?;

        let Ok(mut reading) = self.reading.clone().try_lock_owned() else {
            return Err(LuaError::runtime("recv: another coroutine is reading"));
        };

        rt.host.scheduler.wait(co, async move {
            loop {
                if let Some(end) = until.end(&reading.pending) {
                    let rest = reading.pending.split_off(end);
                    let found = std::mem::replace(&mut reading.pending, rest);

                    return Answer::of(move |lua| lua.create_string(&found)?.into_lua_multi(lua));
                }

                let reading = &mut *reading;

                match reading.source.read_buf(&mut reading.pending).await {
                    Ok(0) => return Answer::nothing(),
                    Ok(_) => {}
                    Err(e) => return Answer::failed(e.to_string()),
                }
            }
        });

        Ok(None)
    }

    pub(crate) fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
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
