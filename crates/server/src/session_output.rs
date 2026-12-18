//! What a session's run has written of its answer so far (docs/api.md, 「Sessions」, the output read):
//! every text block the program's answers wrote in the run's record, in order, joined as the run's
//! words, kept from the run's start past its end until the session's next run begins or the session
//! ends, so a run stopped from outside still leaves what it wrote. An attempt that goes out again on
//! another login or a fresh session begins its words again. Each session keeps its current or last
//! run's words, and beside them what the run waits for while it waits (docs/api.md, 「sessions」, a
//! running run's wait).

use std::collections::HashMap;
use std::sync::Mutex;

use agent_session::{Output, SessionId, Waiting};

// One run: the run it goes out as, whether it still goes, the text blocks it wrote and what it waits for.
struct Written {
  run: String,
  running: bool,
  texts: Vec<String>,
  waiting: Option<Waiting>,
}

/// Where one run's written text goes while it runs, for a watch that reads the program's record.
#[derive(Clone, Copy)]
pub struct OutputWatch<'a> {
  pub outputs: &'a Outputs,
  pub session: &'a SessionId,
}

impl OutputWatch<'_> {
  /// The text blocks the program wrote since it was last read.
  pub fn wrote(&self, texts: &[String]) {
    self.outputs.wrote(self.session, texts);
  }

  /// What the run waits for now, or that it waits no longer.
  pub fn waiting(&self, waiting: Option<Waiting>) {
    self.outputs.waiting(self.session, waiting);
  }
}

/// What every session's current or last run has written.
#[derive(Default)]
pub struct Outputs {
  written: Mutex<HashMap<SessionId, Written>>,
}

impl Outputs {
  fn written(&self) -> std::sync::MutexGuard<'_, HashMap<SessionId, Written>> {
    self.written.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
  }

  /// A session's run begun under its run name, in place of the one it carried.
  pub fn begun(&self, session: &SessionId, run: &str) {
    self.written().insert(
      session.clone(),
      Written {
        run: run.to_owned(),
        running: true,
        texts: Vec::new(),
        waiting: None,
      },
    );
  }

  /// An attempt of the run going out, its words begun again.
  pub fn attempted(&self, session: &SessionId) {
    if let Some(written) = self.written().get_mut(session) {
      written.texts.clear();
    }
  }

  /// The text blocks the run's program wrote since it was last read.
  pub fn wrote(&self, session: &SessionId, texts: &[String]) {
    if let Some(written) = self.written().get_mut(session) {
      written.texts.extend_from_slice(texts);
    }
  }

  /// The whole of what a run has written so far, read afresh from its program's record, in place of what was
  /// shown before: a run picked up at the server's start, read off the record on every look.
  pub fn shown(&self, session: &SessionId, text: String) {
    if let Some(written) = self.written().get_mut(session)
      && !text.is_empty()
    {
      written.texts = vec![text];
    }
  }

  /// What the run waits for now, or that it waits no longer.
  pub fn waiting(&self, session: &SessionId, waiting: Option<Waiting>) {
    if let Some(written) = self.written().get_mut(session) {
      written.waiting = waiting;
    }
  }

  /// The run named ended, what it wrote kept; an ended run waits for nothing. A session that carries another
  /// run by now is left as it is.
  pub fn ended(&self, session: &SessionId, run: &str) {
    if let Some(written) = self.written().get_mut(session)
      && written.run == run
    {
      written.running = false;
      written.waiting = None;
    }
  }

  /// The session gone, and what its run wrote with it.
  pub fn forget(&self, session: &SessionId) {
    self.written().remove(session);
  }

  /// What the session's current or last run has written; none where the session carried no run.
  pub fn read(&self, session: &SessionId) -> Option<Output> {
    self.written().get(session).map(|written| Output {
      run: written.run.clone(),
      running: written.running,
      text: written.texts.join("\n\n"),
      waiting: written.waiting.clone(),
    })
  }
}
