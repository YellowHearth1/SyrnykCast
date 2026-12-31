//! A mistake of the program in one connection must not end the stream for everybody.
//!
//! The relay is one thread for the broadcaster and every viewer, and what their browsers and any
//! stranger send to the media port is read by large libraries. Each step of a connection runs inside
//! [`alone`]: when the program fails in it, that connection ends and the others go on.

use std::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind};

thread_local! {
    /// Set while this thread works for one connection.
    static WORKING: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread works for one connection right now: the server's guard, which stops the
/// process after a mistake anywhere else, must let such a mistake pass.
#[must_use]
pub fn working() -> bool {
    WORKING.get()
}

/// Does a piece of work for one connection; `None` when the program failed in it. The caller must not
/// use what the work had in its hands any more.
pub fn alone<T>(work: impl FnOnce() -> T) -> Option<T> {
    WORKING.set(true);
    let done = catch_unwind(AssertUnwindSafe(work));
    WORKING.set(false);
    done.ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mistake_ends_the_work_and_the_mark() {
        assert_eq!(alone(|| (working(), 7)), Some((true, 7)));
        assert_eq!(alone(|| -> u8 { panic!("a mistake") }), None);
        assert!(!working());
    }
}
