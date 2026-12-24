# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]
## [0.2.4](https://github.com/BenjaminLucier/gauntlet/compare/v0.2.3...v0.2.4) - 2026-12-24

### Fixed

- Keep the log whole when the disk is full ([#48](https://github.com/BenjaminLucier/gauntlet/pull/48))

## [0.2.3](https://github.com/BenjaminLucier/gauntlet/compare/v0.2.2...v0.2.3) - 2026-12-24

### Fixed

- Stop an endless test run after gauntlet is killed ([#37](https://github.com/BenjaminLucier/gauntlet/pull/37))
- Restore extracted problems that went missing from the cache ([#38](https://github.com/BenjaminLucier/gauntlet/pull/38))
- Rebuild a run whose saved times are impossible ([#39](https://github.com/BenjaminLucier/gauntlet/pull/39))
- Say that the gauntlet needs a terminal instead of panicking ([#43](https://github.com/BenjaminLucier/gauntlet/pull/43))
- Quit properly on SIGTERM, SIGHUP and SIGINT ([#44](https://github.com/BenjaminLucier/gauntlet/pull/44))
- Name the file that couldn't be written or deleted ([#45](https://github.com/BenjaminLucier/gauntlet/pull/45))

### Documentation

- Remove references to problem numbers ([#40](https://github.com/BenjaminLucier/gauntlet/pull/40))
- Correct what happens to slow solutions, the check limit and review ([#47](https://github.com/BenjaminLucier/gauntlet/pull/47))

## [0.2.2](https://github.com/BenjaminLucier/gauntlet/compare/v0.2.1...v0.2.2) - 2026-12-22

### Added

- Review problems on an FSRS schedule ([#32](https://github.com/BenjaminLucier/gauntlet/pull/32))

## [0.2.1](https://github.com/BenjaminLucier/gauntlet/compare/v0.2.0...v0.2.1) - 2026-12-12

### Added

- Blue accent and a marker for the selection ([#27](https://github.com/BenjaminLucier/gauntlet/pull/27))

### Fixed

- Tables in problem statements fit the Info pane ([#26](https://github.com/BenjaminLucier/gauntlet/pull/26))

## [0.2.0](https://github.com/BenjaminLucier/gauntlet/compare/v0.1.3...v0.2.0) - 2026-12-12

### Added

- **Breaking:** Colours come from the terminal's own scheme ([#24](https://github.com/BenjaminLucier/gauntlet/pull/24))

### Changed

- Replace color-eyre with anyhow ([#17](https://github.com/BenjaminLucier/gauntlet/pull/17))
- Format with rustfmt defaults and parse arguments with clap ([#18](https://github.com/BenjaminLucier/gauntlet/pull/18))
- Errors are handled with anyhow instead of color-eyre. Every error, expected
  or not, prints as one `error: …` line with its causes, and exits 1; an
  unexpected one is also written in full to the log. A panic in the TUI still
  restores the terminal first.
- Colours follow the terminal's own colour scheme instead of Catppuccin:
  gauntlet draws in the terminal's named colours, with dim secondary text and
  reverse-video selection, and no background colours. It no longer asks the
  terminal for its background, and `GAUNTLET_THEME` is gone. Code in problem
  statements is highlighted in the same named colours.
- The progress bars on the Stats pages are drawn as a line.
- The plain-text commands write their colours through anstream: none when the
  output isn't a terminal, so piping `gauntlet check` gives plain text.
  Confirmation prompts go to stderr.
- `gauntlet check` ends quietly when its output pipe is closed.

## [0.1.3](https://github.com/BenjaminLucier/gauntlet/compare/v0.1.2...v0.1.3) - 2026-11-27

### Fixed

- Give rust-analyzer std and clippy-on-save in the data directory ([#10](https://github.com/BenjaminLucier/gauntlet/pull/10))


## [0.1.2](https://github.com/BenjaminLucier/gauntlet/compare/v0.1.1...v0.1.2) - 2026-11-17

### Fixed

- Linux release builds: the musl archives need a C compiler for Oniguruma,
  which syntect uses for highlighting. 0.1.1 was tagged but never published;
  0.1.2 is the first release on GitHub Releases and in the Homebrew tap, with
  0.1.1's changes.

## [0.1.1](https://github.com/BenjaminLucier/gauntlet/compare/v0.1.0...v0.1.1) - 2026-11-17

### Changed

- Dates and times are handled with jiff instead of chrono, which is no
  longer maintained (RUSTSEC-2026-0543). History written by 0.1.0 reads the
  same.

## [0.1.0](https://github.com/BenjaminLucier/gauntlet/releases/tag/v0.1.0) - 2026-11-17

The first release.

### Added

- 128 problems in 22 sections: two Rust Toolkit sections of standard-library
  drills, interview problems grouped by technique, and data structures and
  algorithms built from scratch. Each has a statement with Rust notes, 2–3
  hints, a template, a reference solution and 12 to 30 tests.
- Completionist mode: opens your next unsolved problem, tests it every time
  you save, and asks after each solve how trivial it felt. Working files hold
  only your code; the tests are attached when it is compiled.
- Review: `gauntlet review [scope]` brings back the problems you last rated
  1 or 2, hardest and least recently solved first, then those whose best
  solution is well off the reference solution's runtime or memory.
- Runtime and memory: every pass shows how long the tests took (run one at a
  time) and their peak memory, against the reference solution measured the
  same way on your machine and cached. Speed never fails a solution: the
  30-second limit only stops a hang. A solution well off the reference's
  pace (by a ratio and a margin, so startup and noise don't count) gets a
  nudge, is marked `▲` in the stats and is suggested for review. Each solve
  records its measurements; old logs without them still load.
- Timed runs over the whole gauntlet, a section or a problem, with personal
  bests per problem, section and the whole gauntlet, a sum of best, and
  split times. `gauntlet run --delete` abandons a run; `gauntlet run --clean`
  deletes the code of finished runs.
- Statistics: progress per section, ratings, suggested review, solve history
  per problem with each solve's runtime and memory, your best of each
  against the reference, a streak, and runs with their PBs.
- A clippy review of your attempt, one key away.
- The problems are embedded in the binary. Your progress and working files
  live in `$XDG_DATA_HOME/gauntlet` (`%APPDATA%\gauntlet` on Windows), with a
  `rust-project.json` for rust-analyzer; one gauntlet at a time can have it
  open.
- The toolchain is checked when it's needed: rustc (1.91 or later) when
  gauntlet starts, clippy when you ask for a review, and a compile that
  fails for want of a linker says what to install on your platform.
- `gauntlet reset` deletes gauntlet's own files in the data directory and
  nothing else.
- Maintainer commands: `gauntlet check` verifies every reference solution,
  template and hint, and `gauntlet readme` regenerates the problem index.
- macOS, Linux and Windows. Installs with Homebrew, a PowerShell script on
  Windows, `cargo install` or `cargo binstall`, or from the archives on
  GitHub Releases.
