use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[test]
fn closing_stdio_ends_the_output_for_whoever_reads_it() {
    let dir = std::env::temp_dir().join(format!("gau-stdio-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let config = dir.join("init.lua");
    std::fs::write(
        &config,
        "return function()
             coroutine.yield({ 'send', gauchito.stdio, 'hola' })
             coroutine.yield({ 'close', gauchito.stdio })
             coroutine.yield({ 'sleep', 3000 })
         end",
    )
    .unwrap();

    let started = Instant::now();
    let mut gau = Command::new(env!("CARGO_BIN_EXE_gau"))
        .arg("-c")
        .arg(&config)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = String::new();

    gau.stdout.take().unwrap().read_to_string(&mut out).unwrap();

    let took = started.elapsed();

    gau.kill().unwrap();
    gau.wait().unwrap();
    assert_eq!(out, "hola");
    assert!(took < Duration::from_secs(2), "the output ended after {took:?}");
}
