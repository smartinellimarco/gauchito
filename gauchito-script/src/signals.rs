use std::rc::Rc;

use tokio::signal::unix::{SignalKind, signal};

use crate::Event;
use crate::host::Host;

pub(crate) fn watch(host: Rc<Host>) -> anyhow::Result<()> {
    let mut term = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;

    tokio::task::spawn_local(async move {
        loop {
            let name = tokio::select! {
                _ = term.recv() => "term",
                _ = hangup.recv() => "hup",
            };

            host.post(Event::Signal(name));
        }
    });

    Ok(())
}
