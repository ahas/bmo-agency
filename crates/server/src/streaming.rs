//! The block a session's answer is writing right now, read from the model gateway that counts it as it passes
//! (docs/own-llm.md, 「The gateway」; docs/api.md, 「sessions」).

use harness_providers::Machine;
use harness_providers::registered::Registered;
use serde_json::Value;

/// The open block the gateway holds for a program session, by the session's own id; none where the gateway holds
/// none or does not answer.
pub async fn open_block(machine: &Machine, program_session: &str) -> Option<Value> {
  let url = harness_machine::gateway::url(machine.var("BMO_LLM_GATEWAY_URL"));
  let key = std::fs::read_to_string(Registered::key_file(machine)).ok()?;
  let answer = crate::transport_road::client(&url)
    .get(format!("{url}/gateway/streams/{program_session}"))
    .bearer_auth(key.trim())
    .send()
    .await
    .ok()?;

  if !answer.status().is_success() {
    return None;
  }

  answer.json::<Value>().await.ok()
}

/// What the gateway's line holds a program session's request on: the registration and since when, where one waits.
pub async fn waiting_seat(machine: &Machine, program_session: &str) -> Option<(String, i64)> {
  let url = harness_machine::gateway::url(machine.var("BMO_LLM_GATEWAY_URL"));
  let key = std::fs::read_to_string(Registered::key_file(machine)).ok()?;
  let answer = crate::transport_road::client(&url)
    .get(format!("{url}/gateway/waits/{program_session}"))
    .bearer_auth(key.trim())
    .send()
    .await
    .ok()?;

  if !answer.status().is_success() {
    return None;
  }

  let waiting = answer.json::<Value>().await.ok()?;

  Some((waiting.get("model")?.as_str()?.to_owned(), waiting.get("since")?.as_i64()?))
}

/// A send's wait for a seat on the model server, watched while the send goes: each look at the gateway that
/// finds its request held in its registration's line shows the send waiting for `server-concurrency` and
/// publishes it, and the look that finds it let in shows the send waiting no longer (docs/api.md, 「sessions」).
/// It never ends by itself; the send it watches drops it as it ends.
pub async fn concurrency_watch(
  ground: &crate::places::Ground,
  program_session: &str,
  run: &str,
  shown: Option<crate::session_output::OutputWatch<'_>>,
) {
  let Some(shown) = shown.filter(|_| !program_session.is_empty()) else {
    return std::future::pending().await;
  };
  let machine = ground.machine();
  let every = std::time::Duration::from_millis(policy::supervisor_runner::SUPERVISOR_RUNNER.engine_wait_ms);
  let mut showing = false;

  loop {
    tokio::time::sleep(every).await;

    let waiting =
      waiting_seat(&machine, program_session)
        .await
        .map(|(model, since)| agent_session::Waiting {
          kind: agent_session::WaitKind::ServerConcurrency,
          service: model.clone(),
          reason: format!(
            "{model} serves as many requests at once as it can; the send waits for one to end"
          ),
          since,
        });

    if waiting.is_none() && !showing {
      continue;
    }

    showing = waiting.is_some();
    shown.waiting(waiting.clone());
    ground.events.publish(crate::herdr_backend::SessionChanged {
      session: shown.session.0.clone(),
      run: run.to_owned(),
      at: crate::now_ms(),
      waiting,
      end: None,
    });
  }
}
