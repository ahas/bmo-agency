//! What a send that is over came to, read off its record and priced.

use super::*;

// The send's lines as they stand at its end and what they say.
struct ReadBack {
  records: Vec<Value>,
  read: SendRead,
}

// The registered logins and the one the send's program stood on.
struct Logins {
  accounts: Vec<claude_accounts::Account>,
  login: ProgramLogin,
}

impl<W: Watch> Working<'_, '_, W> {
  pub(super) async fn answer(&mut self) -> Result<Ending, String> {
    // The round is read to its end, so no word of it is still to arrive, and a mark left by a word whose
    // submit never came would take the next person's line for the bot's.
    self.door.hand(false);
    crate::run_waits::released(&self.send.name);

    if !self.rewrite_judged {
      tell_rewrite(self.door, self.opened_from).await;
    }

    // The send's lines as they stand at its end, read across the waits below: the reader holds them from the
    // send's beginning, so this is the one copy a send makes of them.
    let records = self.door.lines().to_vec();
    let answered = answered_since(&records, self.own_from);
    let read = read_send(&records, self.from);
    let failure = self.door.failure_since(self.failed_from).map(|failure| failure.failure());
    let back = ReadBack { records, read };

    if self.command {
      let ended = command_ended(self.door, self.pane, &back.records, self.from, &back.read, failure);

      return Ok(ended.await);
    }

    // The failure the program reported stands unless a send of the round wrote its end after an answer: the steps
    // the send took before its failed request reach the record, with the error, only after the hook reported it.
    if let Some((error, kind)) =
      send_error(&back.read, answer_written(&back.records, self.own_from), failure)
    {
      if answered {
        self.door.record_children().await;
      }

      crate::keepalive::logins::node_token_refused(self.door.ground, &self.send.env, &error).await;

      return Ok(Ending::Errored { error, kind });
    }

    if !answered {
      let shown = self.door.screen(self.pane).await;
      let screen = self.door.kept_screen(&DOOR_WORDS.screens.silent, shown).await;

      return Ok(Ending::Silent { screen });
    }

    self.door.record_children().await;

    // A stopped send's answer is handed over at once: the price a send's end is followed by is not waited on,
    // since a handoff is worth more than the line that prices the send (docs/sessions.md, 「The handoff a job's
    // session leaves」). The send's row still closes as the stop.
    if let Some(at) = self.stop_from {
      if self.door.standing.is_none() {
        let _ = self.door.herdr.call("pane.close", json!({ "pane_id": self.pane }), None).await;
      }

      return Ok(self.answered_at_stop(&back, at).await);
    }

    Ok(self.priced(&back).await)
  }

  async fn answered_at_stop(&mut self, back: &ReadBack, at: usize) -> Ending {
    answered_at_stop(self.door, self.pane, &back.records, &back.read, at, self.ending).await
  }

  // A send whose price was not read: a stop that cuts it hands back an answer it had finished, without its
  // price.
  async fn unpriced(&mut self, back: &ReadBack) -> Ending {
    if self.door.watch.cuts_on_stop()
      && answer_finished(&back.records, self.from, self.answer_from, self.behind, self.door.notices)
    {
      *self.ending = End::Cancelled;

      return self.answered_at_stop(back, self.own_from).await;
    }

    stopped_after_end(self.door, self.pane, self.ending).await
  }

  async fn priced(&mut self, back: &ReadBack) -> Ending {
    let accounts = claude_accounts::accounts(&self.door.ground.db).await.unwrap_or_default();
    let machine_config = ClaudeCode::machine_config_dir(&self.door.ground.machine());
    let logins = Logins {
      accounts,
      login: program_login(&machine_config, &self.send.env),
    };
    // A program of the send's own that is killed for the shells it keeps writes no account line, so its send is
    // priced while it stands, as a standing program's is.
    let keeping = self.door.standing.is_none() && self.door.leaves_shells();
    let priced_at = match &self.door.standing {
      Some((place, _)) => Some(place.path.clone()),
      None => self.door.hook_place().filter(|_| keeping).map(Path::to_path_buf),
    };

    match priced_at {
      Some(place) => self.priced_standing(back, &logins, &place, keeping).await,
      None => self.priced_at_exit(back, &logins).await,
    }
  }

  // What a program of the send's own cost it writes as it ends, so its pane is closed first and the
  // record watched for that line; a run whose account never comes keeps what its own lines say, with no
  // price.
  async fn priced_at_exit(&mut self, back: &ReadBack, logins: &Logins) -> Ending {
    self.door.keep_shells().await;

    let bound = self
      .door
      .ground
      .status_after()
      .min(Duration::from_millis(RESIDENT_RUN.apart_reading_ms));

    super::super::await_token_reading(self.door, self.prompted_at, self.from, bound).await;

    let _ = self.door.herdr.call("pane.close", json!({ "pane_id": self.pane }), None).await;

    let Some(spend) = self.door.account_line(self.pane, back.records.len()).await else {
      return self.unpriced(back).await;
    };

    self.door.close("exited").await;

    let mut reply = back.read.reply(&self.send.session, spend.unwrap_or_else(|| back.read.spend.clone()));

    reply.account = account_of_login(&logins.accounts, &logins.login, &self.door.ground.roots.data);

    Ending::Answered {
      reply: Box::new(reply),
      records: back.records.len(),
    }
  }

  // The program still stands, so what the send cost is its status line's running total after the send less
  // the total before it, with the account's windows beside it; a reading that does not come keeps what
  // the record says, with no price.
  async fn priced_standing(
    &mut self,
    back: &ReadBack,
    logins: &Logins,
    place: &Path,
    keeping: bool,
  ) -> Ending {
    // A stop that came while the reading was waited on ends the send as a stop, unless it cuts the send and the
    // answer was finished, which is handed back without its price.
    let Some(around) = self.status_around(&back.records, place, keeping).await else {
      return self.unpriced(back).await;
    };
    // The windows are the login's that made the reading, named by the reading itself; a reading that
    // names no registered login is written under nobody.
    let data = &self.door.ground.roots.data;
    let wrote = around.login.as_ref().and_then(|login| account_of_login(&logins.accounts, login, data));
    let figures = status_figures(around.before.as_ref(), around.after.as_ref());
    let spend = priced_spend(&back.read, figures.money, keeping);
    // The round is read whole from the send's beginning: where its answer went in beside a background notice the
    // program took up itself, the answer of that notice's send belongs to this send's answer too
    // (docs/agent-control.md, 「What a round owes, read off the record」).
    let round = read_round(back.records.get(self.own_from..).unwrap_or_default(), self.door.notices);
    let answered_by = wrote.clone().or_else(|| account_of_login(&logins.accounts, &logins.login, data));

    self.door.close("exited").await;

    let mut reply = back.read.reply(&self.send.session, spend);

    reply.text = if round.text.is_empty() {
      read_send(&back.records, self.own_from).text
    } else {
      round.text
    };
    reply.answers = round.answers;

    if wrote.is_some() {
      reply.session_usage = figures.session_usage.clone();
      reply.windows = figures.windows.iter().cloned().map(ReplyWindow::Status).collect();
    }

    reply.context_ratio = figures.context_ratio;
    reply.account = answered_by;
    reply.context_tokens = figures.context_tokens.or(back.read.context_tokens);

    Ending::Answered {
      reply: Box::new(reply),
      records: back.records.len(),
    }
  }

  // The status line's readings either side of the send, which ended where its Stop hook says.
  async fn status_around(&self, records: &[Value], place: &Path, keeping: bool) -> Option<StatusAround> {
    let hooked = read_hooks(place, self.prompted_at)
      .iter()
      .rev()
      .find(|hook| hook.ends_send())
      .map(|hook| hook.at);
    // An interrupt runs no Stop hook, so a send it cut ended with its record's last line.
    let ended = if keeping { hooked.max(last_activity(records, self.from).at) } else { hooked };
    let stopped_at = ended.unwrap_or_else(now_ms);
    let asked: &Door<'_, W> = self.door;
    let standing = asked.standing.as_ref().map(|(standing, _)| standing);
    let bound = self.door.ground.status_after();

    status_after_send(
      place,
      self.prompted_at,
      stopped_at,
      Some(&self.send.session),
      self.every,
      bound,
      || match standing {
        Some(standing) => standing.program_alive().is_some(),
        None => matches!(own_peer(asked.program.as_ref()), Peer::Alive(_)),
      },
      || asked.cancelled(),
    )
    .await
  }
}

// The send's spend with the status line's price laid on it; what the record says where no price came.
fn priced_spend(read: &SendRead, money: Option<f64>, keeping: bool) -> Vec<ModelSpend> {
  let mut spend = read.spend.clone();

  // A program killed after its send writes no split by model, so there the whole price is the answering
  // model's.
  if let Some(money) = money
    && (read.spend.len() == 1 || keeping)
  {
    let answering =
      spend.iter().position(|row| Some(&row.model) == read.model.as_ref()).unwrap_or_default();

    if let Some(row) = spend.get_mut(answering) {
      row.cost = money;
    }
  }

  spend
}
