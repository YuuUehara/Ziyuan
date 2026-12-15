#![cfg(windows)]

use std::{
    fs,
    io::{self, BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use ziyuan_sandbox_windows::{
    DoorSpec, ExitOutcome, LaunchSpec, PipeDoorStream, SandboxCapability, SandboxMode,
    SandboxedStdio, ShellSpec, StdioSpec, probe_capability, run_sandboxed, run_sandboxed_with_mode,
    run_shell_sandboxed, run_shell_sandboxed_with_door, spawn_stdio_sandboxed,
    spawn_stdio_sandboxed_with_door,
};

static TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_temp_dir(label: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let seq = TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ziyuan-w1-test-{label}-{}-{seq}-{stamp}",
        std::process::id()
    ));
    fs::create_dir(&dir).unwrap();
    dir
}

mod w1_w2_isolation;
mod w3_pipes_and_door;
