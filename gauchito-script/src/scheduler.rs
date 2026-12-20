use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::future::poll_fn;
use std::pin::Pin;
use std::rc::Rc;
use std::task::Poll;

use mlua::prelude::*;
use tokio::sync::Notify;
use tokio::task::AbortHandle;

use crate::{Answer, Event, ScriptRuntime, signals};

type Work = Pin<Box<dyn Future<Output = Answer>>>;

// What a coroutine waits for. tokio drops an aborted task on a later turn, so the work is kept where
// a cancel can drop it at once, with the places and locks it holds.
struct Wait {
    work: Rc<RefCell<Option<Work>>>,
    task: AbortHandle,
}

impl Drop for Wait {
    fn drop(&mut self) {
        self.task.abort();

        let work = self.work.borrow_mut().take();

        drop(work);
    }
}

// `asked` keeps alive what the coroutine asked for, as the port it reads, until it asks again.
struct Coroutine {
    co: LuaThread,
    wait: Option<Wait>,
    asked: LuaValue,
}

// A cooperative scheduler: every coroutine it started and hasn't ended, and a queue of the ones
// with an answer to go on with (https://www.lua.org/pil/9.4.html). The run is the life of the main
// coroutine, and its end is the outcome.
pub(crate) struct Scheduler {
    close: LuaFunction,
    coroutines: RefCell<HashMap<*const c_void, Coroutine>>,
    ready: RefCell<VecDeque<(LuaThread, Answer)>>,
    main: RefCell<Option<LuaThread>>,
    outcome: RefCell<Option<Result<(), String>>>,
    wake: Notify,
}

impl Scheduler {
    pub(crate) fn new(lua: &Lua) -> LuaResult<Scheduler> {
        let library: LuaTable = lua.globals().get("coroutine")?;

        Ok(Scheduler {
            close: library.get("close")?,
            coroutines: RefCell::default(),
            ready: RefCell::default(),
            main: RefCell::default(),
            outcome: RefCell::default(),
            wake: Notify::new(),
        })
    }

    pub(crate) fn start(&self, co: LuaThread) {
        self.coroutines.borrow_mut().insert(co.to_pointer(), Coroutine { co: co.clone(), wait: None, asked: LuaNil });
        self.answer(co, Answer::value(()));
    }

    fn asked(&self, co: &LuaThread, request: LuaValue) {
        if let Some(coroutine) = self.coroutines.borrow_mut().get_mut(&co.to_pointer()) {
            coroutine.asked = request;
        }
    }

    pub(crate) fn holds(&self, co: &LuaThread) -> bool {
        self.coroutines.borrow().contains_key(&co.to_pointer())
    }

    pub(crate) fn answer(&self, co: LuaThread, answer: Answer) {
        let waited = match self.coroutines.borrow_mut().get_mut(&co.to_pointer()) {
            Some(coroutine) => coroutine.wait.take(),
            None => return self.wake(),
        };

        drop(waited);
        self.ready.borrow_mut().push_back((co, answer));
        self.wake();
    }

    pub(crate) fn wait(self: &Rc<Self>, co: LuaThread, work: impl Future<Output = Answer> + 'static) {
        let at = co.to_pointer();
        let work: Rc<RefCell<Option<Work>>> = Rc::new(RefCell::new(Some(Box::pin(work))));
        let polled = work.clone();
        let task = self.finish(
            co,
            poll_fn(move |cx| match polled.borrow_mut().as_mut() {
                Some(work) => work.as_mut().poll(cx),
                None => Poll::Pending,
            }),
        );

        if let Some(coroutine) = self.coroutines.borrow_mut().get_mut(&at) {
            coroutine.wait = Some(Wait { work, task });
        }
    }

    // Work that a cancel doesn't stop: the coroutine's end can't reach its task.
    pub(crate) fn finish(self: &Rc<Self>, co: LuaThread, work: impl Future<Output = Answer> + 'static) -> AbortHandle {
        let scheduler = self.clone();
        let task = tokio::task::spawn_local(async move {
            let answer = work.await;

            scheduler.answer(co, answer);
        });

        task.abort_handle()
    }

    pub(crate) fn end(&self, co: &LuaThread, result: Result<(), String>) -> LuaResult<()> {
        let ended = self.coroutines.borrow_mut().remove(&co.to_pointer());

        drop(ended);

        if self.is_main(co) {
            self.decide(result);
        }

        self.close.call::<LuaMultiValue>(co)?;

        Ok(())
    }

    pub(crate) fn decide(&self, outcome: Result<(), String>) {
        self.outcome.borrow_mut().get_or_insert(outcome);
        self.wake();
    }

    pub(crate) fn outcome(&self) -> Option<Result<(), String>> {
        self.outcome.borrow().clone()
    }

    pub(crate) fn wake(&self) {
        self.wake.notify_one();
    }

    pub(crate) async fn woken(&self) {
        self.wake.notified().await
    }

    #[cfg(test)]
    pub(crate) fn pending(&self) -> usize {
        let waits = self.coroutines.borrow().values().filter(|coroutine| coroutine.wait.is_some()).count();

        self.ready.borrow().len() + waits
    }

    fn is_main(&self, co: &LuaThread) -> bool {
        self.main.borrow().as_ref() == Some(co)
    }

    fn end_all(&self) -> LuaResult<()> {
        let left: Vec<LuaThread> = self.coroutines.borrow().values().map(|coroutine| coroutine.co.clone()).collect();

        for co in left {
            self.end(&co, Ok(()))?;
        }

        Ok(())
    }
}

impl ScriptRuntime {
    pub async fn run(&self, screen: Option<Box<dyn gauchito_ui::Screen>>) -> anyhow::Result<()> {
        let scheduler = &self.host.scheduler;

        signals::watch(self.host.clone())?;
        self.start(screen)?;

        let outcome = loop {
            self.run_ready();

            if let Some(outcome) = scheduler.outcome() {
                break outcome;
            }

            scheduler.woken().await;
        };

        scheduler.end_all()?;

        while self.host.files.writing() {
            scheduler.woken().await;
        }

        outcome.map_err(anyhow::Error::msg)
    }

    pub(crate) fn start_main(&self, main: LuaFunction) -> LuaResult<()> {
        let main = self.lua.create_thread(main)?;

        *self.host.scheduler.main.borrow_mut() = Some(main.clone());
        self.host.scheduler.start(main);

        Ok(())
    }

    pub(crate) fn run_ready(&self) {
        while self.host.scheduler.outcome().is_none() {
            let next = self.host.scheduler.ready.borrow_mut().pop_front();
            let Some((co, answer)) = next else {
                return;
            };

            self.step(co, answer);
        }
    }

    fn step(&self, co: LuaThread, answer: Answer) {
        if !self.host.scheduler.holds(&co) {
            return;
        }

        let result = match self.try_step(&co, answer) {
            Ok(false) => return,
            Ok(true) => Ok(()),
            Err(e) => Err(e.to_string()),
        };

        if let Err(message) = &result
            && !self.host.scheduler.is_main(&co)
        {
            self.host.post(Event::Failure(message.clone()));
        }

        if let Err(e) = self.host.scheduler.end(&co, result) {
            self.host.post(Event::Failure(e.to_string()));
        }
    }

    // Whether the coroutine came to its end. One that the config closed by hand is over too.
    fn try_step(&self, co: &LuaThread, answer: Answer) -> LuaResult<bool> {
        let mut answer = answer;

        loop {
            if co.status() != LuaThreadStatus::Resumable {
                return Ok(true);
            }

            let args = answer.into_lua(&self.lua)?;
            let request: LuaValue = co.resume(args)?;

            if co.status() == LuaThreadStatus::Finished {
                return Ok(true);
            }

            match self.ask(co.clone(), request.clone())? {
                Some(now) => answer = now,
                None => {
                    self.host.scheduler.asked(co, request);

                    return Ok(false);
                }
            }
        }
    }
}
