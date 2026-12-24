//! A signal from outside closes the TUI as `q` does: progress saved, the tests stopped, the
//! terminal restored.
#![cfg(unix)]

use std::fs::{self, File};
use std::io::Read;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process, test_kill_process};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use rustix::termios::{LocalModes, Winsize, tcgetattr, tcsetwinsize};

const LEAVE_ALTERNATE_SCREEN: &str = "\x1b[?1049l";

/// `gauntlet run two_sum` in a pseudo-terminal, with a solution that never ends: its test is
/// running once this is made.
struct Session {
    home: PathBuf,
    gauntlet: Child,
    /// Kept open, so the terminal's modes can be read after gauntlet has exited.
    terminal: File,
    screen: Arc<Mutex<Vec<u8>>>,
    test: Pid,
}

impl Session {
    fn start(name: &str) -> Session {
        let home = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&home);
        let pid_file = home.join("test.pid");
        let attempt = home.join("data/gauntlet/runs/1/two_sum.rs");
        fs::create_dir_all(attempt.parent().unwrap()).unwrap();
        fs::write(
            &attempt,
            format!(
                "pub fn two_sum(_: &[i32], _: i32) -> Option<(usize, usize)> {{\n\
                 std::fs::write({pid_file:?}, std::process::id().to_string()).unwrap();\n\
                 loop {{ std::thread::park(); }}\n}}\n"
            ),
        )
        .unwrap();

        let controller = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&controller).unwrap();
        unlockpt(&controller).unwrap();
        let path = ptsname(&controller, Vec::new()).unwrap();
        let terminal = File::options()
            .read(true)
            .write(true)
            .open(path.to_str().unwrap())
            .unwrap();
        let size = Winsize {
            ws_row: 40,
            ws_col: 120,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        tcsetwinsize(&terminal, size).unwrap();

        let screen = Arc::new(Mutex::new(Vec::new()));
        let drawn = Arc::clone(&screen);
        thread::spawn(move || {
            let mut controller = File::from(controller);
            let mut chunk = [0; 4096];
            while let Ok(n @ 1..) = controller.read(&mut chunk) {
                drawn.lock().unwrap().extend_from_slice(&chunk[..n]);
            }
        });

        let gauntlet = Command::new(env!("CARGO_BIN_EXE_gauntlet"))
            .args(["run", "two_sum"])
            .env("TERM", "xterm-256color")
            .env("XDG_DATA_HOME", home.join("data"))
            .env("XDG_CACHE_HOME", home.join("cache"))
            .env("XDG_STATE_HOME", home.join("state"))
            .env(
                "GAUNTLET_CONTENT_DIR",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("content"),
            )
            .stdin(terminal.try_clone().unwrap())
            .stdout(terminal.try_clone().unwrap())
            .stderr(terminal.try_clone().unwrap())
            .spawn()
            .unwrap();
        let test = wait_for("the test to start", || {
            Pid::from_raw(fs::read_to_string(&pid_file).ok()?.parse().ok()?)
        });
        Session {
            home,
            gauntlet,
            terminal,
            screen,
            test,
        }
    }

    fn signal(&self, signal: Signal) {
        kill_process(Pid::from_child(&self.gauntlet), signal).unwrap();
    }

    fn exit_status(&mut self) -> ExitStatus {
        wait_for("gauntlet to exit", || self.gauntlet.try_wait().unwrap())
    }

    fn is_raw(&self) -> bool {
        !tcgetattr(&self.terminal)
            .unwrap()
            .local_modes
            .contains(LocalModes::ICANON | LocalModes::ECHO)
    }

    fn left_alternate_screen(&self) -> bool {
        String::from_utf8_lossy(&self.screen.lock().unwrap()).contains(LEAVE_ALTERNATE_SCREEN)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.gauntlet.kill();
        let _ = self.gauntlet.wait();
        let _ = kill_process(self.test, Signal::KILL);
        let _ = fs::remove_dir_all(&self.home);
    }
}

/// What `ready` returns once it's something.
fn wait_for<T>(what: &str, mut ready: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = ready() {
            return value;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "waited too long for {what}"
        );
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_signal_quits_as_q_does() {
    for signal in [Signal::TERM, Signal::HUP, Signal::INT] {
        let mut s = Session::start(&format!("signal-{}", signal.as_raw()));
        assert!(s.is_raw(), "{signal:?}: the TUI is up");

        s.signal(signal);
        let status = s.exit_status();
        assert_eq!(status.code(), Some(128 + signal.as_raw()), "{status:?}");
        assert!(!s.is_raw(), "{signal:?}: raw mode is off");
        wait_for("the alternate screen to close", || {
            s.left_alternate_screen().then_some(())
        });
        assert!(
            test_kill_process(s.test).is_err(),
            "{signal:?}: the test is still running"
        );
        let run = fs::read_to_string(s.home.join("data/gauntlet/run.json")).unwrap();
        assert!(run.contains(r#""paused":true"#), "{signal:?}: {run}");
    }
}

#[test]
fn a_second_signal_ends_a_gauntlet_that_is_stuck() {
    let mut s = Session::start("stuck");
    // Saving the run writes this file first: opening a pipe nobody reads never returns.
    let pipe = s.home.join("data/gauntlet/run.json.tmp");
    assert!(
        Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .unwrap()
            .success()
    );

    s.signal(Signal::TERM);
    thread::sleep(Duration::from_secs(1));
    assert_eq!(s.gauntlet.try_wait().unwrap(), None, "stuck saving the run");

    s.signal(Signal::TERM);
    assert_eq!(s.exit_status().signal(), Some(Signal::TERM.as_raw()));
}
