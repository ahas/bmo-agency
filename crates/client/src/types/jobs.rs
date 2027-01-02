//! Jobs, items, waits, assignments, borrows, the queue and launches.

use super::*;

/// One of the values the API accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum AssignmentState {
  #[serde(rename = "held")]
  Held,
  #[serde(rename = "running")]
  Running,
  #[serde(rename = "released")]
  Released,
}

/// Where a job stands: launched, its work's send going, its report under review, finished, or cut short.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JobState {
  #[serde(rename = "starting")]
  Starting,
  #[serde(rename = "running")]
  Running,
  #[serde(rename = "reviewing")]
  Reviewing,
  #[serde(rename = "ended")]
  Ended,
  #[serde(rename = "stopped")]
  Stopped,
}

/// The state a change takes a job to: the two that end it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JobEnd {
  #[serde(rename = "ended")]
  Ended,
  #[serde(rename = "stopped")]
  Stopped,
}

/// What chose a job's provider and model: its item's `model` label, its repository's pin or its role's
/// agents in their order (`order`). `forced` stands on a job row that holds it, and no job is given it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum JobChoice {
  #[serde(rename = "item")]
  Item,
  #[serde(rename = "forced")]
  Forced,
  #[serde(rename = "pin")]
  Pin,
  #[serde(rename = "order")]
  Order,
}

/// One piece of an item's conversation: a word the item was asked in, with who said it and when. An item's own
/// words are three — this conversation, its background and its goal. The goal opens every stage of the work, and
/// this conversation and the background are handed to the investigation alone
/// (bmo-job's `docs/api.md`, Items, 「Its three texts」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationPiece {
  /// The message the piece was copied from, where the room numbered it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub message_id: Option<i64>,
  /// Who said it: the sender's own name, or the agent an answer stands under where the receiver archived it itself.
  pub speaker_name: String,
  /// Epoch milliseconds; the moment it was said.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub at: Option<i64>,
  /// What was said, as it was said, in the language the speaker used.
  pub text: String,
}

/// The entries a rewrite takes out of an item's conversation: those carrying this number, said at `at` where it is
/// named (bmo-job's `docs/api.md`, Items, 「Its three texts」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationRemoval {
  /// The number of the message the entry was copied from.
  pub message_id: i64,
  /// Epoch milliseconds, the entry's `at`; named where entries of different times carry the number.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub at: Option<i64>,
}

/// ItemFilingAsk: an item a supervisor files; the agent is the one its harness plugin was started for, and the
/// room of the turn that files and the messages it answers are named by the calling program's own run record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemFilingAsk {
  pub agent_name: String,
  /// The room of the turn that files, read off the run standing in the place the calling program stands in; none
  /// where its run answers no room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<i64>,
  /// The room the item was asked in, where the call names it, as `FileItem`'s `askedIn` says.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_in: Option<i64>,
  /// The messages the item was asked in, in the order the receiver numbered them: those the call names, else the
  /// one its run holds; empty where its run answers none.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub messages: Vec<i64>,
  /// True where the model named the messages itself: the room the item was asked in then holds each of them, or
  /// the filing is refused.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub named: bool,
  /// The id of the session that files, read off the calling program's run; none where it names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub session: Option<String>,
  /// The filer says this is other work than what was filed already.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub separate: bool,
  pub title: String,
  /// What the work is to reach, in the language the asker used.
  pub goal: String,
  /// What stands around the work; left out, the item has no background.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What was found of the work before filing it, as far as the filer looked: a fault's cause, the place, what it
  /// was checked against. The investigation starts from it; left out, nothing was found.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words the item was asked in, in the order they were said; left out, the `messages` named stand.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// An item's one older text. Named on a filing it is refused with the goal's name, since nothing writes a brief
  /// any more; the document carries it nowhere, so a typed caller files a goal.
  #[serde(
    default,
    deserialize_with = "present",
    skip_serializing,
    skip_serializing_if = "Option::is_none"
  )]
  #[schemars(skip)]
  pub brief: Option<Option<String>>,
  pub queue_name: String,
  /// The repository the work is in, written as the item's `assigneeName`; none for host work.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  /// The project the filing chose by its id, or `none` for no project's work, as `FileItem`'s `project` says.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub project: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub priority: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub requester_name: Option<String>,
  #[serde(default)]
  pub labels: std::collections::BTreeMap<String, String>,
}

/// FileItem: an item to file as the supervisor asks it, everything but the agent its plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct FileItem {
  /// The item's name in the queue: a short line in the asker's language.
  pub title: String,
  /// What the work is to reach, in the language the person who asked wrote in. It holds no step, no file name and
  /// no repository: what is to be done is said in `steps`.
  pub goal: String,
  /// What stands around the work, where the goal cannot hold it all; left out, the item has no background.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What you found of the work before filing it, as far as you looked: a fault's cause, the place it stands (file
  /// and line where you saw it), what you checked it against, a choice you already made. The investigation starts
  /// from it instead of finding it again. Write what you saw, not guesses; left out, you found nothing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words the item was asked in. Leave it out: agency writes the messages named in `answering`, each with who
  /// said it and when, as they were said. Name it only for words standing in no message of those. An item placed
  /// in a project's queue from another room carries none, so say in `background` what the work needs of them.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// The numbers of the messages this item answers, as they stand at the head of each line you were given, lines
  /// from another room among them, or of earlier messages of such a room; one item's numbers are all of one room.
  /// Name them whenever your run holds more than one message; the item's conversation is those messages and no
  /// other. Left out where the run holds one, which is then the one, unless `answersNone` is true.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub answering: Vec<i64>,
  /// The number of the room the item was asked in, as a line's head shows it (`[chat:<number>]`). Name it only
  /// where the numbers in `answering` stand in several rooms, or, with `answersNone`, where the item was asked for
  /// in a room but by no numbered message, as in a live talk.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub asked_in: Option<i64>,
  /// True where the item answers none of the messages your run holds, such as a request handed over from a live
  /// talk or a fault you found yourself: no message is added, however many the run holds. Name no `answering` with
  /// it. With no `askedIn` it is no room's request, so name `project` for a project's work that is in no
  /// repository.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub answers_none: bool,
  /// Set only where a filing was refused `already-filed` and this is other work than the item it named.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub separate: bool,
  /// An item's one older text, which nothing writes any more: named here the filing is refused with the goal's
  /// name, and the document carries it nowhere.
  #[serde(
    default,
    deserialize_with = "present",
    skip_serializing,
    skip_serializing_if = "Option::is_none"
  )]
  #[schemars(skip)]
  pub brief: Option<Option<String>>,
  /// The queue it is filed in, unless a queue's owner answers a queue and scope of its own: the room's, or that
  /// of the project holding the repository.
  pub queue_name: String,
  /// The repository the work is in, by its internal name, so only that repository's worker takes it;
  /// left out for host work, which is in no repository. One change that reaches two or more repositories is one
  /// item: its repository the one it runs in, an umbrella where it has no home of its own, and its label
  /// `repositories` naming every repository it reaches, comma-separated.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub repository: Option<String>,
  /// Usually left out: work in a repository one project holds goes to that project's queue by itself. Name the
  /// project's id to choose where several hold the repository, or `none` to say the work is no project's.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub project: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub priority: Option<i64>,
  /// The worker it is to go to, where it names one; the repository's name where `repository` names one.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  /// Who asked for it.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub requester_name: Option<String>,
  /// Labels of the filer's own, each a string. `plan-from`, the number of an item whose finished investigation
  /// settled this work's cause, places and tests, has this item take that report as its plan and start at the
  /// implementation; `found` then says which part of the report is this work. `goal`, a queue goal's id, not the
  /// text of `goal`, places the item under that goal: read the ids with `project_goal`, naming `project` for a
  /// project's queue and leaving it out for a global one, and leave the label out where no goal fits. `tags`, ids
  /// of that same list's tags joined by commas, marks what sort of item it is: read them with `project_tag`
  /// likewise, and leave the label out where none fits.
  #[serde(default)]
  pub labels: std::collections::BTreeMap<String, String>,
}

/// ItemFiled: the item as the job service raised it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemFiled {
  pub id: i64,
  /// `open` where the job service's unattended labels opened it, `draft` otherwise.
  pub state: String,
  pub scope: Option<String>,
  /// The item's labels, each a string.
  pub labels: Value,
  /// The words the item was asked in, as the filing wrote them: the pieces named, or the messages the request
  /// named, read off the receiver, in the order they were said. Empty where neither came, and where the item was
  /// placed in another room's queue.
  #[serde(default)]
  pub conversation: Vec<ConversationPiece>,
  /// Where `conversation` came back empty, the one piece the item was raised from: the filing itself, under the
  /// filing supervisor's name at the moment of the filing. Null where any piece was written, and nothing of it
  /// stands in the item.
  #[serde(default)]
  pub raised_from: Option<ConversationPiece>,
  /// The sentence saying why the item holds none of the words named: they could not be read, or it was placed in
  /// another room's queue. Null where none was to be written or they all came. The item is filed either way.
  #[serde(default)]
  pub words_refused: Option<String>,
  /// Where the item went when the room it was asked in is not its queue's own, to be told in that room; null
  /// otherwise.
  #[serde(default)]
  pub placed: Option<String>,
}

/// ItemRewriteAsk: a further instruction put on an item filed already (docs/api.md, 「assignments and jobs」) —
/// its own words rewritten, the words this instruction was said in added to its conversation, and the steps its
/// work has not begun written again, all in one save. The agent is the one its harness plugin was started for.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRewriteAsk {
  pub agent_name: String,
  /// The room whose words this instruction was said in, read off the run standing in the place the calling
  /// program stands in; none where its run answers no room.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub room: Option<i64>,
  /// The messages this instruction was said in, in the order the receiver numbered them: those the call names,
  /// else the one its run holds; empty where its run answers none.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub messages: Vec<i64>,
  /// Whether the model named `messages` itself, rather than the run's one message being taken.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub named: bool,
  pub item_id: i64,
  /// What the work is to reach, rewritten; left out, the goal stands as it stood.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub goal: Option<String>,
  /// What stands around the work, rewritten; left out, the background stands as it stood.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What was found of the work, rewritten; left out, what stood stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The pieces this instruction adds, in the order they were said; left out, the messages your run answers stand.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// The entries this instruction takes out of the conversation that stood.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub removing: Vec<ConversationRemoval>,
}

/// ItemRewrite: a further instruction to put on an item filed already, everything but the agent its plugin was
/// started for. The words it names move the item's own texts; the plan it names stands behind the steps the work
/// has reached, which are out of every such write's reach.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRewrite {
  /// The item the instruction is put on.
  pub item_id: i64,
  /// What the work is to reach, in the language the person who asked wrote in. Left out, the goal stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub goal: Option<String>,
  /// What stands around the work; left out, the background stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub background: Option<String>,
  /// What was found of the work, rewritten as it now stands; left out, what stood stands.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words this instruction was said in. Leave it out: agency adds the messages named in `answering`, each
  /// with who said it and when, as they were said.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub conversation: Vec<ConversationPiece>,
  /// The numbers of the messages this instruction was said in, as they stand at the head of each line you were
  /// given, or of earlier messages of that room. Name them whenever your run holds more than one message; only
  /// those are added to the item's conversation. Left out where the run holds one, which is then the one, unless
  /// `answersNone` is true or the call only takes entries out.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub answering: Vec<i64>,
  /// True where this instruction was said in none of the messages your run holds: no message is added, however many
  /// the run holds. Name no `answering` with it.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub answers_none: bool,
  /// The entries to take out of the item's conversation, such as a message of another matter. A call naming these
  /// and no other change adds no message unless `answering` names one.
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub removing: Vec<ConversationRemoval>,
}

/// ItemRewritten: an item's further instruction as its one save left the item, and the judgement the orderer owes
/// it before it moves anything else (docs/api.md, 「assignments and jobs」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemRewritten {
  pub item: i64,
  pub title: String,
  /// What the work is to reach, as the save left it.
  pub goal: String,
  /// What stands around the work; none where the item says nothing.
  pub background: Option<String>,
  /// What was found of the work before it was filed, as the save left it; none where nothing was.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub found: Option<String>,
  /// The words the item was asked in, whole as it now holds them: what stood, and this instruction's pieces behind
  /// them. A background, goal or found a rewrite wrote over stands in the item's history and is answered nowhere a job
  /// is launched from; the entries it took out by `removing` are kept nowhere.
  pub conversation: Vec<ConversationPiece>,
  /// Where the item stood leased before the save, `run-to-end`: the words reached the item and the work under way
  /// was stopped by nothing.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
  /// Why the messages the request named were not added: they could not be read, or the model did not name them and
  /// they are of a room that is not the item's. Null where they came or none was to be added.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub words_refused: Option<String>,
  /// The judgements the save leaves to the orderer, said with the goal as it now stands.
  pub owes: String,
}

/// ItemStates: where items stand on their whole road, each named once, as one read of them answered it
/// (docs/api.md, 「item states」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemStates {
  /// epoch milliseconds: the moment this read was made.
  pub read_at: i64,
  /// One row per item named, in the order they were named.
  pub items: Vec<ItemState>,
}

/// ItemState: where one item stands, in one kebab-case code a consumer words as it likes, beside the facts of that
/// state. Every fact stands in every row and is null where the state names none, so a consumer reads the same
/// keys throughout (docs/api.md, 「item states」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ItemState {
  pub item: i64,
  /// Where the item stands: one of the codes the document lists, never a sentence.
  pub state: String,
  /// The item's job under way; none where no job of it is going.
  pub job: Option<i64>,
  /// The stage of the item's plan that job stands in, counted from 1; none where it runs no plan of stages or the
  /// review has left the stages behind for its final report.
  pub stage: Option<i64>,
  /// How many stages the plan holds; none where the job runs no plan of stages.
  pub stages: Option<i64>,
  /// What a review under way waits on: `close` where the examination reached the close and the close's send is
  /// owed, `live` where the stage worked on the live system waits for the deployment.
  pub review_waits: Option<String>,
  /// Where a close or a deployment stands: the repository the record's entry names, or the one the item is
  /// assigned to where it names none.
  pub repository: Option<String>,
  /// The commit that state stands on.
  pub commit: Option<String>,
  /// Every commit of the item's change that is not live yet, in the order its record of closes lists them.
  pub waiting_commits: Vec<WaitingCommit>,
  /// The goal whose unfinished work a waiting commit's deployment waits for; none where no commit of the item waits
  /// for a goal.
  #[serde(default)]
  pub goal_wait: Option<GoalWait>,
  /// What the item waits on, as whoever ordered it wrote it; none where it waits on nothing. Its words are the
  /// orderer's, carried as the item holds them.
  pub wait: Option<Wait>,
  /// What the job of it under way waits on; none where it waits on nothing, or where the answer gives no facts of
  /// it (docs/api.md, 「item states」).
  pub job_waiting: Option<JobWaiting>,
  /// Since when the job of it under way has made no progress, where it has made none for the stall span.
  #[serde(default)]
  pub job_stalled: Option<JobStalled>,
  /// The check the job of it under way keeps running again over checkouts nobody changed, where one is marked.
  #[serde(default)]
  pub job_looping: Option<JobLooping>,
  /// The caller holding the item, as the job service names it.
  pub held_by: Option<String>,
  /// epoch milliseconds: the moment the state was reached where agency reads one — an ended item's end, a hold's
  /// moment — else the moment the item last moved.
  pub at: Option<i64>,
}

/// GoalWait: the goal a merged commit's deployment waits for, and the items of it that still have work to do on
/// that repository.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct GoalWait {
  /// The goal's id, as the job service names it.
  pub goal: String,
  pub title: String,
  pub repository: String,
  /// The numbers of the items waited for.
  pub items: Vec<i64>,
}

/// Wait: what an item waits on, as the item itself carries it. `named` is the thing a `wait` answer named, or where
/// none stands the value of its `merge-after` label while that has not come about, and
/// `reason` the words the orderer or the supervisor left for why it waits; each is null where none was written,
/// and both are the orderer's own words, which agency carries unchanged. `parts` is the same named thing read
/// part by part, in the order it was written — empty where nothing was named. A consumer words the wait of these
/// parts and never reads `named` itself.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Wait {
  pub named: Option<String>,
  pub reason: Option<String>,
  pub parts: Vec<WaitPart>,
}

/// WaitPart: one part of what an item was set to wait on, as it was written. `kind` is the form its words are
/// written in — `item-end`, `item-deploy`, `seat`, `moment`, `item-merge` (the item's
/// change merged), `merge-release` (the supervisor lifting the label), or `unknown` for words naming nothing agency can
/// tell whether has come — and the value of that form stands under the key it names: `item` for an item's number,
/// `seat` for a seat's name, `at` for a moment in epoch milliseconds. `raw` is the part as the label holds it.
/// `come` says whether that thing has come by the moment the read was made; it is null where the read could not
/// tell, where the form is unknown, or where the seat whose own ask wrote the wait could not be read
/// (docs/api.md, 「item states」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaitPart {
  pub kind: String,
  pub item: Option<i64>,
  pub seat: Option<String>,
  pub at: Option<i64>,
  pub raw: String,
  pub come: Option<bool>,
}

/// JobWaiting: what a job under way waits on, as one kind and its facts (docs/api.md,
/// 「assignments and jobs」, 「item states」). `for` is the kind: `background-work`, `command`, `answer`, `seat`,
/// `road`, `card`, `supply`, `checkout`, `room` or `review`. `since` is the epoch milliseconds the wait began; a live job
/// that is not on the model answers one for every kind. The kind's own value stands under the key that names the thing it names and under no
/// other: `seat` for the agent or role behind a seat, beside `place`, the queue whose seat of a role is waited for, `checkout` for the repository, `service` for the card
/// service, `check` and `orderer` for a report before its orderer and `owes` for the send a review owes of its
/// own (`close` or `live`). `resting` tells a round resting on its own background work (`true`) from a send holding its commands
/// open (`false`), and `waits` names each thing it stands on. `reason` is the code of why a `seat` wait of a stage
/// stands, null on every other kind and where none is read. `said` is the words that go with it: the supervisor's
/// own for `seat-wait`, for a `room` wait the refusal with its figures, and for a `review` wait whose close a merge
/// wait holds, what that wait is for; null otherwise.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobWaiting {
  #[serde(rename = "for")]
  pub kind: String,
  /// epoch milliseconds.
  pub since: Option<i64>,
  pub resting: Option<bool>,
  pub seat: Option<String>,
  #[serde(default)]
  pub place: Option<String>,
  pub checkout: Option<String>,
  pub service: Option<String>,
  #[serde(default)]
  pub reason: Option<String>,
  #[serde(default)]
  pub said: Option<String>,
  pub question: Option<i64>,
  pub parked: Option<bool>,
  #[serde(default)]
  pub check: Option<String>,
  #[serde(default)]
  pub orderer: Option<String>,
  #[serde(default)]
  pub owes: Option<String>,
  pub waits: Vec<JobWait>,
}

/// JobStalled: a job whose send has made no progress for the stall span while it still works. `since` is the epoch
/// milliseconds the progress stopped; the mark clears once the send moves or ends (docs/api.md, 「assignments and
/// jobs」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobStalled {
  /// epoch milliseconds.
  pub since: i64,
}

/// JobLooping: a job whose send holds its seat over one check failing again while no checkout it holds changed
/// (docs/agent-control.md, 「A check run again over a checkout that did not change」). `command` is the check's
/// command line before its first pipe, `runs` how many failed runs of it stand together, `failed` the cases the
/// last of them counted failed (null where its runner counts none), `since` when the first of them began and
/// `changed_at` when a checkout last changed, both in epoch milliseconds. The mark clears once a checkout changes,
/// the check passes or the send ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobLooping {
  pub command: String,
  pub runs: i64,
  pub failed: Option<i64>,
  /// epoch milliseconds.
  pub since: i64,
  /// epoch milliseconds.
  pub changed_at: i64,
}

/// JobWait: one thing a job under way stands on, as the record of the program that made it says: its `id` and
/// `kind` (a shell, a subagent, or whatever else the program named it), the `description` its program gave it,
/// the `command` it runs, its own `since`, and, where the run says them, how far it has come (`passed`,
/// `failed`) and when its log last grew (`last_wrote_at`). A runner that prints no counts is no run with nothing
/// failing, so the counts stay null.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobWait {
  pub id: Option<String>,
  pub kind: String,
  pub description: Option<String>,
  pub command: Option<String>,
  /// epoch milliseconds.
  pub since: i64,
  /// epoch milliseconds.
  pub last_wrote_at: Option<i64>,
  pub passed: Option<i64>,
  pub failed: Option<i64>,
}

/// WaitingCommit: one commit of an item's change that is not live yet, and the repository it waits for; none where
/// the record names no repository and the item is assigned to none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WaitingCommit {
  pub repository: Option<String>,
  pub commit: String,
}

/// JobReviewAsk: a supervisor's move on a job's report under review; the agent is the one its harness plugin was
/// started for (docs/job-review.md, 「What the orderer may do」).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobReviewAsk {
  pub agent_name: String,
  pub job_id: i64,
  /// `ask`, `correct`, `reject`, `pass` or `escalate`.
  pub action: String,
  /// The words the action hands on; required for every action but `pass`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  /// For `pass` only: the worker's report written again in the language the brief names, where its wording needed
  /// mending. It stands beside the worker's own words, which are never overwritten, and is what a person is shown.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub report: Option<String>,
}

/// ReviewJob: a move on a job's report under review as the supervisor asks it, everything but the agent its
/// plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewJob {
  /// The job under review, as its review instruction names it.
  pub job_id: i64,
  /// `ask` puts a question to the worker on the check due; `correct` hands the job the exact sentences of the
  /// product to put in word for word, a correction and no sending back; `reject` sends the work back with why and
  /// what is to be done; `pass` passes the check due; `escalate` puts the work to the owner, refused until the work
  /// was sent back as often as the review's ceiling.
  pub action: String,
  /// The question, the sentences to be put in, the reason and the rework, what the check found, or what the owner
  /// is asked and why.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub text: Option<String>,
  /// For `pass` only: the worker's report written again in the language the brief names, which is what a person is
  /// then shown. The worker's own words stand on, unoverwritten.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub report: Option<String>,
}

/// OverrunCloseAsk: what a supervisor found of an overrun it was warned of and what it did; the agent is the one its
/// harness plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OverrunCloseAsk {
  pub agent_name: String,
  pub overrun_id: i64,
  /// What was checked and found.
  pub found: String,
  /// Why the time went.
  pub cause: String,
  /// `optimised`, `fixed`, `told-job`, `filed` or `left`.
  pub done: String,
  /// The records, times and counts the finding rests on.
  pub evidence: String,
  /// The item that mends it, for `filed`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fix_item: Option<i64>,
  /// For `filed` only: the cause is another than that of the fix already open for this kind and repository.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub separate: bool,
}

/// CloseOverrun: an overrun to close as the supervisor asks it, everything but the agent its plugin was started
/// for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct CloseOverrun {
  /// The overrun, by the number its warning names.
  pub overrun_id: i64,
  /// What was checked and found in the records.
  pub found: String,
  /// Why the time went.
  pub cause: String,
  /// `optimised`, `fixed`, `told-job` where the running job was told what to mend, `filed` where an item mends
  /// it, or `left` where the time is what the work costs.
  pub done: String,
  /// The records, times and counts the finding rests on.
  pub evidence: String,
  /// The item that mends it, for `filed`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub fix_item: Option<i64>,
  /// For `filed` only: the cause is another than that of the fix already open for this kind and repository.
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub separate: bool,
}

/// OverrunClosed: an overrun as its closing left it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct OverrunClosed {
  pub overrun_id: i64,
  pub done: String,
  pub fix_item: Option<i64>,
  /// epoch milliseconds
  pub closed_at: i64,
}

/// JobMoveAsk: the seat of one stage of a running job changed as a supervisor asks, the job named by its id or by
/// its item; the agent is the one its harness plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobMoveAsk {
  pub agent_name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  /// The stage's key in the job's plan; left out, the stage under way.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stage: Option<String>,
  /// The agent the stage runs on from now, a key or a label of an agent of the stage's role.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  /// The model the stage runs on from now, where it names no agent.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
}

/// MoveJob: a stage's seat to change as the supervisor asks it, everything but the agent its plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct MoveJob {
  /// The job, where the move names it by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  /// The item whose starting, running or reviewing job is moved, where the move names it by its item.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  /// The stage's key in the job's plan (`investigation`, `implementation` or `verification`); left out, the stage
  /// under way. The key of a stage the job has passed is refused.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub stage: Option<String>,
  /// The agent the stage runs on from now, a key or a label of an agent of the stage's role. Name this or `model`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub agent: Option<String>,
  /// The model the stage runs on from now, on a free agent of the stage's role. Name this or `agent`.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub model: Option<String>,
}

/// JobMoved: what a job's stage names for its seat after a move, and what it named before.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobMoved {
  pub job_id: i64,
  pub item_id: i64,
  /// The stage's key.
  pub stage: String,
  /// The role the stage runs as.
  pub role: String,
  /// The agent the stage now names; none where it names a model.
  pub agent: Option<String>,
  /// The model the stage now names; none where it names an agent.
  pub model: Option<String>,
  /// The agent the stage named before; none where it named a model or nothing.
  pub previous_agent: Option<String>,
  /// The model the stage named before; none where it named an agent or nothing.
  pub previous_model: Option<String>,
  /// Whether the stage is the one under way, whose send at work is cut at once so the stage goes on at the new
  /// seat.
  pub under_way: bool,
  /// What the send at work does: `graceful-resume` where a send was cut at once and the stage goes on at the new
  /// seat from the words the send went out with; left out where no send carries the job, whose next send goes out
  /// on the new seat.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub running_work: Option<String>,
}

/// WorkCheck: one check run when a coder says the work is done (docs/job-review.md, 「The worker's word that the work
/// is done」): a shell command run in a checkout, which passes on exit code 0, and the words handed back to the coder
/// where it fails.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkCheck {
  /// The key that never changes.
  pub name: String,
  pub label: String,
  pub command: String,
  /// The words handed back, with `{repository}`, `{path}`, `{commit}` and `{output}` filled in.
  pub words: String,
  /// The repositories it is for; none is every one.
  pub repositories: Vec<String>,
  /// Whether it runs once a job rather than once for every changed repository.
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: i64,
  /// Epoch milliseconds.
  pub updated_at: i64,
}

/// WorkCheckCreate: a check to add.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkCheckCreate {
  pub name: String,
  pub label: String,
  pub command: String,
  pub words: String,
  #[serde(default)]
  pub repositories: Vec<String>,
  #[serde(default)]
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: i64,
}

/// WorkCheckChange: a check's new content, written over the whole of it; its name stays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct WorkCheckChange {
  pub label: String,
  pub command: String,
  pub words: String,
  #[serde(default)]
  pub repositories: Vec<String>,
  #[serde(default)]
  pub once: bool,
  pub enabled: bool,
  pub timeout_seconds: i64,
}

/// WorkCheckList: the checks that stand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkCheckList {
  pub checks: Vec<WorkCheck>,
}

/// JobStopAsk: a job a supervisor stops, by its id or by its item; the agent is the one its harness plugin was
/// started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobStopAsk {
  pub agent_name: String,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  pub reason: String,
}

/// StopJob: a job to stop as the supervisor asks it, everything but the agent its plugin was started for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct StopJob {
  /// The job, where the stop names it by its id.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub job_id: Option<i64>,
  /// The item whose starting or running job is stopped, where the stop names it by its item.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub item_id: Option<i64>,
  /// Why, in a short line: the job's report.
  pub reason: String,
}

/// WorkKeyAssignment: one work key's tier, the tiers it may be assigned, the owner's choices from before the
/// tiers kept for review, and what it resolves to on each provider of the registry's archive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkKeyAssignment {
  pub key: String,
  /// The key in kebab case, the word a screen words it by.
  pub code: String,
  /// The English name its profile gives, none for a key no profile declares.
  pub label: Option<String>,
  pub tier: String,
  pub choices: Vec<String>,
  /// Each `provider`, `previous` and `accepted`.
  pub conflicts: Vec<Value>,
  /// Each `provider`, `selection`, `error` (one short clause), `detail` (the whole of why) and `errorCode`.
  pub effective: Vec<Value>,
}

/// WorkKeyAssignmentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkKeyAssignmentPage {
  pub items: Vec<WorkKeyAssignment>,
  pub more: bool,
}

/// WorkKey:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkKey {
  pub key: String,
  pub provider: String,
  pub model: String,
  pub thinking: Option<bool>,
  pub effort: Option<String>,
  pub answer_tokens: Option<i64>,
  pub cap_ms: i64,
  pub run_mode: String,
}

/// One reason the queue's minute pass kept: why a waiting item or a free agent does not start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueReason {
  /// `item:<number>` or `agent:<name>`.
  pub subject: String,
  /// `item`, `agent` for a free agent that is not idle, or `idle` for an idle agent.
  pub kind: String,
  /// Why it is, as one word a screen has fixed words for: `supervisor-answer`, `seat-wait`,
  /// `server-concurrency`, `no-seat-of-place` and the rest.
  pub code: String,
  pub reason: String,
  /// `system`, or `orderer` for the item's `waiting-why` label.
  pub source: String,
  /// Since when the same reason holds, in epoch milliseconds.
  pub since: i64,
}

/// The queue as the last minute pass read it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct QueueStanding {
  /// When the last pass read it, in epoch milliseconds; null before any pass.
  pub read_at: Option<i64>,
  pub reasons: Vec<QueueReason>,
}

/// LaunchRoom:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LaunchRoom {
  pub held: bool,
  pub reasons: Vec<Value>,
  pub job_count: i64,
  pub browser_job_count: i64,
}

/// Assignment: A worker held for one item for the harness that asked. held until POST /jobs uses it; running while its job runs; released when the harness lets it go or the job ends. No clock ends a hold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
  pub id: i64,
  pub item_id: i64,
  pub holder_name: String,
  pub worker_name: String,
  /// The repository the checkout `workerName` names is of, none for a checkout no repository holds any longer.
  #[serde(default)]
  pub repository_name: Option<String>,
  /// The role the item's job runs as.
  #[serde(default)]
  pub role_name: Option<String>,
  pub state: AssignmentState,
  /// epoch milliseconds
  pub created_at: i64,
  /// epoch milliseconds
  pub changed_at: i64,
}

/// AssignmentPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentPage {
  pub items: Vec<Assignment>,
  pub more: bool,
}

/// JobItem: the item as the harness read it from the job service: its name, what its work is to reach and the
/// stage of the plan it stands on, with the labels, the room and the repository a launch reads. Of the words an
/// item holds of itself the goal opens every stage; its background and conversation are read from the job service
/// for the investigation alone, and the rewrites a further instruction left behind reach no launch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobItem {
  pub title: String,
  /// What the work is to reach: the item's goal, or the one text of an item raised before a goal was one of its
  /// fields.
  pub goal: String,
  /// the caller's own metadata
  pub labels: BTreeMap<String, String>,
  /// The room the item was filed from, where it names one: the room a job's end is told in.
  #[serde(default)]
  pub scope: Option<String>,
  /// The repository the item goes to, where it names one: an assignment naming no assignee takes a checkout
  /// of this repository alone.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  /// The item's small-model instruction, where it carries one.
  #[serde(default)]
  pub instruction: Option<JobInstruction>,
}

/// JobInstruction: the whole of a small-model instruction: the checkout the change is made in, the
/// canonical documents it answers to, the sentences it must make or keep true and the commands whose
/// passing says it is done; every one present and none empty.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobInstruction {
  pub repository: String,
  pub documents: Vec<String>,
  pub sentences: Vec<String>,
  pub checks: Vec<String>,
}

/// Job: itemId and leaseId are the harness's references, kept as given: the harness renews the lease, and reports and closes the item in the job service from report and outcome.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Job {
  pub id: i64,
  pub item_id: i64,
  pub lease_id: i64,
  pub holder_name: String,
  pub assignment_id: i64,
  pub worker_name: String,
  /// The repository the checkout `workerName` names is of, none for a checkout no repository holds any longer.
  #[serde(default)]
  pub repository_name: Option<String>,
  /// The role the job runs as.
  #[serde(default)]
  pub role_name: Option<String>,
  /// The agent that does the job's work, the one its item's `agent` label named; none for a job launched before
  /// items named one. Its log's lines stand under this name.
  #[serde(default)]
  pub agent_name: Option<String>,
  pub session_id: Option<String>,
  pub run_id: Option<i64>,
  pub run_name: Option<String>,
  pub state: JobState,
  pub outcome: Option<String>,
  pub report: Option<String>,
  /// What the job's sends spent, the kinds `usage` reports, together; 0 until one ends or where its
  /// road reported no figures.
  pub token_count: i64,
  /// What the job's send spent, apart; none until it ends or where its road reported no figures.
  #[serde(default)]
  pub usage: Option<RunUsage>,
  /// The small-model instruction the job carries, where it carries one.
  #[serde(default)]
  pub instruction: Option<JobInstruction>,
  /// Every road the job's sends went out on, in order, each with why the road before it was left.
  #[serde(default)]
  pub roads: Vec<JobRoad>,
  /// Why the job waits, where no provider of its order can answer now; none whenever a send is out. Its words are
  /// the job's own sentence, for its log and its notices: what a consumer words a wait from is `jobWaiting`.
  #[serde(default)]
  pub held_for: Option<String>,
  /// What the job waits on, as one kind and its facts; none where it waits on nothing, or where the answer holds
  /// no facts of the wait (docs/api.md, 「assignments and jobs」).
  #[serde(default)]
  pub job_waiting: Option<JobWaiting>,
  /// Since when its send has made no progress, where it has made none for the stall span while it still works
  /// (docs/api.md, 「assignments and jobs」).
  #[serde(default)]
  pub job_stalled: Option<JobStalled>,
  /// The check it keeps running again over checkouts nobody changed, where one is marked.
  #[serde(default)]
  pub job_looping: Option<JobLooping>,
  /// Why its send last ended short, as a code: the engine's error kind (`rate_limit`, `overloaded`, ...), or
  /// `loop` for a job stopped for its loop; none where its sends ended as they should.
  #[serde(default)]
  pub end_cause: Option<String>,
  /// The files its sends named as made for whoever asked for the work, each content once.
  #[serde(default)]
  pub results: Vec<JobResult>,
  /// The job this one took up again from the stage it stood at; none for a job launched from its
  /// first stage.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub resumed_from: Option<i64>,
  /// What chose its provider and model; none for a job launched before it was kept.
  #[serde(default)]
  pub chosen_by: Option<JobChoice>,
  /// Where its review stands (docs/job-review.md).
  pub review: JobReview,
  /// epoch milliseconds
  pub started_at: i64,
  /// epoch milliseconds
  pub ended_at: Option<i64>,
}

/// JobStageSeat: one stage of a job's plan, as the plan's order answers it: what its send runs as, and what it
/// took as its seat once its send opened (docs/job-review.md, 「Stages」).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobStageSeat {
  /// The kind of stage it is: `investigation`, `implementation` or `verification`.
  pub key: String,
  /// The role it runs as: the one its seat names, else the one the plan's stage names.
  pub role: Option<String>,
  /// The agent its send went out on; none until its send settled a seat.
  pub agent: Option<String>,
  /// The provider of the road its sends went out on; none until its send settled a seat.
  pub provider: Option<String>,
  /// The model its sends went out on; none until its send settled a seat.
  pub model: Option<String>,
  /// Whether its send has settled a seat. False for a stage the job has not reached.
  pub taken: bool,
  /// The part it works, where the investigation divided the work; none otherwise.
  pub part: Option<String>,
  /// Its part's place among the parts, counted from 1; none where it works no part.
  pub part_index: Option<i64>,
  /// How many parts the work was divided into; none where it was divided into none.
  pub parts: Option<i64>,
}

/// JobReview: where a job's review stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobReview {
  /// The steps the job runs in order, empty for a job of one stage.
  pub stages: Vec<String>,
  /// Every stage of the plan in its order, each with the role it runs as and the seat its send took; empty for
  /// a job of one stage, which runs no plan of stages (docs/job-review.md, 「Stages」).
  #[serde(default)]
  pub stage_seats: Vec<JobStageSeat>,
  /// The stage under way counted from 1, or none for the final report.
  pub stage: Option<i64>,
  pub round: i64,
  /// The check due now, kept while a question of it is out; none while a work send runs.
  pub check: Option<String>,
  pub rejections: i64,
  /// The owner's question while the work waits on it.
  pub question: Option<i64>,
  /// Whether the job gave its checkout up while that question waited.
  pub parked: bool,
}

/// JobReviewed: where a job stands after its orderer's move, as `POST /job-reviews` answers it: nothing of its
/// report, its steps or its spend, which the review's instruction told or a read of the job answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobReviewed {
  pub id: i64,
  pub item_id: i64,
  pub state: JobState,
  /// Where its review stands now.
  pub review: ReviewPosition,
}

/// ReviewPosition: where a job's review stands, without its steps.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReviewPosition {
  /// The stage under way counted from 1, or none for the final report.
  pub stage: Option<i64>,
  /// How many stages the job runs in, 1 for a job of one stage.
  pub stages: i64,
  pub round: i64,
  /// The check due now, kept while a question of it is out; none while a work send runs.
  pub check: Option<String>,
  pub rejections: i64,
  /// The owner's question while the work waits on it.
  pub question: Option<i64>,
}

/// JobRoad: one road a job's send went out on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobRoad {
  pub provider: String,
  pub model: String,
  /// The login it went out on, where its provider holds logins.
  pub account: Option<String>,
  /// epoch milliseconds
  pub at: i64,
  /// Why the road before it was left; none on the first.
  pub reason: Option<String>,
}

/// JobPage:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobPage {
  pub items: Vec<Job>,
  pub more: bool,
}

/// JobPrompt:
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobPrompt {
  pub job_id: i64,
  pub text: String,
  pub english: Option<String>,
}

/// The body that asks for a worker to be assigned to an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignWorker {
  pub item_id: i64,
  pub holder_name: String,
  pub item: JobItem,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub assignee_name: Option<String>,
  /// The role the item's job runs as, a role the store holds; `worker` where it names none.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub role_name: Option<String>,
}

/// The body that asks for a checkout of another repository lent to a running job, which names the job by the run
/// it works in.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct BorrowAsk {
  pub run_name: String,
  pub repository_name: String,
  /// wait for a checkout to come free rather than be refused for none
  #[serde(default, skip_serializing_if = "std::ops::Not::not")]
  pub wait: bool,
}

/// A checkout lent to a job: the checkout's name, where it stands, and the assignment held in the job's name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct Borrowing {
  pub worker_name: String,
  pub cwd: String,
  pub assignment_id: i64,
}

/// The body that says, from a running job, that the step its send works is done: the job named by the run it works
/// in, the checks owed once the change is live, and the parts an investigation divided its work into.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkDoneAsk {
  pub run_name: String,
  /// checks owed once the change is live, each in a sentence
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub live_checks: Vec<String>,
  /// the parts an investigation divides its work into, each in a sentence; two or more split the work
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub parts: Vec<String>,
  /// the repository each part is meant for, in the order of `parts`; empty where the parts name none
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub part_repositories: Vec<String>,
  /// the word, at any stage, that work is left which only the supervisor can unblock: what blocks it and the
  /// answer needed; the question goes to the supervisor and the job waits for the answer
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub blocked: Option<String>,
  /// the number, counted from 1, of the part this send carried out, where its work was handed one part of several
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub did_part: Option<i64>,
  /// the code files an investigation's steps change
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub changes: Vec<PlannedChange>,
  /// the files this send made for whoever asked for the work
  #[serde(default, skip_serializing_if = "Vec::is_empty")]
  pub results: Vec<ResultFile>,
}

/// The word that a job's work is done, as it was kept: the job, where each checkout it holds stood, the checks
/// owed once the change is live, and the parts the investigation named.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkDone {
  pub job_id: i64,
  /// each checkout's repository and the commit it stood at
  pub heads: BTreeMap<String, String>,
  pub live_checks: Vec<String>,
  #[serde(default)]
  pub parts: Vec<String>,
  /// what blocks the work and the answer needed, where the send said only the supervisor can unblock it
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub blocked: Option<String>,
  /// the result files this word named
  #[serde(default)]
  pub results: Vec<JobResult>,
  /// the files an investigation's word named as its steps' changes, empty where it named none; absent for a word of
  /// any other stage
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub changes: Option<Vec<PlannedChange>>,
}

/// One file a job's steps will change: its repository, and its path from that repository's root.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct PlannedChange {
  pub repository: String,
  pub path: String,
}

/// A file a job left for whoever asked for the work, by what it holds: its name and its SHA-256 in lowercase hex.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobResult {
  pub name: String,
  pub sha256: String,
}

/// One result file as a word that work is done names it: where it stands on the job's machine, and what it holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResultFile {
  pub path: String,
  pub name: String,
  pub sha256: String,
}

/// The body that releases an assignment the harness will not run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseWorker {
  pub assignment_id: i64,
}

/// The body that releases an assignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<AssignmentState>,
}

/// The body that hands an item and its lease over to be run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct RunJob {
  pub assignment_id: i64,
  pub item_id: i64,
  pub lease_id: i64,
  pub holder_name: String,
  pub item: JobItem,
  /// The job's small-model instruction, over any its item carries.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub instruction: Option<JobInstruction>,
  /// True to take up again the item's job that stopped or failed past its first stage, from that stage, or that is
  /// past its verification without its close, from the verification.
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub resume: Option<bool>,
}

/// The body that ends or stops a job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobChange {
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub state: Option<JobEnd>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub outcome: Option<String>,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub report: Option<String>,
}

/// Whether the job pipeline carries a send of a job now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobCarried {
  pub carried: bool,
}

/// One ask of a job pipeline's hook point, as agency posts it to the address registered there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobHookAsk {
  pub point: String,
  pub ask: Value,
}

/// What the pipeline answers an ask of its hook point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct JobHookAnswered {
  pub answer: Value,
}

/// The body that tells the launcher what holds launches.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct LaunchHeldAsk {
  pub held: bool,
  #[serde(default, skip_serializing_if = "Option::is_none")]
  pub reasons: Option<Vec<String>>,
}

/// WorkspaceJob: one job of an item, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub struct WorkspaceJob {
  pub id: i64,
  pub state: String,
  pub worker_name: String,
  /// Whether it is under review at the last stage of its plan, which a pass hands to its close.
  pub last_stage: bool,
}
