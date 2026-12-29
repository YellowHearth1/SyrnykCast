//! Requests from one address take turns, so a flood slows down only the one who floods.
//!
//! The limit of connections (`door`) does not see behind Caddy: every visitor comes from this
//! computer then, and one HTTP/2 connection carries hundreds of requests at once. The database does
//! one thing at a time, so a thousand requests of one stranger stood in front of everybody else's.
//! Here one address has at most [`AT_ONCE`] requests in work; the next ones wait for their turn in
//! order and nobody is refused for a busy moment: a whole mobile network can stand behind one
//! address and open the page together when a broadcast begins. Only a queue longer than [`WAITING`],
//! or a turn that does not come in [`PATIENCE`], ends in «too many requests».
//!
//! Only reading (`GET` and `HEAD`) is counted: requests that change something have limits of their own, and their
//! bodies may arrive slowly, which must not hold the turns of the neighbours. Home networks and this
//! computer have no limit, as at the door.

use super::ApiError;
use axum::extract::{Request, State};
use axum::http::Method;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// Requests of one address in work at the same time. One takes a few milliseconds, so this passes
/// thousands a second.
const AT_ONCE: usize = 32;
/// Requests of one address that may wait: about forty pages opened in the same moment.
const WAITING: usize = 4000;
/// How long a request waits for its turn.
const PATIENCE: Duration = Duration::from_secs(20);

struct Lane {
    turns: Arc<Semaphore>,
    /// Requests in work and waiting.
    present: usize,
}

/// The addresses that have requests now; an address leaves with its last request.
#[derive(Default)]
pub(super) struct Turns {
    lanes: Mutex<HashMap<IpAddr, Lane>>,
}

/// A request's place among those of its address.
struct Place {
    turns: Arc<Turns>,
    group: IpAddr,
}

/// A request's turn: the place and the right to work now.
struct Turn {
    _permit: OwnedSemaphorePermit,
    _place: Place,
}

impl Drop for Place {
    fn drop(&mut self) {
        let mut lanes = self
            .turns
            .lanes
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(lane) = lanes.get_mut(&self.group) {
            lane.present = lane.present.saturating_sub(1);
            if lane.present == 0 {
                lanes.remove(&self.group);
            }
        }
    }
}

impl Turns {
    /// Waits for a turn; `None` when the address has too many requests already.
    async fn take(self: &Arc<Self>, group: IpAddr, patience: Duration) -> Option<Turn> {
        let (turns, place) = {
            let mut lanes = self.lanes.lock().unwrap_or_else(PoisonError::into_inner);
            let lane = lanes.entry(group).or_insert_with(|| Lane {
                turns: Arc::new(Semaphore::new(AT_ONCE)),
                present: 0,
            });
            if lane.present >= AT_ONCE + WAITING {
                return None;
            }
            lane.present += 1;
            let place = Place {
                turns: Arc::clone(self),
                group,
            };
            (Arc::clone(&lane.turns), place)
        };
        let permit = tokio::time::timeout(patience, turns.acquire_owned())
            .await
            .ok()?
            .ok()?;
        Some(Turn {
            _permit: permit,
            _place: place,
        })
    }
}

/// Lets a request in when its address has a turn. The turn ends when the answer is ready, so a slow
/// download does not keep it.
pub(super) async fn take_turn(
    State(turns): State<Arc<Turns>>,
    request: Request,
    next: Next,
) -> Response {
    let group = super::current_client().map(syrnyk_media::address_group);
    let Some(group) = group.filter(|group| {
        matches!(*request.method(), Method::GET | Method::HEAD)
            && !syrnyk_media::home_network(*group)
    }) else {
        return next.run(request).await;
    };
    let Some(_turn) = turns.take(group, PATIENCE).await else {
        return ApiError::TooMany.into_response();
    };
    next.run(request).await
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const FLOODER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(192, 0, 2, 10));
    const VIEWER: IpAddr = IpAddr::V4(std::net::Ipv4Addr::new(198, 51, 100, 7));
    const SOON: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn a_flood_from_one_address_waits_while_others_go_on() {
        let turns = Arc::new(Turns::default());
        let mut working = Vec::new();
        for _ in 0..AT_ONCE {
            working.push(turns.take(FLOODER, SOON).await.unwrap());
        }
        assert!(turns.take(FLOODER, SOON).await.is_none(), "no turn is free");
        assert!(turns.take(VIEWER, SOON).await.is_some());
        // The next in the queue goes on as soon as one is done.
        let next = tokio::spawn({
            let turns = Arc::clone(&turns);
            async move { turns.take(FLOODER, Duration::from_secs(5)).await.is_some() }
        });
        tokio::task::yield_now().await;
        working.pop();
        assert!(next.await.unwrap());
        drop(working);
        assert!(
            turns.lanes.lock().unwrap().is_empty(),
            "nobody is remembered"
        );
    }

    #[tokio::test]
    async fn the_queue_of_one_address_has_an_end_and_given_up_requests_leave_it() {
        let turns = Arc::new(Turns::default());
        let mut working = Vec::new();
        for _ in 0..AT_ONCE {
            working.push(turns.take(FLOODER, SOON).await.unwrap());
        }
        let waiting: Vec<_> = (0..WAITING)
            .map(|_| {
                let turns = Arc::clone(&turns);
                tokio::spawn(async move { turns.take(FLOODER, PATIENCE).await.is_some() })
            })
            .collect();
        while turns.lanes.lock().unwrap()[&FLOODER].present < AT_ONCE + WAITING {
            tokio::task::yield_now().await;
        }
        // Refused at once, without waiting.
        assert!(turns.take(FLOODER, PATIENCE).await.is_none());
        for request in waiting {
            request.abort();
            let _ = request.await;
        }
        assert_eq!(turns.lanes.lock().unwrap()[&FLOODER].present, AT_ONCE);
        drop(working);
        assert!(turns.lanes.lock().unwrap().is_empty());
    }
}
