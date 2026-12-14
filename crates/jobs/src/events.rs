//! The pipeline's events published over agency's route where its own routes are served apart (docs/api.md,
//! 「Events」): one at a time, in the order they were published.

use std::sync::OnceLock;
use std::time::Duration;

use bmo_agency_client::{AgencyClient, PublishedEvent};
use serde_json::Value;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};

// Filled as the pipeline's routes are served apart, before anything of it publishes.
static OVER: OnceLock<EventsOver> = OnceLock::new();

/// The pipeline's events on their way to an agency reached by its routes with the control token.
pub struct EventsOver {
  queued: UnboundedSender<PublishedEvent>,
}

impl EventsOver {
  /// The sender toward the agency at `base`, asking a drained or unanswered post again after `again`.
  pub fn new(base: &str, token: &str, again: Duration) -> Result<Self, String> {
    let client = AgencyClient::new(base, token)?;
    let (queued, mut events) = unbounded_channel::<PublishedEvent>();

    tokio::spawn(async move {
      while let Some(event) = events.recv().await {
        let posted = crate::sessions::asked_after("event", again, || client.create_events(&event)).await;

        if let Err(why) = posted {
          eprintln!("agency: a job's {} event was not published: {why}", event.kind);
        }
      }
    });

    Ok(Self { queued })
  }

  pub fn publish(&self, kind: &str, data: Value) {
    let event = PublishedEvent {
      kind: kind.to_owned(),
      data,
    };

    // The sending task holds the other end as long as this sender stands.
    let _ = self.queued.send(event);
  }
}

/// Has the pipeline publish its events over the routes of the agency at `base`.
pub fn stand(base: &str, token: &str) {
  let again = Duration::from_secs(agency_server::drain::retry_after());
  let over = EventsOver::new(base, token, again).expect("a bound address reads");

  OVER.get_or_init(|| over);
}

pub fn over() -> Option<&'static EventsOver> {
  OVER.get()
}
