//! The signals that ask a program to stop. The TUI quits on one as it does on `q`: progress saved,
//! the tests in flight stopped, the terminal restored.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The last such signal received, or 0. Always 0 on Windows, which has none.
pub struct Signals(Arc<AtomicUsize>);

impl Signals {
    /// Catch SIGTERM, SIGINT (from outside: Ctrl-C is a key to the TUI) and SIGHUP from now on.
    pub fn listen() -> Signals {
        let signals = Signals(Arc::default());
        #[cfg(unix)]
        if let Err(e) = signals.register() {
            tracing::warn!("catching signals: {e}");
        }
        signals
    }

    /// A second SIGTERM or SIGINT has its default action, in case quitting is stuck. A second
    /// SIGHUP hasn't: closing a terminal sends one from the shell and another from the system.
    #[cfg(unix)]
    fn register(&self) -> std::io::Result<()> {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        use signal_hook::flag;
        use std::sync::atomic::AtomicBool;

        let quitting = Arc::new(AtomicBool::new(false));
        for signal in [SIGTERM, SIGINT, SIGHUP] {
            // Before the flag is set, so the first signal doesn't count as the second.
            if signal != SIGHUP {
                flag::register_conditional_default(signal, Arc::clone(&quitting))?;
            }
            flag::register(signal, Arc::clone(&quitting))?;
            let number = usize::try_from(signal).map_err(std::io::Error::other)?;
            flag::register_usize(signal, Arc::clone(&self.0), number)?;
        }
        Ok(())
    }

    /// Once a signal has arrived, what to exit with: 128 + the signal, as shells report it.
    pub fn exit_status(&self) -> Option<i32> {
        match self.0.load(Ordering::SeqCst) {
            0 => None,
            signal => i32::try_from(128 + signal).ok(),
        }
    }
}
