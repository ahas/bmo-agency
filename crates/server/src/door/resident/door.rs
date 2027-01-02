//! The door a run speaks through while it works: its hooks, its questions and its answers.

use super::*;

// The answers one wait types to the questions the line answers itself: counted against their bound, and
// paced so a question still on screen a redraw after its answer is answered again.
pub(super) struct OwnAnswers {
  typed: u32,
  at: Option<tokio::time::Instant>,
  redraw: Duration,
}

impl OwnAnswers {
  pub(super) fn new(redraw: Duration) -> Self {
    Self {
      typed: 0,
      at: None,
      redraw,
    }
  }

  // Whether a question still standing is past the redraw its last answer was given.
  fn due(&self) -> bool {
    self.at.is_none_or(|at| at.elapsed() >= self.redraw)
  }

  pub(super) fn left(&self) -> bool {
    self.typed < RESIDENT_RUN.screen_answers
  }
}

// Whether the program's latest message only waits on tools it called, none of them saying a line: it writes
// nothing meanwhile.
fn waits_on_tool(records: &[Value]) -> bool {
  let message = |record: &Value| {
    (record.get("type").and_then(Value::as_str) == Some("assistant")
      && record.get("isSidechain").and_then(Value::as_bool) != Some(true))
    .then(|| record.pointer("/message/id").cloned())
  };
  let Some(latest) = records.iter().rev().find_map(message) else { return false };
  let first = records.iter().position(|record| message(record).as_ref() == Some(&latest)).unwrap_or(0);
  let open = tool_uses(records, first);

  !open.is_empty() && !open.iter().any(|call| talk_guard::speaks(&call.name, &call.input))
}

// One send's state as it is watched.
pub(super) struct Door<'a, W: Watch> {
  pub(super) ground: &'a Ground,
  pub(super) send: &'a ResidentRun,
  // The record of the session the send goes into.
  pub(super) record: PathBuf,
  pub(super) watch: &'a mut W,
  pub(super) herdr: &'a Herdr,
  // The standing program's place and home; none for a send in a pane of its own.
  pub(super) standing: Option<(Place, &'a Home)>,
  pub(super) tail: Tail,
  pub(super) row: Row,
  pub(super) children: Children,
  pub(super) reader: ChildReader,
  pub(super) observed: usize,
  // Where the record was last handed to the watch, once the prompt was seen taken.
  pub(super) fed: Option<usize>,
  pub(super) questions: Questions,
  pub(super) trust_config: PathBuf,
  // The send's row in the store's liveness table, and the program its words went into: for a standing
  // program the process its place records as they go in, for a pane of the send's own the process whose
  // command line carries the session, once found.
  pub(super) liveness: Liveness,
  pub(super) program: Option<Program>,
  pub(super) judge: Judge,
  // The bound a standing program on a node is held to until it takes the send; none here and once it has.
  pub(super) node_take: Option<NodeTake>,
  // The count of the node's link going unheard before the send's words are in; none here and once they are.
  pub(super) node_gap: Option<Unheard>,
  // The bound a program on this machine is held to until it takes the send; none on a node and once it has.
  pub(super) local_take: Option<LocalTake>,
  // How the send's rounds read the sends its program opens on its own, as its line declares.
  pub(super) notices: Notices,
  // When the run's window opens, clock ticks since boot: once its program stands, after any person's send
  // in it was waited out.
  pub(super) began: u64,
  // Where the send's own lines begin in the record, once its prompt goes in.
  pub(super) sent_from: Option<usize>,
  // The words put in to be read at once that the record does not show taken yet.
  pub(super) timed: Vec<WordTiming>,
  // A live talk's times; none for any other send.
  pub(super) talk: Option<TalkTimes>,
}

// What the wait for a program to be told something came to: ready, as a look read it with the screen it kept, or
// its program on a node past its bound, and why the send ends.
pub(super) enum Rest {
  Ready(Look, String),
  Overdue(String),
}

// What the wait for a program ended for a reset came to.
pub(super) enum Restood {
  Stood,
  // Nothing was stood and no bound was met: the send was cancelled, or has no standing program.
  Left,
  // The program's bound passed before it stood again, and why the send ends.
  Overdue(String),
  // The pane it was to stand in is gone.
  Gone,
}

impl<W: Watch> Door<'_, W> {
  // The standing program's place whose run ends what it started: a place here, of a send whose caller
  // says so. A place on a node runs its processes there, out of this machine's reach.
  pub(super) fn ends_here(&self) -> Option<&Place> {
    self
      .standing
      .as_ref()
      .map(|(place, _)| place)
      .filter(|place| self.send.ends_what_it_starts && place.node().is_none())
  }

  // Whether the send is a job's whose round left a shell running, so that keeping it ends the program.
  pub(super) fn leaves_shells(&mut self) -> bool {
    let Some(from) = self.sent_from else { return false };

    self.watch.job().is_some() && !shells_left(self.tail.look().get(from..).unwrap_or_default()).is_empty()
  }

  // A job's send ending with shells of its round still running keeps them, before anything ends its program
  // (docs/run-groups.md, 「A job's background work kept past its end」). A place on a node runs them out of
  // reach.
  pub(super) async fn keep_shells(&mut self) {
    let (Some(job), Some(from)) = (self.watch.job(), self.sent_from) else { return };

    if self.standing.as_ref().is_some_and(|(place, _)| place.node().is_some()) {
      return;
    }

    // A pane of the send's own finds its program here where no look found it yet.
    let _ = self.peer();
    let Some(program) = self.program.clone() else { return };
    let execution = self.row.id().to_owned();
    let leaving = background_keep::Leaving {
      job,
      run: &self.send.name,
      execution: &execution,
      cwd: &self.send.cwd,
    };
    let round = self.tail.look().get(from..).unwrap_or_default();

    background_keep::keep_shells(&self.ground.roots.data, leaving, &program, round).await;
  }

  // The run put into the standing program recorded as its words go in, so the sweep takes it down where
  // this door never sees its end (docs/run-groups.md, 「A run in a standing program」).
  pub(super) fn keep_standing_run(&self, began_at: i64) {
    let Some(place) = self.ends_here() else { return };
    let Some(program) = place.running().and_then(|running| match running.birth {
      Some(birth) => Some(agent_host::identity::ProcessIdentity {
        pid: running.pid,
        birth,
      }),
      None => agent_host::identity::ProcessIdentity::of(running.pid),
    }) else {
      return;
    };
    let kept = crate::run_groups::keep_standing_run(
      &self.ground.roots.data,
      self.row.id(),
      &self.send.name,
      &self.send.cwd,
      program,
      crate::run_groups::StandingRun::new(&place.path, self.began, began_at),
    );

    if let Err(why) = kept {
      eprintln!("{}: the run's record: {why}", self.send.name);
    }
  }

  // What can be said of the send's program now: a pane of the send's own looks for its process until it
  // finds it.
  pub(super) fn peer(&mut self) -> Peer {
    if let Some((place, _)) = &self.standing {
      return standing_peer(place, self.program.as_ref());
    }

    if self.program.is_none() {
      self.program = program_of_session(&self.send.session);
      self.liveness.program(self.program.as_ref());
    }

    own_peer(self.program.as_ref())
  }

  // The place whose status-line and hook records the door reads beside the session's: the standing
  // program's place, or the place a pane of the send's own was stood with its hooks on, where its line
  // holds the send's end.
  pub(super) fn hook_place(&self) -> Option<&Path> {
    match (&self.standing, &self.send.seat) {
      (Some((place, _)), _) => Some(place.path.as_path()),
      (None, Seat::Own(_, place)) => {
        place.as_ref().filter(|place| place.hooks).map(|place| place.path.as_path())
      }
      (None, Seat::Standing(_)) => None,
    }
  }

  // The place whose status-line records carry the send's account windows: a hooks place, or one of the send's
  // own that has a status line alone.
  pub(super) fn reading_place(&self) -> Option<&Path> {
    match (&self.standing, &self.send.seat) {
      (None, Seat::Own(_, place)) => place.as_ref().map(|place| place.path.as_path()),
      _ => self.hook_place(),
    }
  }

  // The program's own signals now: its record's length, and its place's status-line calls and hook events.
  pub(super) fn signals(&mut self) -> Signals {
    let signals = signals_of(self.tail.path(), self.hook_place());

    self.liveness.signals(&signals);
    signals
  }

  // A look's reading of herdr kept on the send's row, written where something in it changed.
  pub(super) async fn looked(&mut self, look: &Look) {
    self.liveness.herdr(look);
    self.liveness.write(&self.ground.db).await;
  }

  // The program standing in the place named as the one the send's words go into.
  pub(super) fn name_standing(&mut self) {
    if let Some((place, _)) = &self.standing {
      self.program = place.program_alive().map(|running| Program {
        pid: running.pid,
        birth: running.birth,
      });
      self.liveness.program(self.program.as_ref());
    }
  }

  // The send ended on what a look observed and the record does not say, its screen kept as evidence.
  pub(super) async fn lost(&mut self, pane: &str, lost: Lost, herdr: &str) -> Ending {
    let why = match (lost, &self.program) {
      (Lost::Program, Some(program)) => {
        let instead = self
          .standing
          .as_ref()
          .and_then(|(place, _)| place.running())
          .filter(|running| running.pid != program.pid && running.pid > 0)
          .map(|running| format!(", and its place stands program {} in its stead", running.pid))
          .unwrap_or_default();

        format!(
          "{}: the program {} the send was put into is gone{instead}, and its record never closed the send",
          lost.word(),
          program.pid
        )
      }
      (Lost::Program, None) => format!("{}: the send's program is gone", lost.word()),
      (Lost::SilentPeer, _) => format!(
        "{}: no program can be named for the send, herdr reads its pane {herdr}, and nothing its program writes moved between two looks",
        lost.word()
      ),
    };
    let shown = self.screen(pane).await;
    let screen = self.kept_screen(&why, shown).await;

    match lost {
      Lost::Program => Ending::ProgramLost { screen, why },
      Lost::SilentPeer => Ending::SilentPeer { screen, why },
    }
  }

  pub(super) fn lines(&mut self) -> &[Value] {
    self.tail.look()
  }

  // The bound a program is held to before it takes the send, looked at once. On a node: the send's waiting told, its
  // log and agency's written, as the notice passes, and why the send ends once the bound has. Here: why the send
  // ends once the record has gained no line for the bound. None within the bound and once the words are taken.
  pub(super) async fn take_overdue(&mut self) -> Option<String> {
    if let Some(take) = self.local_take.as_mut() {
      let lines = self.tail.count();
      let why = take.look(lines, tokio::time::Instant::now())?;

      eprintln!("{}: {why}", self.send.name);
      self.watch.note(&why).await;

      return Some(why);
    }

    let take = self.node_take.as_mut()?;
    let node = take.node().to_owned();
    let heard = crate::watches::links::link_heard(&self.ground.roots.data, &node);

    if let Some(why) = self.node_gap.as_mut().and_then(|gap| gap.look(heard, tokio::time::Instant::now())) {
      eprintln!("{}: {why}", self.send.name);
      self.watch.note(&why).await;

      return Some(why);
    }

    let refused = crate::watches::links::link_refused(&self.ground.roots.data, &node);
    let refused = refused.first().map(|(port, why)| (*port, why.as_str()));

    match take.look(heard, refused, tokio::time::Instant::now()) {
      Take::Within => None,
      Take::Cleared => {
        self.watch.waiting(None).await;

        None
      }
      Take::Notice { reason, stood } => {
        eprintln!("{}: {reason}", self.send.name);
        self.watch.note(&reason).await;
        self
          .watch
          .waiting(Some(agent_session::Waiting {
            kind: agent_session::WaitKind::NodeProgram,
            service: node,
            reason,
            since: now_ms() - stood.as_millis() as i64,
          }))
          .await;

        None
      }
      Take::Unlistened(why) => {
        eprintln!("{}: {why}", self.send.name);
        self.watch.note(&why).await;

        Some(why)
      }
      Take::Overdue(why) => {
        eprintln!("{}: {why}", self.send.name);
        self.watch.note(&why).await;

        Some(why)
      }
    }
  }

  // The send's words taken, or the send ended: no bound reads the program any more, and a waiting told is cleared.
  pub(super) async fn take_settled(&mut self) {
    self.local_take = None;
    self.node_gap = None;

    if self.node_take.take().is_some_and(|take| take.noticed()) {
      self.watch.waiting(None).await;
    }
  }

  // The send ended on its program's bound: the program ended, so the next send stands a new one, and the words that
  // never became a send said so.
  pub(super) async fn take_cut(&mut self, pane: &str, why: String) -> Ending {
    // What the program stood at, read before it is ended: a login is marked waiting for its person only where the
    // screen asks for one.
    if self.node_take.is_some() {
      let stood_at = self.screen(pane).await;

      if crate::keepalive::logins::asks_for_login(&stood_at) {
        crate::keepalive::logins::node_program_stood(self.ground, &self.send.env).await;
      }
    }

    self.interrupt(pane, &Interrupt::EndProgram).await;
    self.take_settled().await;

    let shown = self.screen(pane).await;
    let screen = self.kept_screen(&why, shown).await;

    Ending::Unsubmitted { screen, why }
  }

  pub(super) async fn cancelled(&self) -> bool {
    let names = [self.send.name.as_str(), self.row.id(), self.row.root()];

    cancelled(&self.ground.db, &names).await.unwrap_or(false)
  }

  // Whether an interrupt asked the send cut in a stop's place, taken back as it is read (docs/agent-control.md,
  // 「An interrupt ends no job's session」).
  pub(super) async fn cut_asked(&self) -> bool {
    let names = [self.send.name.as_str(), self.row.id(), self.row.root()];

    crate::queue::stops::take_run_cut(&self.ground.db, &names).await
  }

  // What a launch asks first, each time: not cancelled, and the guard's word.
  pub(super) async fn check_launch(&self) -> Result<(), String> {
    if self.cancelled().await {
      return Err("execution cancelled".to_owned());
    }

    match send_refusal(&self.ground.db, &self.ground.machine(), "pane", &self.send.env).await {
      Some(why) => Err(why),
      None => Ok(()),
    }
  }

  pub(super) async fn save(&self) {
    if let Err(why) = self.row.save(&self.ground.db).await {
      eprintln!(
        "{}: the execution row ({}): {why}",
        self.send.name,
        self.row.text("state").unwrap_or("")
      );
    }
  }

  // The row closed with how the send ended: the envelope first, so a collector killed before the
  // archive's write still leaves the cause behind.
  pub(super) async fn close(&mut self, state: &str) {
    publish_envelope(&self.ground.roots.data, self.row.id(), Some(state));
    self.row.set("state", json!(state));
    self.row.set("endedAt", json!(now_ms()));
    self.save().await;
  }

  // What the record's account line written after `from` says the run spent, written as the program of a
  // pane closed ends: waited for until it comes, herdr says the pane is gone or the resident send's bound on
  // the reading after a send has passed, and read once more then, empty where it never came; none at all
  // where a stop stood over the run meanwhile.
  pub(super) async fn account_line(&mut self, pane: &str, from: usize) -> Option<Option<Vec<ModelSpend>>> {
    let written = |records: &[Value]| {
      records
        .iter()
        .skip(from)
        .any(|record| record.get("type").and_then(Value::as_str) == Some(COST_STATE))
    };
    let by = tokio::time::Instant::now() + self.ground.status_after();

    loop {
      let records = self.lines();

      if written(records) {
        return Some(spend_since(records, from));
      }

      if self.cancelled().await {
        return None;
      }

      // herdr saying the pane is gone, or the program's own process gone, is the program done writing.
      if pane_listed(self.herdr, pane).await == Some(false)
        || matches!(own_peer(self.program.as_ref()), Peer::Gone(_))
        || tokio::time::Instant::now() >= by
      {
        let records = self.lines();

        return Some(written(records).then(|| spend_since(records, from)).flatten());
      }

      tokio::time::sleep(Duration::from_millis(100)).await;
    }
  }

  pub(super) async fn finish_children(&mut self) {
    let row = self.row.clone();

    if let Err(why) = self.children.finish(&self.ground.db, &row).await {
      eprintln!("{}: the child runs' rows: {why}", self.send.name);
    }
  }

  // The row of a send whose own pane its collector has closed: one whose prompt never went in did not
  // launch; one whose pane herdr says is gone ended the way the send read it; one herdr still holds, or
  // does not answer about, may still be working, so it stays open and unknown.
  pub(super) async fn settle_own(&mut self, pane: &str, attempted: bool, ending: End) {
    if !attempted {
      self.close("launch-error").await;
      return;
    }

    if pane_listed(self.herdr, pane).await == Some(false) {
      self.close(ending.word()).await;
    } else {
      self.row.set("state", json!("unknown"));
      self.save().await;
    }
  }

  pub(super) async fn kept_screen(&mut self, why: &str, screen: String) -> String {
    let text = if screen.is_empty() { why.to_owned() } else { format!("{why}\n\n{screen}") };

    self.watch.note(&text).await;
    screen
  }

  pub(super) async fn screen(&self, pane: &str) -> String {
    screen_of(self.herdr, pane).await
  }

  pub(super) async fn record_children(&mut self) {
    let records = self.tail.look();

    for record in records.iter().skip(self.observed) {
      let said = {
        let children = &self.children;

        self.reader.read(record, |id| children.known(id))
      };

      for evidence in said {
        if let Err(why) = self.children.update(&self.ground.db, &self.row, &evidence).await {
          eprintln!("{}: a child run's row: {why}", self.send.name);
        }
      }
    }

    self.observed = records.len();
    self.feed().await;
  }

  // A live talk's words the record now shows taken, each told to the watch with where its time went.
  async fn time_words(&mut self) {
    let (Some(talk), Some((place, _))) = (&mut self.talk, &self.standing) else { return };

    for line in talk.lines(&place.path, self.tail.look(), self.sent_from) {
      self.watch.timed(&line).await;
    }
  }

  // What the record gained handed to the watch, once the send is under way.
  pub(super) async fn feed(&mut self) {
    let Some(at) = self.fed else {
      return;
    };
    self.tail.look();

    let lines = self.tail.raw();

    if lines.len() > at {
      self.watch.record(&lines[at..]).await;
    }

    let fed = lines.len().max(at);

    self.fed = Some(fed);
    self.tail.forget_raw_before(fed);
    self.time_words().await;
  }

  // Every program's login has its first-run screens marked as passed before it comes up, since they swallow
  // the words sent to it. A run that trusts its folder has the folder written as trusted, in the file its own login reads,
  // before any program comes up in it, so the question never stands; a run handed an API key has the key
  // written there as one to use, so the question whether to use it never stands either.
  pub(super) async fn trust_here(&mut self) {
    // A standing program whose login is handed to the agent host that starts it is readied there, as the user it
    // runs as: on an account's isolation node, another user whose home the server cannot write in.
    if matches!(self.send.seat, Seat::Standing(_))
      && crate::lines::place::login_file_of(&self.send.env).is_some()
    {
      return;
    }

    self.approve_key_here().await;

    let file = self.trust_config.clone();

    // A mark that cannot be written leaves the program on its first-run screen, which the send's own read shows.
    let _ = tokio::task::spawn_blocking(move || mark_onboarded(&file)).await;

    if !self.send.trusts_folder {
      return;
    }

    let config = self.trust_config.display().to_string();
    let cwd = self.send.cwd.clone();
    // The write may wait on the CLI's lock, so it runs apart from the threads that carry the server's calls
    // (docs/agent-control.md, 「A first interactive run stops at the trust-this-folder check」).
    let trust = if Path::new(&cwd).is_absolute() {
      let (file, folder) = (self.trust_config.clone(), cwd.clone());

      tokio::task::spawn_blocking(move || trust_folder(&file, &folder))
        .await
        .unwrap_or(Trust::Unreadable)
    } else {
      Trust::Unreadable
    };

    match trust {
      Trust::Trusted => {}
      Trust::Written => {
        self
          .watch
          .note(&fill_marks(
            &DOOR_WORDS.notes.trust_written,
            &[("config", &config.to_string()), ("cwd", &cwd.to_string())],
          ))
          .await;
      }
      Trust::NoConfigDir | Trust::Unreadable => {
        let word = match trust {
          Trust::NoConfigDir => "no-config-dir".to_owned(),
          _ if Path::new(&cwd).is_absolute() => "unreadable".to_owned(),
          _ => format!("Error: folder trust is kept by absolute path, not {cwd}"),
        };

        self
          .watch
          .note(&fill_marks(
            &DOOR_WORDS.notes.trust_unwritten,
            &[("config", &config.to_string()), ("cwd", &cwd.to_string()), ("why", &word.to_string())],
          ))
          .await;
      }
    }
  }

  // The API key the run is handed written as one to use in the file its own login reads, where it is handed
  // one (docs/agent-control.md, 「A run on an api-key account stops at the custom API key question」).
  async fn approve_key_here(&mut self) {
    let Some(key) = handed_key(&self.send.env).map(str::to_owned) else { return };
    let file = self.trust_config.clone();
    let config = file.display().to_string();
    // The write may wait on the CLI's lock, so it runs apart from the threads that carry the server's calls.
    let approved = tokio::task::spawn_blocking(move || approve_key(&file, &key))
      .await
      .unwrap_or(Trust::Unreadable);
    let note = match approved {
      Trust::Trusted => return,
      Trust::Written => fill_marks(&DOOR_WORDS.notes.key_written, &[("config", &config)]),
      Trust::NoConfigDir | Trust::Unreadable => {
        fill_marks(&DOOR_WORDS.notes.key_unwritten, &[("config", &config), ("why", approved.word())])
      }
    };

    self.watch.note(&note).await;
  }

  // The standing program's working send cut short, or the program ended; a pane of the send's own is closed
  // with the send instead, so nothing is done to it here.
  pub(super) async fn interrupt(&self, pane: &str, interrupt: &Interrupt) {
    if let Some((place, home)) = &self.standing {
      interrupt_program(place, home, pane, interrupt).await;
    }
  }

  // A working send cut on an interrupt, its session kept: in a pane of the send's own too, where its surface's keys
  // are typed into that pane, since there the cut must leave the program standing rather than close the pane. A
  // surface with no measured keys cuts nothing in a pane of its own.
  pub(super) async fn cut(&self, pane: &str, interrupt: &Interrupt) {
    match (&self.standing, interrupt) {
      (Some(_), _) => self.interrupt(pane, interrupt).await,
      (None, Interrupt::Keys(keys)) => {
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let _ = send_keys(self.herdr, pane, &keys).await;
      }
      (None, Interrupt::EndProgram) => {}
    }
  }

  // A command cut short stands back in the program's input box, where the next send's words would become its
  // arguments: the program is ended, and its loop starts it on the same session with the box empty.
  pub(super) async fn clear_command(&self, pane: &str) {
    self.interrupt(pane, &Interrupt::EndProgram).await;
  }

  // Whether the place's run is marked as handed words the bot put in; a pane of the send's own has no
  // place.
  pub(super) fn hand(&self, handed: bool) {
    if let Some((place, _)) = &self.standing {
      hand_run(&place.path, handed);
    }
  }

  // Whether the place's run is marked as pushing a word its record does not hold yet.
  pub(super) fn pushing(&self, pushing: bool) {
    if let Some((place, _)) = &self.standing {
      push_run(&place.path, pushing);
    }
  }

  // The failure a failed request ended the program's latest send with since a moment, where it ended so:
  // read from the standing program's place, or from the place a pane of the send's own was stood with its
  // hooks on, whose StopFailure the door otherwise never sees.
  pub(super) fn failure_since(&self, since: i64) -> Option<HookRecord> {
    self.hook_place().and_then(|place| latest_failure(place, since))
  }

  // Bringing a wedged program back to rest: it is ended, its loop starts it again on the same session
  // with an empty input box, and the place is watched until the program standing is a different one,
  // because until its record says so a prompt put in would go into the program just ended. The record is
  // what says so, since a pane whose program is gone can still read as it did a moment before. The wait
  // ends on the program's take bound and on a pane herdr no longer lists. A pane of the send's own has
  // nothing standing to reset.
  pub(super) async fn stand_again(&mut self, pane: &str, why: &str) -> Restood {
    let Some((place, home)) = &self.standing else { return Restood::Left };

    if self.cancelled().await {
      return Restood::Left;
    }

    let was = place.running();

    self.watch.note(&fill_marks(&DOOR_WORDS.notes.stand_again, &[("why", why)])).await;
    interrupt_program(place, home, pane, &Interrupt::EndProgram).await;

    loop {
      if let Some(now) = self.standing.as_ref().and_then(|(place, _)| place.running())
        && was.as_ref().is_none_or(|was| now.pid != was.pid || now.started_at != was.started_at)
      {
        return Restood::Stood;
      }

      if self.cancelled().await {
        return Restood::Left;
      }

      if let Some(why) = self.take_overdue().await {
        return Restood::Overdue(why);
      }

      if pane_listed(self.herdr, pane).await == Some(false) {
        return Restood::Gone;
      }

      tokio::time::sleep(self.send.timings.poll).await;
    }
  }

  // The keys answering a question on screen the line answers itself, and the note saying so: the
  // folder-trust question in a run that trusts its folder, the question whether to use the API key in a run
  // handed one, and the plugin offer in every run.
  fn own_answer(&self, screen: &str) -> Option<(Vec<&'static str>, &'static str)> {
    if self.send.trusts_folder
      && let Some(keys) = folder_trust_keys(screen)
    {
      return Some((keys, DOOR_WORDS.notes.trusted_folder.as_str()));
    }

    if handed_key(&self.send.env).is_some()
      && let Some(keys) = api_key_keys(screen)
    {
      return Some((keys, DOOR_WORDS.notes.approved_key.as_str()));
    }

    if let Some(keys) = resume_keys(screen) {
      return Some((keys, DOOR_WORDS.notes.resumed_whole.as_str()));
    }

    plugin_offer_keys(screen).map(|keys| (keys, DOOR_WORDS.notes.declined_offer.as_str()))
  }

  // A question on screen the line answers itself answered, where one stands, answers are left and one is
  // due: whether its keys went in.
  pub(super) async fn answer_own(&mut self, pane: &str, screen: &str, answers: &mut OwnAnswers) -> bool {
    if !answers.left() || !answers.due() {
      return false;
    }

    let Some((keys, note)) = self.own_answer(screen) else { return false };

    if send_keys(self.herdr, pane, &keys).await.is_err() {
      return false;
    }

    self.watch.note(note).await;
    answers.typed += 1;
    answers.at = Some(tokio::time::Instant::now());

    true
  }

  // A look at the pane as the send reads it. On a line that carries its program's background apart, a
  // working reading while the program's foreground has rested since `since` is its background work's, and
  // is read as at rest (docs/agent-control.md, 「Background work on a line that carries it apart」).
  pub(super) async fn look(&mut self, pane: &str, confirm: GoneConfirm, since: i64) -> Look {
    let now = status_of(self.herdr, pane, confirm).await;
    let now = self.read_unknown(pane, now).await;
    let Some(place) = self.standing.as_ref().map(|(place, _)| place.path.clone()) else {
      return now;
    };

    if self.notices == Notices::Apart && now.is("working") && foreground_rests(&place, self.lines(), since)
    {
      return Look::Status("idle".to_owned());
    }

    now
  }

  // herdr reads a program just started as `unknown` for seconds after its input box shows, so a live talk's
  // program is read off itself meanwhile: before the prompt goes in, at rest where its input box stands empty;
  // after, working where its record holds the words and the round goes on.
  async fn read_unknown(&mut self, pane: &str, now: Look) -> Look {
    if self.talk.is_none()
      || !now.is("unknown")
      || !self.standing.as_ref().is_some_and(|(place, _)| program_drawn(place))
    {
      return now;
    }

    let Some(from) = self.sent_from else {
      return match input_box(&self.screen(pane).await) {
        Some(InputBox::Empty) => Look::Status("idle".to_owned()),
        _ => now,
      };
    };

    if word_written_down(self.lines(), from) && self.round_state(from) == RoundState::Working {
      Look::Status("working".to_owned())
    } else {
      now
    }
  }

  // Why nothing may be typed or pressed at a live talk's program herdr reads `unknown`: its screen shows no
  // input box, so the keys could answer whatever stands there.
  pub(super) async fn unread_refusal(&self, pane: &str) -> Option<Fault> {
    if self.talk.is_none()
      || !status_of(self.herdr, pane, GoneConfirm::default()).await.is("unknown")
      || input_box(&self.screen(pane).await).is_some()
    {
      return None;
    }

    Some(Fault {
      code: AGENT_BLOCKED.to_owned(),
      message: "the program shows no input box".to_owned(),
    })
  }

  // Before anything is typed into a program that carries its background apart, its input taken back to the
  // main conversation where its screen addresses one of its background agents: the list opened, its cursor
  // moved up to the main row and that row taken, the screen read after each key. Answers whether the input
  // addresses the main conversation now.
  pub(super) async fn input_on_main(&mut self, pane: &str) -> bool {
    let words = &DOOR_WORDS.agent_view;

    if self.notices != Notices::Apart || self.standing.is_none() {
      return true;
    }

    let mut moved = false;

    for _ in 0..words.steps {
      let screen = self.screen(pane).await;

      if !screen.contains(&words.addressed) {
        if moved {
          self.watch.note(&words.returned).await;
        }

        return true;
      }

      let on_main = screen.lines().any(|line| {
        line.trim_start().strip_prefix(words.cursor.as_str()).is_some_and(|row| {
          row.trim_start_matches(|one: char| one.is_whitespace() || "◯●".contains(one)).trim()
            == words.main_row
        })
      });
      let key = if on_main {
        &words.take
      } else if screen.contains(&words.list_focused) {
        &words.up
      } else {
        &words.open_list
      };

      moved = true;
      let _ = send_keys(self.herdr, pane, &[key.as_str()]).await;
      tokio::time::sleep(self.send.timings.poll).await;
    }

    let screen = self.screen(pane).await;

    if screen.contains(&words.addressed) {
      return false;
    }

    self.watch.note(&words.returned).await;
    true
  }

  // On a stop of a send on a line that carries its background apart, the background work the place's last stop
  // named running ended as one stop of background work ends it (`background_end`): where a subagent is among it,
  // the program itself, which takes its subagents and shells with it, and otherwise the shells' own processes.
  // The note names what was ended and what could not be. A place on a node is reached through the program's end
  // alone.
  pub(super) async fn end_background(&mut self) {
    let Some((place, _)) = self.standing.as_ref() else { return };
    let tasks = last_stop_tasks(&place.path);

    if tasks.is_empty() {
      return;
    }

    let ids: Vec<String> = tasks.iter().map(|task| task.id.clone()).collect();
    let named = tasks
      .iter()
      .map(|task| format!("{} ({} {})", task.id, task.kind, task.description))
      .collect::<Vec<_>>()
      .join("; ");
    let subagent = tasks.iter().any(|task| task.kind != "shell");
    let ended = crate::door::background_end::end_tasks(place, &ids, subagent).await;
    let words = &DOOR_WORDS.background_stop;
    let said = if subagent {
      fill_marks(&words.ended_program, &[("tasks", &named)])
    } else {
      fill_marks(&words.ended_shells, &[("tasks", &named)])
    };

    println!("{}: {said}", self.send.name);
    self.watch.note(&said).await;

    if !ended.left.is_empty() {
      let pids = ended.left.iter().map(i32::to_string).collect::<Vec<_>>().join(", ");
      let said = fill_marks(&words.left, &[("pids", &pids)]);

      println!("{}: {said}", self.send.name);
      self.watch.note(&said).await;
    }
  }

  // Waiting for the program to be ready to be told something, keeping what its screen said meanwhile —
  // the most worth reading is said by a program about to be gone. A standing program at work that takes words
  // mid-send is ready at once; any other wait lasts until the program is at rest, stands at a question, or its
  // pane is gone, and a herdr that does not answer is waited out. A question the line answers itself is
  // answered here, a counted number of times, and the wait goes on.
  pub(super) async fn settled(&mut self, pane: &str) -> Result<Rest, String> {
    let timings = self.send.timings.clone();
    let mut screen = String::new();
    let mut answers = OwnAnswers::new(timings.redraw);
    let mut silent = false;

    loop {
      self.check_launch().await?;

      if let Some(why) = self.take_overdue().await {
        return Ok(Rest::Overdue(why));
      }

      let now = self.look(pane, timings.gone, i64::MIN).await;

      if now == Look::Gone {
        return Ok(Rest::Ready(now, screen));
      }

      if let Look::Silent(cause) = &now {
        if !silent {
          silent = true;
          self
            .watch
            .note(&fill_marks(&DOOR_WORDS.notes.herdr_silent, &[("cause", cause.as_str())]))
            .await;
        }

        tokio::time::sleep(timings.poll).await;
        continue;
      }

      silent = false;

      let seen = self.screen(pane).await;

      if !seen.trim().is_empty() {
        screen.clone_from(&seen);
      }

      // A question the line answers itself is answered from the screen whatever herdr reads the pane as: a program
      // on a node can stand at the folder trust check while its status reads at rest or unknown, and words typed
      // into that check are lost (docs/agent-control.md, 「A first interactive run stops at the trust-this-folder
      // check」).
      if !now.is("blocked") && self.own_answer(&seen).is_some() {
        self.answer_own(pane, &seen, &mut answers).await;
        tokio::time::sleep(timings.poll).await;
        continue;
      }

      // A command of the program's own runs at rest alone; any other words go into the work under way.
      if now.is("working")
        && !self.send.prompt.starts_with('/')
        && takes_words_mid_send(&self.send.provider)
        && self.standing.as_ref().is_some_and(|(place, _)| program_drawn(place))
      {
        return Ok(Rest::Ready(now, screen));
      }

      // A program started again for this send reads at rest from the one before it until it is up, and
      // words put in meanwhile are lost whole. A pane of the send's own has only its own program.
      if now.at_rest() && self.standing.as_ref().is_none_or(|(place, _)| program_drawn(place)) {
        return Ok(Rest::Ready(now, screen));
      }

      let due = answers.due();

      if now.is("blocked") && !self.answer_own(pane, &seen, &mut answers).await && due {
        // A question the line does not answer itself, or one its answers did not clear: the send's to
        // handle.
        return Ok(Rest::Ready(now, screen));
      }

      tokio::time::sleep(timings.poll).await;
    }
  }

  // Whether a prompt put in was submitted: the record gained a person's prompt after the send began, or
  // the pane went to work, within the submit pace; `Unsent` once the pace has passed with neither, for
  // `enter` to be pressed again. A pane gone, or stopped on a question, counts as taken, so the send's own
  // watching reads what it is doing. Words put in behind work under way are submitted once the record holds
  // them, queued or taken: the pane working says nothing of them.
  pub(super) async fn taken(&mut self, pane: &str, from: usize, behind: bool) -> Submit {
    let by = tokio::time::Instant::now() + self.send.timings.submit;

    loop {
      let records = self.lines();
      let written = if behind { word_written_down(records, from) } else { prompted_since(records, from) };

      if written {
        return Submit::Seen;
      }

      let now = self.look(pane, GoneConfirm::default(), i64::MIN).await;

      if now.is("working") && !behind {
        return Submit::Working;
      }

      if now == Look::Gone || now.is("blocked") {
        return Submit::Seen;
      }

      if tokio::time::Instant::now() >= by {
        return Submit::Unsent;
      }

      tokio::time::sleep(self.send.timings.poll).await;
    }
  }

  // A word pushed into the working send, typed as it is handed: the door's own words are worded for the send's line
  // by their callers (`ResidentRun::spoken`, `ResidentRun::wrapped`), and a room's words are lines of the room's own already.
  // herdr's working can trail the send's real end by a look, and
  // making the push takes seconds more, so whether the send still works is read again just before the
  // keys go: off the place, whose stop hook closes the run at the end, and off the record. The run is
  // marked as handed the word first, so an end landing between that reading and the keys still finds
  // the word the bot's, and as pushing it, so that end closes no run; a push that does not go in takes
  // both marks back. One that does is waited on until the record holds it, whatever the record says of
  // the round meanwhile: the program can write its end line before the word it queued.
  // A word asked to be read at once, `received` when it was offered, is pressed on into the working program
  // once the record holds it queued.
  pub(super) async fn push_word(
    &mut self,
    pane: &str,
    from: usize,
    put: Put,
    text: &str,
    received: Option<tokio::time::Instant>,
    timed: Option<(Vec<i64>, tokio::time::Instant)>,
  ) -> Result<Value, Fault> {
    self.hand(true);
    self.pushing(true);

    let run = self.standing.as_ref().and_then(|(place, _)| read_run(&place.path));
    let notices = self.notices;
    let records = self.lines();
    let over = run.is_some_and(|run| run.person || run.ended_at.is_some())
      || read_round(records.get(from..).unwrap_or_default(), notices).state != RoundState::Working;
    let at = records.len();
    let said = if over {
      Err(Fault {
        code: "send_ended".to_owned(),
        message: "the send ended before the words could go in".to_owned(),
      })
    } else if !self.input_on_main(pane).await {
      Err(Fault {
        code: "agent_view".to_owned(),
        message: DOOR_WORDS.agent_view.stuck.clone(),
      })
    } else {
      let send = self.send;
      let typed = tokio::time::Instant::now();
      let pace = match received {
        Some(_) => send.timings.poll.min(Duration::from_millis(RESIDENT_RUN.word_look_ms)),
        None => send.timings.poll,
      };

      let said = self.type_marked(pane, from, at, put.lead(send.on_chat()), text, pace).await;

      if said.is_ok()
        && let Some(received) = received
      {
        self.press_on(pane, at, WordTiming::new(&send.name, received, typed)).await;
      }

      said
    };

    if said.is_err() {
      self.pushing(false);
      self.hand(false);

      return said;
    }

    // Every word a talk's program takes holds a place in its times, one carrying no room message too.
    if let Some(talk) = &mut self.talk {
      let (messages, offered) = timed.unwrap_or_else(|| (Vec::new(), tokio::time::Instant::now()));

      talk.word(messages, now_ms() - offered.elapsed().as_millis() as i64, Some(at));
    }

    // A word the record never took has no submit coming, which would leave its mark to a person's line.
    if !word_written_down(self.lines(), at) {
      self.hand(false);
    }

    self.pushing(false);

    said
  }

  // A line of the send's, on the server's output and in the caller's run log.
  pub(super) async fn say(&mut self, said: &str) {
    println!("{said}");
    self.watch.note(said).await;
  }

  // Words put into the working send as a notice, and what came of it said: `done`, or that `failed` and why.
  pub(super) async fn tell(&mut self, pane: &str, words: &str, done: String, failed: &str) {
    let said = match self.type_notice(pane, Put::Notice.lead(self.send.on_chat()), words).await {
      Ok(_) => done,
      Err(fault) => format!("{}: {failed}: {}: {}", self.send.name, fault.code, fault.message),
    };

    self.say(&said).await;
  }

  // A notice typed into the working send, which holds its place in a talk's times like any word taken.
  pub(super) async fn type_notice(&mut self, pane: &str, lead: &str, text: &str) -> Result<Value, Fault> {
    if let Some(refused) = self.unread_refusal(pane).await {
      return Err(refused);
    }

    let at = self.lines().len();
    let said = prompt_with_lead(self.herdr, pane, lead, text).await;

    if said.is_ok()
      && let Some(talk) = &mut self.talk
    {
      talk.word(Vec::new(), now_ms(), Some(at));
    }

    said
  }

  // Words put into the program: a live talk's words of no lead pasted and submitted here, `enter` pressed
  // until the record holds them past `at`, and every other word by herdr's own prompt. Once the words are pasted
  // nothing refuses them, since a refusal would have them put in twice.
  pub(super) async fn put_words(
    &mut self,
    pane: &str,
    from: usize,
    at: usize,
    lead: &str,
    text: &str,
  ) -> Result<Value, Fault> {
    if let Some(refused) = self.unread_refusal(pane).await {
      return Err(refused);
    }

    if self.talk.is_none()
      || !lead.is_empty()
      || text.chars().count() > RESIDENT_RUN.talk_paste_chars
      || !pastes(text)
    {
      return prompt_with_lead(self.herdr, pane, lead, text).await;
    }

    if let Some(refused) = typing_refusal(self.herdr, pane).await {
      return Err(refused);
    }

    let said = paste(self.herdr, pane, text).await?;
    let pace = Duration::from_millis(RESIDENT_RUN.talk_enter_ms);
    let by = tokio::time::Instant::now() + self.send.timings.submit;

    tokio::time::sleep(pace).await;

    // The first `enter` goes whatever the record holds: a notice queued meanwhile reads as words written down.
    loop {
      // An `enter` at a question would answer it.
      if typing_refusal(self.herdr, pane).await.is_none()
        && self.unread_refusal(pane).await.is_none()
        && let Err(fault) = send_keys(self.herdr, pane, &["enter"]).await
      {
        println!("{}: the enter for a pasted word did not go: {fault}", self.send.name);
      }

      tokio::time::sleep(pace).await;

      if word_written_down(self.lines(), at)
        || self.round_state(from) == RoundState::Interrupted
        || tokio::time::Instant::now() >= by
      {
        return Ok(said);
      }
    }
  }

  // Words typed into the program under the run's `handed` and `pushing` marks, which the caller has set, and
  // waited on until the record holds them past `at`. A refusal takes both marks back.
  pub(super) async fn type_marked(
    &mut self,
    pane: &str,
    from: usize,
    at: usize,
    lead: &str,
    text: &str,
    pace: Duration,
  ) -> Result<Value, Fault> {
    let said = self.put_words(pane, from, at, lead, text).await;

    if said.is_err() {
      self.pushing(false);
      self.hand(false);

      return said;
    }

    // The keys have only now gone, however long they took, so the mark's freshness runs from here.
    self.pushing(true);

    let by = tokio::time::Instant::now() + self.send.timings.submit;

    while !word_written_down(self.lines(), at)
      && self.round_state(from) != RoundState::Interrupted
      && tokio::time::Instant::now() < by
    {
      tokio::time::sleep(pace).await;
    }

    said
  }

  // A prompt typed behind work the program is at. A live talk's words that wait for an answer are pressed on into
  // it where it is only waiting on a tool: while it writes, the keys would drop a line half written.
  pub(super) async fn type_behind(
    &mut self,
    pane: &str,
    from: usize,
    lead: &str,
    text: &str,
  ) -> Result<Value, Fault> {
    self.hand(true);
    self.pushing(true);

    let said = self.type_marked(pane, from, from, lead, text, self.send.timings.poll).await;

    if said.is_ok() && self.talk.is_some() && talk_guard::waits(text) && waits_on_tool(self.lines()) {
      self.press(pane, from).await;
    }

    said
  }

  async fn press_on(&mut self, pane: &str, at: usize, mut timing: WordTiming) {
    if word_written_down(self.lines(), at) {
      timing.seen(at);
    }

    self.press(pane, at).await;
    self.timed.push(timing);
  }

  // Presses the keys that have the program read a word it holds queued, on a line that reads its background
  // work apart and only while herdr reads it working: a program at rest takes the word by itself, and one
  // stopped on a question is not to be typed at.
  async fn press(&mut self, pane: &str, at: usize) {
    let keys = send_now_keys(&self.send.provider);
    let queued = sends_owed(self.lines().get(at..).unwrap_or_default(), Notices::Apart).queued > 0;

    if self.notices == Notices::Apart
      && !keys.is_empty()
      && queued
      && self.look(pane, GoneConfirm::default(), i64::MIN).await.is("working")
      && self.unread_refusal(pane).await.is_none()
      && let Err(fault) = send_keys(self.herdr, pane, &keys).await
    {
      println!("{}: the keys to read a word at once did not go: {fault}", self.send.name);
    }
  }

  // Each word put in to be read at once is logged once the record shows it taken.
  fn note_taken(&mut self) {
    if self.timed.is_empty() {
      return;
    }

    let records = self.tail.look();

    word_timing::note_taken(&mut self.timed, records);
  }

  // Puts behind the prompt every word that came for the run while the send was prepared and its program was
  // coming up.
  pub(super) fn gather(&self, listening: Option<&aside::Listening>, prompt: &mut String) {
    let Some(listening) = listening else { return };

    for gathered in listening.gather() {
      if let Some((place, _)) = &self.standing {
        let _ = note_pushed(&place.path, listening.run(), &gathered.answers);
      }

      prompt.push_str("\n\n");
      prompt.push_str(&gathered.words);
    }
  }

  // One word this run is owed, put into its program and answered with what became of it: the offer that
  // waited for the run, else the next word its watch is owed. Where the send's work stands refused, the offer
  // is answered refused and the reason comes back, for the caller to end the send with it.
  pub(super) async fn take_word(
    &mut self,
    pane: &str,
    from: usize,
    listening: Option<&aside::Listening>,
  ) -> Result<bool, String> {
    self.note_taken();

    let offered = listening.and_then(aside::Listening::take);
    // A word offered from outside is typed as the consumer composed it, a room's lines among them; the watch's
    // own words are worded for the send's line.
    let words = match &offered {
      Some(offered) => Some(offered.words.clone()),
      None => self.watch.words().await.map(|words| self.send.wrapped(&words)),
    };

    let Some(words) = words else { return Ok(false) };

    if let Some(why) =
      send_refusal(&self.ground.db, &self.ground.machine(), JOB_WORK_KEY, &BTreeMap::new()).await
    {
      if let (Some(listening), Some(offered)) = (listening, offered) {
        listening.said(offered, AsideOutcome::Refused);
      }

      return Err(why);
    }

    // The program can read the words and call a tool of the send at once, so the numbers are noted first.
    if let (Some((place, _)), Some(listening), Some(offered)) = (&self.standing, listening, &offered) {
      let _ = note_pushed(&place.path, listening.run(), &offered.answers);
    }

    let typing = listening.map(|listening| {
      let answers = offered.as_ref().map_or(&[][..], |offered| &offered.answers);

      listening.typing(answers, self.tail.path())
    });
    let received = offered.as_ref().filter(|offered| offered.now).map(|offered| offered.at);

    let timed = offered.as_ref().map(|offered| (offered.answers.clone(), offered.at));
    let outcome = match self.push_word(pane, from, Put::Joined, &words, received, timed).await {
      Ok(_) => AsideOutcome::Delivered,
      Err(fault) if is_blocked(&fault) => AsideOutcome::Waiting,
      Err(_) => AsideOutcome::Refused,
    };

    if let (Some(listening), Some(typing)) = (listening, typing) {
      listening.typed(typing, outcome == AsideOutcome::Delivered);
    }

    match (listening, offered) {
      (Some(listening), Some(offered)) => listening.said(offered, outcome),
      _ => self.watch.said(outcome).await,
    }

    Ok(outcome == AsideOutcome::Delivered)
  }

  // Whether the send's program still stands: the process its words went into not gone, and for a pane of
  // the send's own a pane herdr has not said is gone.
  pub(super) async fn program_stands(&mut self, pane: &str) -> bool {
    if matches!(self.peer(), Peer::Gone(_)) {
      return false;
    }

    self.standing.is_some() || status_of(self.herdr, pane, GoneConfirm::default()).await != Look::Gone
  }

  pub(super) fn round_state(&mut self, from: usize) -> RoundState {
    let notices = self.notices;
    let records = self.lines();

    read_round(records.get(from..).unwrap_or_default(), notices).state
  }
}

// What a command of the program's own came to, out of its own words (docs/agent-control.md, 「How a command of
// the program's own ends」).
pub(super) async fn command_ended<W: Watch>(
  door: &mut Door<'_, W>,
  pane: &str,
  records: &[Value],
  from: usize,
  read: &crate::door::record::SendRead,
  failure: Option<(String, Option<String>)>,
) -> Ending {
  let send = door.send;
  let said = command_words(records, from);

  // Said as its error, or ended by a failure its hook reported, whichever came first.
  if let Some((error, kind)) = said.as_ref().filter(|said| said.error).map_or_else(
    || failure.clone(),
    |said| Some((said.text.clone(), failure.clone().and_then(|(_, kind)| kind))),
  ) {
    return Ending::Errored { error, kind };
  }

  let Some(said) = said else {
    door.clear_command(pane).await;

    let shown = door.screen(pane).await;
    let screen = door.kept_screen(&DOOR_WORDS.screens.silent, shown).await;

    return Ending::Silent { screen };
  };

  // A fold word the program answered without folding is a failed compaction, whatever words it chose.
  if send.prompt == FOLD_WORD && !compacted_since(records, from) {
    return Ending::Errored {
      error: said.text,
      kind: None,
    };
  }

  door.close("exited").await;

  let mut reply = read.reply(&send.session, read.spend.clone());

  reply.text = said.text;

  Ending::Answered {
    reply: Box::new(reply),
    records: records.len(),
  }
}
