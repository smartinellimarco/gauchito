use std::fs::OpenOptions;
use std::io::IsTerminal;
use std::pin::Pin;
use std::task::{Context, Poll};

use mlua::prelude::*;
use tokio::io::AsyncWrite;

use super::Port;
use super::stream::Stream;
use crate::ScriptRuntime;
use crate::requests::{Answer, Request};

pub(crate) struct Stdio(Stream);

impl Stdio {
    pub(crate) fn new() -> Stdio {
        Stdio(Stream::new(Box::new(tokio::io::stdin()), Some(Box::new(Stdout(tokio::io::stdout())))))
    }
}

struct Stdout(tokio::io::Stdout);

impl AsyncWrite for Stdout {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let flushed = Pin::new(&mut self.0).poll_flush(cx);

        if !matches!(flushed, Poll::Ready(Ok(()))) || std::io::stdout().is_terminal() {
            return flushed;
        }

        let null = OpenOptions::new().write(true).open("/dev/null")?;

        Poll::Ready(rustix::stdio::dup2_stdout(&null).map_err(std::io::Error::from))
    }
}

impl Port for Stdio {
    fn send(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        if rt.host.screen.borrow().as_ref().is_some_and(|screen| screen.taken()) {
            return Err(LuaError::runtime("send: the screen has the terminal"));
        }

        self.0.send(rt, co, request)
    }

    fn recv(&self, rt: &ScriptRuntime, co: LuaThread, request: &Request) -> LuaResult<Option<Answer>> {
        if std::io::stdin().is_terminal() {
            return Err(LuaError::runtime("recv: stdin is the terminal"));
        }

        self.0.recv(rt, co, request)
    }

    fn close(&self, rt: &ScriptRuntime, co: LuaThread) -> LuaResult<Option<Answer>> {
        self.0.close(rt, co)
    }
}
