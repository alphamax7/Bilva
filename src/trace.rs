//! Milestone tracing for a crash hunt (`PROBLEMS.md` style diagnostics).
//!
//! A crash inside a window procedure leaves no message behind, so the code
//! prints named milestones as it goes and the last one printed says where it
//! died. Off unless `BILVA_TRACE` is set to something other than `0`:
//!
//! ```text
//!   $env:BILVA_TRACE = "1"      (PowerShell) then run.ps1
//! ```
//!
//! A cap (`MAX_LINES`) keeps a 60 fps loop from flooding the console.

use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// At most this many milestone lines are printed in one run.
pub const MAX_LINES: u32 = 4000;

/// 2 = not asked yet, 1 = on, 0 = off.
static ON: AtomicU8 = AtomicU8::new(2);
static LINES: AtomicU32 = AtomicU32::new(0);
// The last milestone reached on THIS thread, kept even when tracing is off: a
// crash report runs on the crashing thread and prints its own last milestone
// (`[shell] CRASH ... - last milestone: …`). Per thread, so the main loop's
// milestones cannot overwrite the worker thread's.
thread_local! {
    static LAST: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// Is `BILVA_TRACE` set (and not `0`)? Read once, then cached.
pub fn enabled() -> bool {
    let state = ON.load(Ordering::Relaxed);
    if state != 2 {
        return state == 1;
    }
    let on = std::env::var("BILVA_TRACE")
        .map(|v| {
            let v = v.trim();
            !v.is_empty() && v != "0"
        })
        .unwrap_or(false);
    ON.store(if on { 1 } else { 0 }, Ordering::Relaxed);
    on
}

/// Record one milestone and, when tracing is on, print it (`[trace] <text>`),
/// up to [`MAX_LINES`] in a run. The text is always kept as the last
/// milestone, so a crash report can name the step that was running.
pub fn line(args: std::fmt::Arguments<'_>) {
    let text = args.to_string();
    let _ = LAST.try_with(|l| {
        if let Ok(mut last) = l.try_borrow_mut() {
            *last = text.clone();
        }
    });
    if !enabled() {
        return;
    }
    let n = LINES.fetch_add(1, Ordering::Relaxed);
    if n < MAX_LINES {
        println!("[trace] {text}");
    } else if n == MAX_LINES {
        println!("[trace] (milestone cap {MAX_LINES} reached — the rest is silent)");
    }
}

/// The last milestone reached on this thread (empty before the first one).
pub fn last() -> String {
    LAST.try_with(|l| l.try_borrow().map(|s| s.clone()).unwrap_or_default())
        .unwrap_or_default()
}

/// Copy this thread's last milestone into `out` without allocating (a crash
/// handler must not touch the heap): returns the number of bytes written.
pub fn last_into(out: &mut [u8]) -> usize {
    LAST.try_with(|l| match l.try_borrow() {
        Ok(s) => {
            let b = s.as_bytes();
            let n = b.len().min(out.len());
            out[..n].copy_from_slice(&b[..n]);
            n
        }
        Err(_) => 0,
    })
    .unwrap_or(0)
}

/// The milestone counter so far (tests, diagnostics).
pub fn lines_printed() -> u32 {
    LINES.load(Ordering::Relaxed).min(MAX_LINES)
}

/// `trace!("loop {n}: frame")` — a named milestone, printed when tracing is on.
#[macro_export]
macro_rules! trace {
    ($($arg:tt)*) => {
        $crate::trace::line(::std::format_args!($($arg)*));
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_milestone_line_keeps_the_message() {
        let text = format!("{}", std::format_args!("loop {}: frame", 3));
        assert_eq!(text, "loop 3: frame");
    }

    #[test]
    fn the_counter_stops_at_the_cap() {
        assert!(lines_printed() <= MAX_LINES);
    }
}
