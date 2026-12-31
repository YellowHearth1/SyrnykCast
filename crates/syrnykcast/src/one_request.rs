//! A mistake of the program in answering one person must not end the stream for everybody.
//!
//! A panic in a background task still stops the whole server, and its service manager starts it
//! again: half a server that looks alive is worse than a short break. A panic while a page, an
//! API request or an open chat is served ends only that request or that chat, and one in a
//! viewer's connection to the video only that connection (`syrnyk_media::one_session`).

use std::any::Any;
use std::future::Future;
use std::panic::{AssertUnwindSafe, Location};

use futures_util::FutureExt;

tokio::task_local! {
    /// Set while one person's request is being served.
    static SERVING: ();
}

/// Serves one request or one open connection; `None` when the program failed in it.
///
/// What the failed work left half done is undone as when a visitor closes the page: a database
/// transaction rolls back, and places taken in the counters are freed.
pub async fn alone<F: Future>(work: F) -> Option<F::Output> {
    SERVING
        .scope((), AssertUnwindSafe(work).catch_unwind())
        .await
        .ok()
}

/// Carries the mark of a request to a thread that does part of its work.
pub fn carried<T>(work: impl FnOnce() -> T) -> impl FnOnce() -> T {
    let serving = is_served();
    move || {
        if serving {
            SERVING.sync_scope((), work)
        } else {
            work()
        }
    }
}

fn is_served() -> bool {
    SERVING.try_with(|()| ()).is_ok()
}

/// The words of a panic that are safe to log. A message put together at run time may quote what a
/// person wrote, or a key, so only those fixed in the program are kept.
fn safe_words(payload: &(dyn Any + Send)) -> &'static str {
    payload
        .downcast_ref::<&'static str>()
        .copied()
        .unwrap_or("the message is left out, it may quote private data")
}

fn place(location: Option<&Location<'_>>) -> String {
    location.map_or_else(
        || "unknown place".to_owned(),
        |location| {
            format!(
                "{}:{}:{}",
                location.file(),
                location.line(),
                location.column()
            )
        },
    )
}

/// From now on a panic outside of a request ends the process at once, and every panic is logged
/// with its place in the program and without private data. For the running server only.
pub fn guard_process() {
    std::panic::set_hook(Box::new(|info| {
        let place = place(info.location());
        let what = safe_words(info.payload());
        if is_served() {
            tracing::error!(%place, %what, "the program failed in one request; the others go on");
        } else if syrnyk_media::one_session::working() {
            tracing::error!(%place, %what, "the program failed in one connection to the stream; the others go on");
        } else {
            tracing::error!(%place, %what, "the program failed; the server stops");
            std::process::abort();
        }
    }));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    /// Runs this test again in a process of its own, as a panic hook belongs to the whole one.
    fn ends_well(case: &str) -> bool {
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "one_request::tests::a_panic_in_a_process_of_its_own",
            ])
            .args(["--ignored", "--nocapture"])
            .env("SYRNYK_TEST_PANIC", case)
            .output()
            .unwrap()
            .status
            .success()
    }

    #[test]
    fn only_a_panic_outside_of_requests_stops_the_server() {
        assert!(ends_well("request"));
        assert!(ends_well("thread of a request"));
        assert!(ends_well("connection to the video"));
        assert!(!ends_well("background task"));
        assert!(!ends_well("thread of a background task"));
    }

    #[tokio::test]
    #[ignore = "started by the test above in a process of its own"]
    async fn a_panic_in_a_process_of_its_own() {
        let Ok(case) = std::env::var("SYRNYK_TEST_PANIC") else {
            return;
        };
        guard_process();
        let fail = || -> u8 { panic!("a mistake") };
        match case.as_str() {
            "request" => assert_eq!(alone(async { fail() }).await, None),
            "thread of a request" => {
                let answer = alone(async {
                    tokio::task::spawn_blocking(carried(fail))
                        .await
                        .map_err(|_| "the thread failed")
                });
                assert_eq!(answer.await, Some(Err("the thread failed")));
            }
            "connection to the video" => {
                assert_eq!(syrnyk_media::one_session::alone(fail), None);
            }
            "background task" => {
                let _ = tokio::spawn(async move { fail() }).await;
            }
            _ => {
                let _ = tokio::task::spawn_blocking(carried(fail)).await;
            }
        }
    }

    #[tokio::test]
    async fn finished_work_gives_its_answer() {
        assert_eq!(alone(async { 7 }).await, Some(7));
    }

    #[test]
    fn a_message_that_may_quote_somebody_is_not_logged() {
        let fixed: Box<dyn Any + Send> = Box::new("attempt to add with overflow");
        assert_eq!(safe_words(&*fixed), "attempt to add with overflow");
        let quoting: Box<dyn Any + Send> = Box::new("byte index 1 of `таємне`".to_owned());
        assert!(!safe_words(&*quoting).contains("таємне"));
    }
}
