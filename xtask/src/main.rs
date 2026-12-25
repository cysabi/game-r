//! `cargo dev` — run `trunk serve` and the RCade dev shell together.
//!
//! Equivalent to running these two commands in separate terminals:
//!
//! ```text
//! trunk serve --port 8080
//! npx rcade@latest dev http://localhost:8080
//! ```
//!
//! The rcade shell is started only once trunk is actually listening, so it
//! doesn't open onto a connection-refused page while the first (slow) bevy
//! build is still running. When either process exits, or you press Ctrl+C,
//! both process trees are torn down.
//!
//! Extra arguments are forwarded to `trunk serve`, e.g. `cargo dev --release`.
//! Set `PORT` to use a port other than 8080.
//!
//! Set `RCADE_CABINET` to an RCade checkout's `cabinet/` directory to run that
//! cabinet from source instead of the latest release, e.g. to try plugin
//! versions that haven't shipped yet.

use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    install_ctrl_c_handler();

    let port: u16 = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080);
    let url = format!("http://localhost:{port}");
    let trunk_args: Vec<String> = std::env::args().skip(1).collect();

    // Run from the workspace root so trunk picks up Trunk.toml regardless of
    // which directory `cargo dev` was invoked from.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives one level below the workspace root");

    let mut trunk = match Command::new("trunk")
        .current_dir(root)
        .arg("serve")
        .arg("--port")
        .arg(port.to_string())
        .args(&trunk_args)
        .stdin(Stdio::null())
        .spawn()
    {
        Ok(child) => child,
        Err(err) => {
            eprintln!("[dev] failed to start `trunk serve`: {err}");
            eprintln!("[dev] install it with `cargo install trunk`");
            return ExitCode::FAILURE;
        }
    };

    // Wait for trunk to accept connections before launching the rcade shell.
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    eprintln!("[dev] waiting for trunk on {url} ...");
    loop {
        if interrupted() {
            eprintln!("[dev] interrupted; stopping trunk");
            kill_tree(&mut trunk);
            return ExitCode::SUCCESS;
        }
        if let Some(status) = poll(&mut trunk) {
            eprintln!("[dev] trunk exited ({status}) before serving; giving up");
            return ExitCode::FAILURE;
        }
        if TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    eprintln!("[dev] trunk is up, starting rcade shell");

    let mut rcade = match std::env::var_os("RCADE_CABINET") {
        Some(cabinet) => start_source_cabinet(root, std::path::Path::new(&cabinet), &url),
        None => start_released_cabinet(root, &url),
    };
    if rcade.is_empty() {
        kill_tree(&mut trunk);
        return ExitCode::FAILURE;
    }

    // Babysit everything; whichever dies first takes the rest down with it.
    loop {
        if interrupted() {
            eprintln!("[dev] interrupted; stopping trunk and rcade");
            rcade.iter_mut().for_each(kill_tree);
            kill_tree(&mut trunk);
            return ExitCode::SUCCESS;
        }
        if let Some(status) = poll(&mut trunk) {
            eprintln!("[dev] trunk exited ({status}); stopping rcade");
            rcade.iter_mut().for_each(kill_tree);
            return exit_code(status);
        }
        if let Some(status) = rcade.iter_mut().find_map(poll) {
            eprintln!("[dev] rcade exited ({status}); stopping trunk");
            rcade.iter_mut().for_each(kill_tree);
            kill_tree(&mut trunk);
            return exit_code(status);
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// `npx rcade@latest dev <url>`: the latest released cabinet.
fn start_released_cabinet(root: &std::path::Path, url: &str) -> Vec<Child> {
    // `npx` is a .cmd shim on Windows; std handles the cmd.exe indirection
    // when given the full file name.
    let npx = if cfg!(windows) { "npx.cmd" } else { "npx" };
    match Command::new(npx)
        .current_dir(root)
        .args(["rcade@latest", "dev", url])
        .stdin(Stdio::null())
        .spawn()
    {
        Ok(child) => vec![child],
        Err(err) => {
            eprintln!("[dev] failed to start `npx rcade@latest dev`: {err}");
            eprintln!("[dev] is Node.js installed and on PATH?");
            vec![]
        }
    }
}

/// `RCADE_CABINET=path/to/RCade/cabinet`: run the cabinet from an RCade
/// checkout, for plugins that aren't in a release yet. Mirrors its
/// `pnpm run dev`: build main + preload, serve the renderer with vite on
/// :5173, then start electron on this game's manifest.
fn start_source_cabinet(root: &std::path::Path, cabinet: &std::path::Path, url: &str) -> Vec<Child> {
    let pnpm = if cfg!(windows) { "pnpm.cmd" } else { "pnpm" };
    let manifest = root.join("rcade.manifest.json");
    let Some(name) = manifest_name(&manifest) else {
        eprintln!("[dev] couldn't read \"name\" from {}", manifest.display());
        return vec![];
    };

    eprintln!("[dev] building cabinet in {}", cabinet.display());
    for script in ["build:main", "build:preload"] {
        let built = Command::new(pnpm)
            .current_dir(cabinet)
            .args(["run", script])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .status();
        if !matches!(built, Ok(status) if status.success()) {
            eprintln!("[dev] `pnpm run {script}` failed in {}", cabinet.display());
            return vec![];
        }
    }

    let spawn = |args: &[&str]| {
        Command::new(pnpm)
            .current_dir(cabinet)
            .args(args)
            .stdin(Stdio::null())
            .spawn()
    };

    let mut vite = match spawn(&["exec", "vite", "--port", "5173", "--strictPort"]) {
        Ok(child) => child,
        Err(err) => {
            eprintln!("[dev] failed to start the cabinet's vite: {err}");
            return vec![];
        }
    };
    // vite binds `localhost`, which may be IPv6 only ([::1]).
    let up = || {
        [SocketAddr::from((Ipv4Addr::LOCALHOST, 5173)), SocketAddr::from((Ipv6Addr::LOCALHOST, 5173))]
            .iter()
            .any(|addr| TcpStream::connect_timeout(addr, Duration::from_millis(250)).is_ok())
    };
    while !up() {
        if interrupted() || poll(&mut vite).is_some() {
            kill_tree(&mut vite);
            return vec![];
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    // Pass the cabinet's arguments through RCADE_CABINET_ARGS: unpackaged, it
    // reads its own argv from index 3, which only lines up with the extra
    // flag in its own `dev:electron` script.
    let cabinet_args =
        format!("\"{}\" --dev --no-exit --override {name}@LOCAL={url}", manifest.display());
    let electron = Command::new(pnpm)
        .current_dir(cabinet)
        .args(["exec", "electron", "."])
        .env("RCADE_CABINET_ARGS", cabinet_args)
        .stdin(Stdio::null())
        .spawn();
    match electron {
        Ok(electron) => vec![vite, electron],
        Err(err) => {
            eprintln!("[dev] failed to start the cabinet's electron: {err}");
            kill_tree(&mut vite);
            vec![]
        }
    }
}

/// The manifest's top-level `"name"`, without pulling in a JSON parser:
/// it's the first `"name"` key in the file.
fn manifest_name(path: &std::path::Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    let rest = &text[text.find("\"name\"")? + "\"name\"".len()..];
    let rest = &rest[rest.find('"')? + 1..];
    Some(rest[..rest.find('"')?].to_string())
}

fn interrupted() -> bool {
    INTERRUPTED.load(Ordering::SeqCst)
}

/// Non-blocking check for whether a child has exited.
fn poll(child: &mut Child) -> Option<ExitStatus> {
    match child.try_wait() {
        Ok(status) => status,
        Err(err) => {
            eprintln!("[dev] error waiting on child process: {err}");
            None
        }
    }
}

fn exit_code(status: ExitStatus) -> ExitCode {
    if status.success() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Kill a child and everything it spawned.
///
/// `Child::kill` only hits the direct child. For `npx` that is a `cmd.exe`
/// shim (Windows) or a node wrapper (unix); the actual rcade cabinet lives a
/// couple of levels further down and would be orphaned.
fn kill_tree(child: &mut Child) {
    if child.try_wait().ok().flatten().is_some() {
        return; // already gone
    }
    let pid = child.id().to_string();
    if cfg!(windows) {
        let _ = Command::new("taskkill")
            .args(["/T", "/F", "/PID", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    } else {
        // Best effort: terminate direct children first, then the child itself.
        let _ = Command::new("pkill")
            .args(["-TERM", "-P", &pid])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

// ---------------------------------------------------------------------------
// Ctrl+C handling (no external crates)
//
// We handle Ctrl+C ourselves rather than letting the default handler kill this
// process, so that we get a chance to tear down both process trees. On Windows
// this also suppresses cmd.exe's "Terminate batch job (Y/N)?" prompt, which
// would otherwise appear because npx.cmd is a batch file.
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn install_ctrl_c_handler() {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(
            handler: Option<unsafe extern "system" fn(ctrl_type: u32) -> i32>,
            add: i32,
        ) -> i32;
    }
    unsafe extern "system" fn handler(_ctrl_type: u32) -> i32 {
        INTERRUPTED.store(true, Ordering::SeqCst);
        1 // handled; don't terminate the process
    }
    // SAFETY: plain Win32 call with a valid `extern "system"` callback.
    unsafe {
        SetConsoleCtrlHandler(Some(handler), 1);
    }
}

#[cfg(unix)]
fn install_ctrl_c_handler() {
    const SIGINT: i32 = 2;
    const SIGTERM: i32 = 15;
    unsafe extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }
    extern "C" fn handler(_signum: i32) {
        // Only an atomic store: async-signal-safe.
        INTERRUPTED.store(true, Ordering::SeqCst);
    }
    // SAFETY: installing an async-signal-safe handler via libc `signal`.
    unsafe {
        signal(SIGINT, handler as usize);
        signal(SIGTERM, handler as usize);
    }
}

#[cfg(not(any(windows, unix)))]
fn install_ctrl_c_handler() {}
