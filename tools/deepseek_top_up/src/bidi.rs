//! A WebDriver BiDi connection to the browser the call started: commands sent as JSON over its loopback
//! WebSocket, each answered by the reply carrying its id; the events the browser sends are read and let go.
//!
//! No maintained Rust client of WebDriver BiDi stands to build on, so the protocol's commands are written here as
//! the JSON objects the specification defines, over a maintained WebSocket client and serde_json.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tokio_tungstenite::tungstenite::Message;

type Sink = futures_util::stream::SplitSink<
  tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
  Message,
>;
/// The commands awaiting their reply; none once the connection is gone, so no later command waits for one.
type Waiting = Arc<Mutex<Option<HashMap<u64, oneshot::Sender<Value>>>>>;

/// Why a command was not answered as asked. Of an error reply only the protocol's `error` code is kept, since the
/// reply's own words may quote what a page held.
#[derive(Debug, Clone)]
pub enum Unanswered {
  Refused(String),
  /// No reply within this wait.
  Silent(Duration),
  Gone,
}

impl fmt::Display for Unanswered {
  fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
    match self {
      Self::Refused(code) => write!(out, "it answered with the error `{code}`"),
      Self::Silent(waited) => write!(out, "it gave no answer within {} seconds", waited.as_secs()),
      Self::Gone => out.write_str("its connection closed"),
    }
  }
}

/// One session on the browser's WebDriver BiDi endpoint.
pub struct Connection {
  sink: tokio::sync::Mutex<Sink>,
  waiting: Waiting,
  next: AtomicU64,
  reader: JoinHandle<()>,
  /// How long a command is waited on.
  patience: Duration,
}

impl Connection {
  /// A session opened on the endpoint the browser announced, its commands each waited on for `patience`.
  pub async fn open(endpoint: &str, patience: Duration) -> Result<Self, String> {
    let address = format!("{}/session", endpoint.trim_end_matches('/'));
    let (socket, _) = tokio::time::timeout(patience, tokio_tungstenite::connect_async(address.as_str()))
      .await
      .map_err(|_| format!("its endpoint did not answer within {} seconds", patience.as_secs()))?
      .map_err(|why| format!("its endpoint did not answer: {why}"))?;
    let (sink, mut stream) = socket.split();
    let waiting: Waiting = Arc::new(Mutex::new(Some(HashMap::new())));
    let reader = tokio::spawn({
      let waiting = waiting.clone();

      async move {
        while let Some(Ok(message)) = stream.next().await {
          let text = match message {
            Message::Text(text) => text,
            Message::Close(_) => break,
            _ => continue,
          };
          let Ok(reply) = serde_json::from_str::<Value>(&text) else {
            continue;
          };

          if let Some(id) = reply["id"].as_u64()
            && let Some(sender) = locked(&waiting).as_mut().and_then(|waiting| waiting.remove(&id))
          {
            let _ = sender.send(reply);
          }
        }

        // The connection is gone: every command still waiting is let go unanswered.
        locked(&waiting).take();
      }
    });
    let connection = Self {
      sink: tokio::sync::Mutex::new(sink),
      waiting,
      next: AtomicU64::new(1),
      reader,
      patience,
    };

    connection
      .call("session.new", json!({ "capabilities": {} }))
      .await
      .map_err(|why| format!("its endpoint opened no session: {why}"))?;
    Ok(connection)
  }

  /// One command and its result.
  pub async fn call(&self, method: &str, params: Value) -> Result<Value, Unanswered> {
    let id = self.next.fetch_add(1, Ordering::Relaxed);
    let (sender, receiver) = oneshot::channel();

    locked(&self.waiting).as_mut().ok_or(Unanswered::Gone)?.insert(id, sender);

    let sent = json!({ "id": id, "method": method, "params": params }).to_string();

    if self.sink.lock().await.send(Message::text(sent)).await.is_err() {
      self.forget(id);
      return Err(Unanswered::Gone);
    }

    let reply = tokio::time::timeout(self.patience, receiver).await;

    self.forget(id);

    match reply {
      Err(_) => Err(Unanswered::Silent(self.patience)),
      Ok(Err(_)) => Err(Unanswered::Gone),
      Ok(Ok(mut reply)) if reply["type"] == "success" => Ok(reply["result"].take()),
      Ok(Ok(reply)) => Err(Unanswered::Refused(reply["error"].as_str().unwrap_or("unnamed").to_owned())),
    }
  }

  fn forget(&self, id: u64) {
    if let Some(waiting) = locked(&self.waiting).as_mut() {
      waiting.remove(&id);
    }
  }
}

fn locked(waiting: &Waiting) -> MutexGuard<'_, Option<HashMap<u64, oneshot::Sender<Value>>>> {
  waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Drop for Connection {
  fn drop(&mut self) {
    self.reader.abort();
  }
}
