//! A round read off a record: the sends owed, the notices and where it ends.

use super::*;

const INTERRUPTED_MARK: &str = "[Request interrupted by user";

// How the program opens a line of its own that tells the model a background task has moved.
pub(super) const NOTICE_MARK: &str = "<task-notification>";

pub(super) fn spoken_text(record: &Value) -> String {
  match record.pointer("/message/content") {
    Some(Value::String(text)) => text.clone(),
    Some(Value::Array(blocks)) => blocks
      .iter()
      .map(|block| {
        if text_of(block, "type") == Some("text") {
          text_of(block, "text").unwrap_or("")
        } else {
          ""
        }
      })
      .collect(),
    _ => String::new(),
  }
}

// The words a line shows handed to the program — the round's prompt or words pushed into it — rather than a
// tool's answer, the program's own bookkeeping, a background task's notice or an interruption. Words the program
// took inside a send of its own are written as an attachment or as a user line.
fn spoken_handed(record: &Value) -> Option<String> {
  if is_true(record, "isSidechain") || is_true(record, "isMeta") {
    return None;
  }

  let spoken = match kind(record) {
    Some("user") => spoken_text(record),
    Some("attachment") => absorbed_words(record)?.to_owned(),
    _ => return None,
  };
  let text = spoken.trim_start();

  (!text.is_empty() && !text.starts_with(NOTICE_MARK) && !text.starts_with(INTERRUPTED_MARK))
    .then_some(spoken)
}

fn handed_words(record: &Value) -> bool {
  spoken_handed(record).is_some()
}

/// The words a line shows the program took: none for a compaction's summary, which only retells them.
pub fn taken_words(record: &Value) -> Option<String> {
  spoken_handed(record).filter(|_| !is_true(record, "isCompactSummary"))
}

// The words of a queued prompt the program took mid-send.
fn absorbed_words(record: &Value) -> Option<&str> {
  let attachment = record.get("attachment")?;

  (text_of(attachment, "type") == Some("queued_command")
    && text_of(attachment, "commandMode") == Some("prompt"))
  .then(|| attachment.get("prompt").and_then(Value::as_str))
  .flatten()
}

/// Where the program first took words handed over at or after `from`, as a send's own first line or inside
/// one; a word still standing in its queue is not taken yet.
pub fn taken_in(records: &[Value], from: usize) -> Option<usize> {
  records
    .get(from..)?
    .iter()
    .position(|record| taken_words(record).is_some())
    .map(|at| at + from)
}

/// Where the program first took words handed over at or after `from`, and that line's stamp in milliseconds.
pub fn taken_at(records: &[Value], from: usize) -> Option<(usize, i64)> {
  let at = taken_in(records, from)?;
  let stamp = chrono::DateTime::parse_from_rfc3339(text_of(&records[at], "timestamp")?).ok()?;

  Some((at, stamp.timestamp_millis()))
}

// Whether a line is a send's own first line: the words handed over that opened the send, or the background
// task's notice the program took up as a send of its own. A tool's answer, the program's own bookkeeping and an
// interruption begin nothing. Where a taking off the queue opened a send, this line is the record's mark that
// the send has begun, so a later taking off goes to a send after it.
fn opens_send(record: &Value) -> bool {
  if kind(record) != Some("user") || is_true(record, "isSidechain") || is_true(record, "isMeta") {
    return false;
  }

  let text = spoken_text(record);
  let text = text.trim_start();

  !text.is_empty() && !text.starts_with(INTERRUPTED_MARK)
}

/// How a round reads the sends its program opens on its own, on a background task's finished notice
/// (docs/agent-control.md, 「The round's answer」, 「Background work on a line that carries it apart」).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notices {
  /// The round that launched the work waits for its notice's send and adds that send's answer to its own: a
  /// job's send, and a send of every line that does not carry its background apart.
  Joined,
  /// A notice's send is no round's: the round owes it nothing, waits for none and takes nothing from it, and
  /// a notice still queued is not words the round handed over.
  Apart,
}

impl Notices {
  /// How a send of the line reads notices, as the line declares it.
  pub fn of_line(line: &str) -> Self {
    if policy::run_lines::RUN_LINES.background_apart(line) {
      Self::Apart
    } else {
      Self::Joined
    }
  }
}

/// What a round of the program still has coming, out of the record it wrote since the round went in
/// (docs/agent-control.md, 「Words that arrive while a send is working」): the words it was handed and
/// has not yet taken, and the sends the round owes — the one it opened with, one more for every taking
/// off of the queue that opened a send, and one more for every send whose first words handed over came
/// straight in as a prompt. Words that waited together are taken off together and answered in one send,
/// which the send's own first line tells apart from a send opened on its own taking off. A word taken
/// inside a send is removed rather than taken off, and opens nothing; words pulled back into the input
/// leave nothing queued. A word pushed after the send had ended is never queued: the program takes it
/// straight as a prompt, so words handed over that open a send nothing was taken off the queue for owe a
/// send of their own. Read with notices apart, a queued notice is no word handed over and one taken off the
/// queue owes the round nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Owed {
  pub queued: u64,
  pub owed: u64,
  /// How much of what stands queued is a background task's notice rather than words handed over, whatever
  /// reading the counts are taken for.
  pub queued_notices: u64,
  /// How many sends a taking off of a queue that held one in opened. A taking off owes a send, not every
  /// entry: entries that went off together before the send the first of them opened had begun are answered in
  /// one send. A taking off after that line opens a send of its own, though no end line stands between the
  /// two, since the program takes the next entries off its queue while the send before them still works. A
  /// taking off the reading saw no line queue is in none of them: it opens no send, which is what a record
  /// read from part of its way through holds. `owed` counts the same sends, beside the ones words handed
  /// over opened straight as a prompt.
  pub take_off_sends: u64,
  /// Whether words were taken off the queue and the turn they open has no line yet: the program writes the
  /// end line of the send before it between the two. A second end line gives such a turn up.
  pub turn_unbegun: bool,
}

/// One entry standing in the program's queue.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
  /// Words handed over and not yet taken.
  Word,
  /// A background task's notice not yet taken, under the task it names where its line names one.
  Notice(Option<String>),
}

impl Entry {
  fn notice(&self) -> bool {
    matches!(self, Self::Notice(_))
  }

  /// Whether a removal of `asked` takes this entry off the queue: the notice of the same task, and where
  /// either side names no task, any notice; words for words.
  fn taken_off_by(&self, asked: &Self) -> bool {
    match (self, asked) {
      (Self::Notice(held), Self::Notice(asked)) => {
        let (held, asked) = (held.as_deref(), asked.as_deref());

        held.is_none() || asked.is_none() || held == asked
      }
      (Self::Word, Self::Word) => true,
      _ => false,
    }
  }

  /// Whether this is a notice of the task `asked` names, which the notice the program queues now stands in
  /// for: one notice of a task is kept, however many times the program queues it.
  fn same_task(&self, asked: &Self) -> bool {
    matches!((self, asked), (Self::Notice(Some(held)), Self::Notice(Some(asked))) if held == asked)
  }
}

/// The program's queue as its operations leave it, each entry under the place of the line that queued it.
#[derive(Default)]
struct Queue(std::collections::VecDeque<(u64, Entry)>);

impl Queue {
  /// Applies a queue operation read at `at`, answering the entry it took off the queue.
  fn apply(&mut self, record: &Value, at: u64) -> Option<Entry> {
    let entry = queued_entry(record);

    match text_of(record, "operation") {
      Some("enqueue") => match self.0.iter_mut().find(|(_, held)| held.same_task(&entry)) {
        Some((_, held)) => *held = entry,
        None => self.0.push_back((at, entry)),
      },
      // The front goes where the record names nothing the queue holds: a removal read before the line it
      // removed is how a reader armed partway through a record sees one.
      Some("remove") => {
        let place = self.0.iter().position(|(_, held)| held.taken_off_by(&entry)).unwrap_or(0);

        return self.0.remove(place).map(|(_, gone)| gone);
      }
      Some("popAll") => self.0.clear(),
      Some("dequeue") => return self.0.pop_front().map(|(_, gone)| gone),
      _ => {}
    }

    None
  }

  fn holds(&self, asked: &Entry) -> bool {
    self.0.iter().any(|(_, held)| held.taken_off_by(asked))
  }
}

/// The lines that queued words, each by the place it was handed in under, and those of them whose words the
/// program's queue still holds.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct WordQueue {
  pub queued: Vec<u64>,
  pub standing: Vec<u64>,
}

/// The queue of words read off lines that may start partway through the record, so a removal of a notice the
/// lines never showed queued takes no word off.
pub fn word_queue<'a>(lines: impl IntoIterator<Item = (u64, &'a Value)>) -> WordQueue {
  let mut queue = Queue::default();
  let mut queued = Vec::new();

  for (at, record) in lines {
    if kind(record) != Some("queue-operation") {
      continue;
    }

    let entry = queued_entry(record);
    let operation = text_of(record, "operation");

    if operation == Some("remove") && entry.notice() && !queue.holds(&entry) {
      continue;
    }

    if operation == Some("enqueue") && entry == Entry::Word {
      queued.push(at);
    }

    queue.apply(record, at);
  }

  let standing = queue.0.iter().filter(|(_, held)| *held == Entry::Word).map(|(at, _)| *at).collect();

  WordQueue { queued, standing }
}

pub fn sends_owed(records: &[Value], notices: Notices) -> Owed {
  // What stands queued, in order: the queue is taken off from its front.
  let mut queue = Queue::default();
  // The sends the round owes beside the one it opened with: those a taking off of the queue opened, and those
  // words handed over opened by coming straight in as a prompt.
  let mut take_off_sends: u64 = 0;
  let mut prompt_sends: u64 = 0;
  // Whether a taking off since the last end line opened a send that has written no end line yet, and whether
  // the send it opened has begun — its own first line written. Entries gone off before that line are answered
  // in the one send the first of them opened; a taking off after it goes to a send of its own, since the
  // program takes the next entries off its queue while the send before them still works and answers them in
  // the send after it, so two takings off stand between one pair of end lines and owe two sends.
  let mut opened = false;
  let mut begun = false;
  // Right after an end line, until the next words handed over: whether the send that follows was
  // already counted by what was taken off the queue before the end.
  let mut after_end: Option<bool> = None;
  // The notices whose own line went into the main conversation since the last end line, by the task each
  // names: a notice gone off the queue at rest opens a send only where its line stands among them.
  let mut notice_lines: Vec<Entry> = Vec::new();
  // The end lines read since words were taken off the queue whose turn has no line yet.
  let mut unbegun: Option<u8> = None;

  for record in records {
    if is_send_end(record) {
      unbegun = unbegun.filter(|ends| *ends == 0).map(|ends| ends + 1);
      // A send that had begun is over at this line, so it stands for none that follows.
      after_end = Some(opened && !begun);
      opened = false;
      begun = false;
      notice_lines.clear();
      continue;
    }

    if begins_turn(record) {
      unbegun = None;
    }

    if let Some(line) = notice_line(record) {
      notice_lines.push(line);
    }

    // The record's mark that the send a taking off opened has begun. It is written down here, before the
    // accounting of the line, because the send a taking off opened most often begins on words handed over,
    // which the accounting below passes over as already counted.
    if opened && !begun && opens_send(record) {
      begun = true;
    }

    if let Some(counted) = after_end
      && handed_words(record)
    {
      if !counted && !opened {
        prompt_sends += 1;
      }

      after_end = None;
      continue;
    }

    if kind(record) != Some("queue-operation") {
      continue;
    }

    let gone = queue.apply(record, 0);

    match text_of(record, "operation") {
      Some("remove") => {
        // A background task's notice the program took off its queue while it rests opened the send that notice
        // woke: its own line went in ahead of this one, and the round owes and waits for that send as it owes one
        // a taking off opened. Read with notices apart a notice opens no send of the round; a notice gone off
        // while the round's own send still works is answered inside it and opens none, which is what `opened`
        // holds here. The notice's line stands before this one, so the send it opened has begun. A removal at
        // rest whose notice wrote no line of its own since the last end opened nothing: a subagent's background
        // work goes off the main queue that way, and counting it would leave the round owing a send that never
        // comes, its job ended for silence after its last send had ended.
        if notices == Notices::Joined
          && after_end.is_some()
          && !opened
          && gone.as_ref().is_some_and(Entry::notice)
          && notice_lines.iter().any(|line| line.taken_off_by(&queued_entry(record)))
        {
          opened = true;
          begun = true;
          take_off_sends += 1;
        }
      }
      Some("dequeue") => {
        let notice_taken = gone.as_ref().is_some_and(Entry::notice);

        // Read apart, a notice's taking off owes the round nothing, and it opens no send of its counting.
        if notices == Notices::Apart && notice_taken {
          continue;
        }

        if gone == Some(Entry::Word) {
          unbegun = Some(0);
        }

        // A taking off of an entry the record never showed queued opens no send, which is what a record read
        // from part of its way through holds: the round is not left owing a send none is coming for.
        if gone.is_some() && (!opened || begun) {
          opened = true;
          begun = false;
          take_off_sends += 1;
        }
      }
      _ => {}
    }
  }

  let queued_notices = queue.0.iter().filter(|(_, entry)| entry.notice()).count() as u64;
  let queued = match notices {
    Notices::Joined => queue.0.len() as u64,
    Notices::Apart => queue.0.len() as u64 - queued_notices,
  };

  Owed {
    queued,
    owed: 1 + take_off_sends + prompt_sends,
    queued_notices,
    take_off_sends,
    turn_unbegun: unbegun.is_some(),
  }
}

/// Whether a line is the first a turn writes: a send's own first line or words handed over. A compaction's
/// summary is nobody's words and begins none.
pub(super) fn begins_turn(record: &Value) -> bool {
  !is_true(record, "isCompactSummary") && (opens_send(record) || handed_words(record))
}

// The notice a line of the main conversation went in as, under the task it names: the program writes a
// background task's notice it takes up as a user line of its own. A notice a subagent's own work raised goes off
// the main queue too, but never goes into the main conversation as a line, and opens no send there.
fn notice_line(record: &Value) -> Option<Entry> {
  if kind(record) != Some("user") || is_true(record, "isSidechain") {
    return None;
  }

  let spoken = spoken_text(record);

  spoken
    .trim_start()
    .starts_with(NOTICE_MARK)
    .then(|| Entry::Notice(queued_task(&spoken).filter(|task| !task.is_empty())))
}

// Whether a queue operation queued a background task's notice rather than words handed over: the program
// writes the notice it queues whole.
fn holds_notice(record: &Value) -> bool {
  text_of(record, "content").is_some_and(|content| content.trim_start().starts_with(NOTICE_MARK))
}

// What a queue operation put in the program's queue: a background task's notice, under the task it names, or
// the words handed over. The task is all the queue reading asks of a notice and the only part of one taken
// out, since a queue line is read on every look of a send: it comes from the notice where the line still holds
// its words, and from the mark a reader past its floor left, which keeps the task for just this.
fn queued_entry(record: &Value) -> Entry {
  if !holds_notice(record) {
    return Entry::Word;
  }

  let named = text_of(record, "task")
    .map(str::to_owned)
    .or_else(|| queued_task(text_of(record, "content").unwrap_or_default()))
    .filter(|task| !task.is_empty());

  Entry::Notice(named)
}

// The task a queued notice names, which is all the queue reading needs of one.
fn queued_task(content: &str) -> Option<String> {
  static TASK: LazyLock<Regex> = LazyLock::new(|| tag("task-id"));

  TASK.captures(content).map(|found| found[1].to_owned())
}

// A queue operation as a reading of the whole record reads it ([`sends_owed`], [`rests_apart`]): what it did
// to the queue, and for a background task's notice the task it names — the one thing of its words a reader
// past its floor keeps, since the program keeps one notice of a task.
pub(super) fn queue_mark(record: &Value) -> Value {
  let (content, task) = match queued_entry(record) {
    Entry::Word => ("", Value::Null),
    Entry::Notice(task) => (NOTICE_MARK, task.map_or(Value::Null, Value::String)),
  };

  serde_json::json!({
    "type": "queue-operation",
    "operation": record.get("operation").cloned().unwrap_or(Value::Null),
    "content": content,
    "task": task,
  })
}

/// Whether the record says a send the round owes is still coming that has written no end line
/// (docs/agent-control.md, 「What a round owes, read off the record」): a background task's notice stands
/// queued, which the program takes up as a send of its own no sooner than its own send has ended, or an entry
/// gone off the queue opened a send — a notice, or words handed over — and the end lines the record holds do
/// not reach past the sends opened so far. Entries gone off before the send the first of them opened had begun
/// opened one send, so the count is of entries gone off and not of every entry, and a round that is over holds
/// one end line more than it holds goings off — the send its prompt opened was opened by none of them — while a
/// send a going off opened is going the two stand equal. An entry the record never showed queued opens no send
/// and holds nothing; where a word still stands queued beside it, the count is the one the rest rule passes
/// over. Read with notices apart, a notice is no send the round owes, and its send's end line stands among the
/// ends though no going off counts it, so a word taken off whose turn has no line yet is a send coming
/// whatever the counts read.
pub fn send_coming(records: &[Value], notices: Notices) -> bool {
  let owed = sends_owed(records, notices);
  let ends = records.iter().filter(|record| is_send_end(record)).count() as u64;
  let queued_notice = notices == Notices::Joined && owed.queued_notices > 0;

  let unbegun = notices == Notices::Apart && owed.turn_unbegun;

  queued_notice || unbegun || (owed.queued == 0 && ends > 0 && ends <= owed.take_off_sends)
}

/// Where the words given went into the record as a send's own first line, at or after `from`: the last such
/// place, which is where the round's answer is read from when a stop asked for a send of its own
/// (docs/sessions.md, 「The handoff a job's session leaves」).
pub fn words_handed_over(records: &[Value], from: usize, said: &str) -> Option<usize> {
  let round = records.get(from..)?;

  round
    .iter()
    .rposition(|record| {
      kind(record) == Some("user") && !is_true(record, "isSidechain") && spoken_text(record).contains(said)
    })
    .map(|at| at + from)
}

/// Whether a send wrote its end at or after `from`: the send that began there is over, whatever else the round
/// still owes. Where a stop asked for one send of its own, that send's end is what its waiter waits for, and a
/// background notice that came after it is no reason to lose the answer the send wrote
/// (docs/sessions.md, 「The handoff a job's session leaves」).
pub fn send_ended_since(records: &[Value], from: usize) -> bool {
  records.get(from..).is_some_and(|rest| rest.iter().any(is_send_end))
}

/// How many sends of the round wrote their `turn_duration` line, as the run log names the count: read
/// narrower than a send's end, which the stop a program writes also marks.
pub fn duration_ends(records: &[Value]) -> usize {
  records
    .iter()
    .filter(|record| kind(record) == Some("system") && text_of(record, "subtype") == Some("turn_duration"))
    .count()
}

/// Whether the record's end is the end of a round read this way, for the rule that ends a wait a count
/// would never finish ([`sends_owed`], [`send_coming`], docs/agent-control.md, 「What a round owes, read off
/// the record」): the last line of the conversation is a send's end, and no send the round owes stands
/// unwritten behind it.
pub fn at_round_end(records: &[Value], notices: Notices) -> bool {
  ends_on_send_end(records) && !send_coming(records, notices)
}

/// Whether the program's foreground is at rest, read off the record alone where a background task of its
/// own keeps its screen reading as working: the last line of the conversation, notices queued or taken up
/// inside a send passed over, is a send's end, and no word handed over still waits in its queue or, taken
/// off it, for its turn to begin.
pub fn rests_apart(records: &[Value]) -> bool {
  let last = records.iter().rev().find(|record| {
    is_send_end(record)
      || (matches!(kind(record), Some("user" | "assistant")) && !is_true(record, "isCompactSummary"))
      || (kind(record) == Some("queue-operation") && !holds_notice(record))
  });

  let owed = sends_owed(records, Notices::Apart);

  last.is_some_and(is_send_end) && owed.queued == 0 && !owed.turn_unbegun
}

/// Where a round of the program stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundState {
  Working,
  Ended,
  Interrupted,
}

// What one send of a round was opened by, for what its answer does to the round's.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SendOf {
  Handed,
  Program,
  /// A notice of agency's own, and no other word handed over.
  Notice,
}

// The summary a compaction writes stands as a user line, and is nobody's words.
fn send_of(send: &[Value]) -> SendOf {
  let own = |record: &&Value| !is_true(record, "isCompactSummary");
  let mut words = send.iter().filter(own).filter(|record| handed_words(record)).peekable();

  if words.peek().is_none() {
    return SendOf::Program;
  }

  if !words.all(agency_notice) {
    return SendOf::Handed;
  }

  let opener = send.iter().filter(own).find(|record| opens_send(record));

  if opener.is_some_and(agency_notice) { SendOf::Notice } else { SendOf::Program }
}

// Whether words handed over are a notice of agency's own and nothing else, told by their text alone: a job's by
// the lead it went in behind, a chat's by the line and the words it stands in.
fn agency_notice(record: &Value) -> bool {
  let spoken = match absorbed_words(record) {
    Some(words) => words.to_owned(),
    None => spoken_text(record),
  };
  let text = spoken.trim();
  let lead = &RESIDENT_RUN.notice_lead;

  if text.starts_with(lead.as_str()) {
    return [&RESIDENT_RUN.joined_lead, &RESIDENT_RUN.pasted_lead, &RESIDENT_RUN.apart_lead]
      .iter()
      .all(|other| !text.contains(other.as_str()));
  }

  // A chat's words go in with nothing typed before them, so the program's tag around a paste can stand first.
  let mut lines = text
    .lines()
    .filter(|line| !line.starts_with("<pasted_content") && !line.starts_with("</pasted_content"))
    .peekable();

  lines.peek().is_some() && lines.all(chat_notice)
}

fn chat_notice(line: &str) -> bool {
  let notices = [
    &DOOR_WORDS.chat.compacted,
    &TOOL_CLOCK.call.in_process_cut,
    &TOOL_CLOCK.call.silent.cut,
    &TOOL_CLOCK.call.silent.cut_background,
    &TOOL_CLOCK.stall.repeat_words,
    &TOOL_CLOCK.round.failing_words,
  ];

  chat_words(line).is_some_and(|words| {
    notices
      .iter()
      .any(|notice| words.starts_with(notice.split('{').next().unwrap_or_default()))
  })
}

// The words of a line standing in the chat's one-line shape.
fn chat_words(line: &str) -> Option<&str> {
  let (head, rest) = DOOR_WORDS.chat.line.split_once("{time}")?;
  let (between, _) = rest.split_once("{words}")?;

  line.strip_prefix(head)?.split_once(between).map(|(_, words)| words)
}

/// A round of the program read out of what its record gained since it went in: where it stands, and
/// the answer built from its sends — a send opened by words handed over writes the reply again whole and
/// replaces it, a send the program opened on a background task's notice adds to it, or, read with notices
/// apart, is passed over, and a send a notice of agency's own opened adds to the answer before it, or, read
/// with notices apart, is passed over where one stands — with each send's answer it was built from, in order. A round with an
/// error in the answer's place answers nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
  pub state: RoundState,
  pub text: String,
  pub answers: Vec<SpannedAnswer>,
}

pub fn read_round(records: &[Value], notices: Notices) -> Round {
  // A round read on every look of a send is read for its answers alone: what else a send's reading
  // gathers, its spend and the work it left going, is read once, at the send's end.
  let errored = last_answer(records).0.is_some_and(|last| is_true(last, "isApiErrorMessage"));
  let Owed {
    queued,
    owed,
    turn_unbegun,
    ..
  } = sends_owed(records, notices);
  let mut ends: u64 = 0;
  let mut last_end: Option<usize> = None;
  let mut last_interrupt: Option<usize> = None;
  let mut answer = String::new();
  let mut answers: Vec<SpannedAnswer> = Vec::new();
  let mut from = 0;

  for (at, record) in records.iter().enumerate() {
    if is_send_end(record) {
      last_end = Some(at);
      ends += 1;

      let send = &records[from..=at];
      let text = answer_since(send, 0);

      if !text.is_empty() {
        let ended_at = stamp_ms(record);

        match (send_of(send), answers.last_mut()) {
          // A notice asks for no answer of its own, so what it drew never takes the place of one before it.
          (SendOf::Notice, Some(before)) => {
            if notices == Notices::Joined {
              answer = format!("{answer}\n\n{text}");
              before.text = format!("{}\n\n{text}", before.text);
              before.ended_at = ended_at;
            }
          }
          // Read with notices apart, a send the program opened on its own is no round's.
          (SendOf::Program, _) if notices == Notices::Apart => {}
          (by, _) => {
            let opened = if by == SendOf::Program { Opened::Program } else { Opened::Handed };

            answer = if answer.is_empty() || opened == Opened::Handed {
              text.clone()
            } else {
              format!("{answer}\n\n{text}")
            };
            answers.push(SpannedAnswer {
              text,
              opened,
              ended_at,
            });
          }
        }
      }

      from = at + 1;
    } else if kind(record) == Some("user") && spoken_text(record).starts_with(INTERRUPTED_MARK) {
      last_interrupt = Some(at);
    }
  }

  let interrupted = match (last_interrupt, last_end) {
    (Some(interrupt), Some(end)) => interrupt > end,
    (Some(_), None) => true,
    _ => false,
  };
  // Read with notices apart, the round is over once the last words it handed over are answered: every word
  // taken and its turn begun, and the send the last of them went into ended. Sends the program opened on
  // its own are not counted. Read with notices joined, it also owes the send each subagent, workflow or
  // shell it put in the background opens on its notice, so it is not over while one of them still goes.
  let ended = !interrupted
    && queued == 0
    && match notices {
      Notices::Joined => ends >= owed && !background_going(records),
      Notices::Apart => {
        !turn_unbegun
          && records
            .iter()
            .rposition(handed_words)
            .is_some_and(|at| records[at..].iter().any(is_send_end))
      }
    };

  Round {
    state: if interrupted {
      RoundState::Interrupted
    } else if ended {
      RoundState::Ended
    } else {
      RoundState::Working
    },
    text: if errored { String::new() } else { answer },
    answers: if errored { Vec::new() } else { answers },
  }
}
