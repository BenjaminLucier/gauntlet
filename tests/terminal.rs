//! `gauntlet` without a terminal: what needs one says so before it starts anything, and the rest
//! works.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

/// A home of its own for each test, removed after it.
struct Home(PathBuf);

impl Home {
    fn new(name: &str) -> Home {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        Home(dir)
    }

    fn data(&self) -> PathBuf {
        self.0.join("data").join("gauntlet")
    }

    /// Run gauntlet with nothing on stdin, and stdout and stderr captured.
    fn gauntlet(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_gauntlet"))
            .args(args)
            .env("HOME", &self.0)
            .env("XDG_DATA_HOME", self.0.join("data"))
            .env("XDG_CACHE_HOME", self.0.join("cache"))
            .env("XDG_STATE_HOME", self.0.join("state"))
            .env(
                "GAUNTLET_CONTENT_DIR",
                Path::new(env!("CARGO_MANIFEST_DIR")).join("content"),
            )
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_tui_needs_a_terminal_and_starts_nothing_without_one() {
    let home = Home::new("no-terminal");
    for args in [&[][..], &["two_sum"], &["stats"], &["run", "two_sum"]] {
        let out = home.gauntlet(args);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert_eq!(stderr.lines().count(), 1, "{args:?}: {stderr}");
        assert!(stderr.contains("terminal"), "{args:?}: {stderr}");
        assert!(out.stdout.is_empty(), "{args:?}");
        for file in ["events.jsonl", "run.json", "two_sum.rs", "runs"] {
            assert!(!home.data().join(file).exists(), "{args:?} made {file}");
        }
    }
}

#[test]
fn commands_that_only_print_do_not_need_one() {
    let home = Home::new("only-prints");
    for (args, code) in [
        (&["--help"][..], 0),
        (&["review"], 0),
        (&["run", "--clean"], 0),
        (&["run", "--delete"], 1),
        (&["reset", "--yes"], 0),
    ] {
        let out = home.gauntlet(args);
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert!(!out.stdout.is_empty(), "{args:?}");
        assert!(out.stderr.is_empty(), "{args:?}");
    }
}
