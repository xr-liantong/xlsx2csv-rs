fn main() {
    // Issue #15: upstream is CPython, which leaves SIGPIPE at its default
    // disposition. When a downstream reader closes the pipe (`xlsx2csv f.xlsx |
    // head -1`) it is killed by signal 13: rc 141, empty stderr. Rust's std sets
    // SIGPIPE to SIG_IGN at startup, so the same write surfaces as an io::Error
    // and the port exited 1 with "Broken pipe (os error 32)" on stderr -- a
    // human-readable line that `set -o pipefail` scripts treat as a real error.
    #[cfg(unix)]
    restore_default_sigpipe();
    std::process::exit(xlsx2csv_rs::cli::run());
}

/// Put SIGPIPE back to SIG_DFL before any output happens.
#[cfg(unix)]
fn restore_default_sigpipe() {
    const SIGPIPE: i32 = 13;
    const SIG_DFL: usize = 0;
    extern "C" {
        fn signal(signum: i32, handler: usize) -> usize;
    }
    // Safety: `signal` is async-signal-safe, SIG_DFL is a valid disposition for
    // SIGPIPE, and this runs before any thread or output stream exists.
    unsafe {
        signal(SIGPIPE, SIG_DFL);
    }
}
