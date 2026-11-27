use std::path::PathBuf;

use anyhow::Context;
use gauchito_script::ScriptRuntime;
use gauchito_ui::{Screen, terminal};
use tokio::sync::mpsc;

// One thread: Lua is not Send, so every task runs on this LocalSet.
#[tokio::main(flavor = "current_thread")]
async fn main() {
    let argv = std::env::args().skip(1).collect();
    let result = tokio::task::LocalSet::new().run_until(run(argv)).await;
    if let Err(e) = result {
        eprintln!("gau: {e:#}");
        std::process::exit(1);
    }
}

#[derive(Debug, Default, PartialEq)]
struct Cli {
    version: bool,
    config: Option<PathBuf>,
    rest: Vec<String>,
}

// The host keeps its flags and hands the rest to the config; after `--` it all goes to the config.
fn parse(argv: Vec<String>) -> anyhow::Result<Cli> {
    let mut cli = Cli::default();
    let mut args = argv.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--" => {
                cli.rest.extend(&mut args);
                break;
            }
            "--version" => cli.version = true,
            "-c" => cli.config = Some(args.next().context("-c needs a path")?.into()),
            _ => cli.rest.push(arg),
        }
    }
    Ok(cli)
}

async fn run(argv: Vec<String>) -> anyhow::Result<()> {
    let cli = parse(argv)?;
    // Before the config, so it works when the config is broken.
    if cli.version {
        println!("gau {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }

    let (input, rx) = mpsc::unbounded_channel();
    let script = ScriptRuntime::new(cli.rest, rx)?;
    let config = cli.config.unwrap_or_else(gauchito_core::paths::init_file);
    script.load_config(&config)?;

    let (screen, _restore) = terminal::new(input.clone())?.unzip();
    terminal::watch_signals(input)?;
    script.start(screen.map(|screen| Box::new(screen) as Box<dyn Screen>))?;

    let outcome = loop {
        script.run_ready();
        if let Some(e) = script.error() {
            break Err(anyhow::anyhow!(e));
        }
        if script.done() {
            break Ok(());
        }
        script.woken().await;
    };
    // Also on an error: a file still being written is never left half done.
    script.writes_done().await;
    outcome
}

#[cfg(test)]
#[path = "tests/main.rs"]
mod tests;
