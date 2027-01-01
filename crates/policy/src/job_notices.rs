//! What an item's orderer and the owner are told of a change in the queue (docs/agent-control.md, 「An item's
//! change is told to its orderer」).

use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobNotices {
  /// How many items up the chain an item was raised from are read to find its orderer.
  pub orderer_depth: usize,
  /// The tag of a kind where it differs from the kind's first word.
  pub tags: Tags,
  /// Why a waiting item does not start and why an agent cannot be used now, as the queue's standing keeps them
  /// (docs/agent-control.md, 「The queue's standing」).
  pub reasons: Reasons,
  /// The word a launch notice names where the item goes to any free checkout.
  pub any_worker: String,
  /// An open item in a queue that gives no lease: `{item}` and `{queue}`.
  pub paused_order: String,
  /// An open item whose assignee no checkout is of: `{item}` and `{assignee}`.
  pub unlaunchable_order: String,
  /// An item whose `agent` label no launch takes: `{item}`, `{label}` and `{why}`.
  pub agent_order: String,
  /// An item whose `role` label names no role agency holds: `{item}`, `{label}` and `{roles}`.
  pub role_order: String,
  /// An open item whose model no agent its launch may take runs: `{item}`, `{model}`, `{role}` and `{agents}`.
  pub no_candidate_order: String,
  /// An item moved while its job runs: `{item}`, `{state}`, `{merged}`, `{job}` and `{worker}`.
  pub moved_order: String,
  /// An item closed by somebody else: `{item}`.
  pub closed_order: String,
  /// An item opened by somebody else: `{item}` and `{verb}`, `opened_from_draft` or `opened_other`.
  pub opened_order: String,
  /// What `{verb}` says of an item opened from a draft.
  pub opened_from_draft: String,
  /// What `{verb}` says of an item opened from any other state.
  pub opened_other: String,
  /// An item's lease taken by somebody else: `{item}` and `{by}`.
  pub lease_taken_order: String,
  /// An item's lease given back by somebody else: `{item}` and `{by}`.
  pub lease_given_order: String,
  /// An item's lease run out: `{item}`.
  pub lease_expired_order: String,
  /// An item whose paused queue gives leases again: `{item}` and `{queue}`.
  pub resumed_order: String,
  /// Two items whose branches git cannot merge: `{item}`, `{other}`, `{repository}` and `{files}`.
  pub overlap_order: String,
  /// An item whose branch git cannot merge into main: `{item}`, `{repository}` and `{files}`.
  pub main_clash_order: String,
  /// A registration's change: `{name}`, `{was}`, `{now}` and `{agents}`.
  pub model_state_order: String,
  /// A node's link change: `{name}`, `{was}`, `{now}` and `{agents}`.
  pub node_link_order: String,
  /// What `{agents}` reads where none is named.
  pub none_named: String,
  /// The words a node's link is said in, heard and lost.
  pub link_heard: String,
  pub link_lost: String,
  /// The machine short of room: `{reasons}`.
  pub machine_held_order: String,
  /// The machine's room returned.
  pub machine_returned_order: String,
  /// A session's temporary folder past the size named: `{path}`, `{size}`, `{runs}` and `{stood}`.
  pub session_temp_large_order: String,
  /// What `{stood}` says of a folder the pass removed.
  pub session_temp_removed: String,
  /// What `{stood}` says of a folder that stays: `{why}`.
  pub session_temp_kept: String,
  /// What `{runs}` reads where no run is on record.
  pub session_temp_no_run: String,
  /// The folder's path where it stands on a node.
  pub session_temp_on_node: String,
  /// A support checkout the idle pass cannot take away: `{checkout}`, `{path}`, `{base}` and `{why}`.
  pub support_cleanup_failed_order: String,
  /// A folder at a support checkout's path that is no worktree of its base: `{checkout}`, `{path}`, `{base}` and
  /// `{why}`.
  pub support_cleanup_not_worktree_order: String,
  /// A held item whose every moment its hold waits for has ended: `{item}`, `{reason}` and `{waited}`.
  pub wait_ended_order: String,
  /// One moment a hold waits for, as `{waited}` lists it: `{item}`, `{until}` and `{outcome}`.
  pub waited_moment: String,
  /// The moment a hold waits for, by the job service's `until`: `done` and `live`.
  pub wait_until: std::collections::BTreeMap<String, String>,
  /// How a moment a hold waits for stands, by the job service's `outcome`, `met` or `unreachable`, and
  /// `waiting` for one still to come.
  pub wait_outcome: std::collections::BTreeMap<String, String>,
  /// An item whose closes merged commits that wait for their repositories' batch deployments: `{item}` and
  /// `{merged}`, each waiting commit as `merged_commit` gives it, and `{standing}`, how they stand to deploy.
  pub deploy_order: String,
  /// What `{standing}` says of the repositories that may deploy now: `{repositories}`, in the order they go live.
  pub standing_ready: String,
  /// What `{standing}` says of a repository that waits for its goal: `{repository}`, `{goal}` and `{items}`.
  pub standing_goal_wait: String,
  /// What `{standing}` says of the deploy order that holds: `{orders}`, each as `go_live_order_pair` gives it.
  pub go_live_order: String,
  /// One order, as `{orders}` lists it: `{first}` and `{then}`.
  pub go_live_order_pair: String,
  /// What `{standing}` says where several repositories wait and no order holds.
  pub go_live_no_order: String,
  /// What `{standing}` says of a repository the deploy order bars: `{repository}` and `{why}`.
  pub go_live_barred: String,
  /// The notice of an item whose deploy order cannot be kept: `{item}`, `{named}` and `{why}`.
  pub go_live_wait_order: String,
  /// A reason: orders make a circle: `{repositories}` and `{items}`.
  pub go_live_ring: String,
  /// A reason: a part of the label is no order: `{part}`.
  pub go_live_unreadable: String,
  /// A reason: the repository to go first is not live: `{first}`, `{then}` and `{item}`.
  pub go_live_unmet: String,
  /// The line of a job's end carrying the merge: `{done}`, the end's own line, `{merged}` and `{standing}`.
  pub done_merged: String,
  /// How long a commit's notice is held while a job is at work on its item, in seconds.
  pub deploy_hold_seconds: u64,
  /// A deployment that ended without going live: `{repository}`, `{commit}`, `{stage}`, `{reason}` and
  /// `{items}`.
  pub deploy_failed_order: String,
  /// One waiting item a deployment carries, as `{items}` lists it: `{item}`.
  pub deploy_failed_item: String,
  /// What `{items}` reads where the deployment carries no waiting item of the room.
  pub deploy_failed_no_items: String,
  /// The outcome a run cut off with none written is told as.
  pub deploy_cut_off: String,
  /// What `{stage}` reads where the run entered no stage.
  pub deploy_no_stage: String,
  /// What `{reason}` reads where the run gave none.
  pub deploy_no_reason: String,
  /// How often the deploy roots' progress records are read, in seconds.
  pub deploy_read_seconds: u64,
  /// One waiting commit, as `{merged}` lists it: `{commit}` and `{repository}`.
  pub merged_commit: String,
  /// How many minutes pass between two flushes of the deploy queue, unless the owner's own settings row names
  /// another.
  pub deploy_flush_minutes: i64,
  /// How often the clock is read for the deploy queue's flush, in seconds.
  pub deploy_flush_read_seconds: u64,
  /// The reason a flushed deployment is made with: `{items}`.
  pub deploy_flush_why: String,
  /// One item whose commit waits, as `{items}` lists it: `{item}`.
  pub deploy_flush_item: String,
  /// A deployment that went live: `{repository}`, `{commit}` and `{items}`.
  pub deploy_live_order: String,
  /// A deployment that laid nothing down, the commit live already containing its own: the same marks and
  /// `{live}`, the commit live.
  pub deploy_unchanged_order: String,
  /// What a notice of an item's job adds where the orderer keeps memories about the item: `{item}` and
  /// `{memories}`, each as `after_work_memory` gives it.
  pub after_work_order: String,
  /// One memory, as `{memories}` lists it: `{id}` and `{text}`.
  pub after_work_memory: String,
  /// What a notice adds where the orderer's brain could not be read for the item: `{item}`.
  pub after_work_unread: String,
  /// Commits waiting for a repository no deployment of this machine puts live: `{repository}`, `{why}` and
  /// `{items}`, each as `deploy_stalled_item` gives it.
  pub deploy_undeployable_order: String,
  /// How many minutes a commit may wait for its repository's batch deployment before it is told as waiting too
  /// long.
  pub deploy_stale_minutes: i64,
  /// Commits waiting too long: `{repository}`, `{why}`, `{hours}` and `{items}`, each as `deploy_stalled_item`
  /// gives it.
  pub deploy_stale_order: String,
  /// One waiting item, as a stalled notice lists it: `{item}` and `{commit}`.
  pub deploy_stalled_item: String,
  /// Why a waiting commit is not going live: agency holds no checkout of its repository here.
  pub deploy_why_no_checkout: String,
  /// Its repository's declaration places no deployment: `{said}`, the testbed's refusal.
  pub deploy_why_no_root: String,
  /// Its repository's main could not be read: `{said}`.
  pub deploy_why_main_unread: String,
  /// Its repository's last run failed at main's commit: `{commit}`, `{unit}`, `{outcome}` and `{reason}`.
  pub deploy_why_failed_at: String,
  /// The testbed refused the deployment the flush asked: `{said}`.
  pub deploy_why_refused: String,
  /// The flush asks its deployment, and none has put the commit live yet.
  pub deploy_why_asked: String,
  /// A run's question put to the orderer: `{question}` and `{item}`.
  pub question_order: String,
  /// A job waiting for a road or a slot: `{item}` and `{why}`.
  pub waiting_order: String,
  /// How long after it was last told a job still waiting is told again, in seconds.
  pub wait_retell_seconds: i64,
  /// The longest gap between two tellings of a wait, in seconds.
  pub wait_retell_cap_seconds: i64,
  /// How long a job waits before the owner is told of it as well, in seconds.
  pub wait_raise_seconds: i64,
  /// A wait told again: `{item}`, `{minutes}` and `{why}`.
  pub waiting_again_order: String,
  /// A wait raised to the owner: the same marks.
  pub waiting_long_order: String,
  /// A review standing with no send running, told again: `{job}`, `{item}`, `{minutes}` and `{why}`.
  pub review_waiting_order: String,
  /// A review raised to the owner: the same marks.
  pub review_waiting_long_order: String,
  /// A review that waited past its park span and gave its checkout up: the same marks.
  pub review_held_order: String,
  /// What `{why}` says where the review owes its close send.
  pub review_why_close: String,
  /// What `{why}` says where the stage on the live system is owed its send.
  pub review_why_live: String,
  /// What `{why}` says where the check its orderer owes came due.
  pub review_why_check: String,
  /// What `{why}` says where no send of the review stands and none is running.
  pub review_why_unsaid: String,
  /// A merge wait that cannot hold its merge: `{item}`, `{named}` and `{why}`, the reasons joined by a semicolon.
  pub merge_wait_order: String,
  /// A reason: the item named does not exist: `{other}`.
  pub merge_wait_gone: String,
  /// A reason: the item named was dropped: `{other}`.
  pub merge_wait_dropped: String,
  /// A reason: the item named ended with nothing merged: `{other}`.
  pub merge_wait_unmerged: String,
  /// A reason: items wait for one another: `{items}`, each as `merge_wait_cycle_item` gives it, joined by a comma.
  pub merge_wait_cycle: String,
  /// One item of a cycle: `{item}`.
  pub merge_wait_cycle_item: String,
  /// A reason: a part of the label is no condition: `{part}`.
  pub merge_wait_unreadable: String,
  /// A reason: the label came after the merge was permitted.
  pub merge_wait_late: String,
  /// What a held job says it waits for where a part names an item: `{item}`.
  pub merge_wait_item: String,
  /// What a held job says it waits for where a part is `release`.
  pub merge_wait_release: String,
  /// Work sent back out of its merge wait passed again and only its held merge is left: `{item}` and `{waits}`.
  pub merge_left_order: String,
  /// A job whose first send went out: `{item}`, `{agent}` and `{model}`.
  pub started_order: String,
  /// A job standing `starting` past `starting_seconds`: `{item}`, `{minutes}` and `{why}`.
  pub starting_order: String,
  /// How long a job may stand `starting` before its orderer is told once more, in seconds.
  pub starting_seconds: u64,
  /// What a job standing `starting` waits for where it names nothing.
  pub starting_unsaid: String,
  /// An ended job's item still leased: `{item}` and `{lease}`.
  pub close_order: String,
  /// How long an ended job's item stays leased with no commit waiting for a deployment before it is told, in
  /// seconds.
  pub close_wait_seconds: u64,
  /// A job's send that has made no progress for its stall span: `{item}`, `{minutes}`, `{since}` and
  /// `{waiting}`, what it waits on.
  pub stalled_order: String,
  /// One running call a stalled send waits on: `{tool}`, its tool and command.
  pub stalled_call: String,
  /// What a stalled send waits on where no call runs.
  pub stalled_no_call: String,
  /// One command a resting round waits on: `{tool}`, `{minutes}`, `{log}`, `{grew}` and `{counts}`.
  pub stalled_resting_call: String,
  /// One such command where no log of its own could be read: `{tool}` and `{minutes}`.
  pub stalled_resting_no_log: String,
  /// The counts of a resting command's run, as the stall notice carries them: `{passed}` and `{failed}`.
  pub resting_counts: String,
  /// The notice of a resting job whose background run keeps failing while it goes: `{item}`, `{command}`,
  /// `{minutes}`, `{failed}`, `{passed}` and `{log}`.
  pub failing_order: String,
  /// A job's program resting on a background task's notice that never went into a send of its own, woken with
  /// agency's own words: `{item}`, `{minutes}`, `{owed}` and `{queued}`.
  pub woken_order: String,
  /// The same job's session still silent past the wake: the marks of `woken_order`.
  pub wake_unanswered_order: String,
  /// A person's question past its due time: `{question}` and `{item}`.
  pub question_due_order: String,
  /// A question the supervisor holds whose wait passed once: `{question}`.
  pub question_due_supervisor_order: String,
  /// A question settled on its recommendation once its due time passed: `{question}` and `{answer}`.
  pub question_settled_order: String,
  /// A job that failed in another room, told in the owner's: `{item}` and `{outcome}`.
  pub failed_order: String,
  /// How often agency's sender sends the notices due, in seconds.
  pub send_seconds: u64,
  /// How often a notice held for its delivery has its instruction's state asked, in seconds.
  pub confirm_seconds: u64,
  /// How many times a notice told once that the receiver let go without a send carrying it is told again.
  pub resend_most: i64,
  /// How long a notice is held for its delivery at most, in seconds.
  pub confirm_most_seconds: i64,
  /// The wait after a notice's first failed try, in seconds, doubled after each try that fails after it.
  pub retry_first_seconds: u64,
  /// The longest wait between two tries of a notice, in seconds.
  pub retry_most_seconds: u64,
  /// At how many failed tries a notice the receiver has no room for is told of to the default supervisor.
  pub unplaced_tries: i64,
  /// What the default supervisor is told of such a notice, or one refused: `{notice}`, `{agent}` and `{why}`.
  pub undelivered_order: String,
  /// How long a standing notice waits after it was last told before it is told again, in seconds.
  pub retell_seconds: u64,
  /// How long one try waits for the receiver's answer, in seconds; a notice is held to one sender for twice it.
  pub answer_seconds: u64,
  /// How long after a job's end, a check of its review coming due or its wait beginning, the sender waits before
  /// it owes a notice of it not yet owed itself, in seconds.
  pub owe_grace_seconds: u64,
  /// The watch on memory recall: how often it reads, how long it waits for the brain's answer, how many cut
  /// step recalls of one pass make the state `cut`, and what its notice says.
  pub recall_watch_seconds: u64,
  pub recall_answer_seconds: u64,
  pub recall_cut_lines: usize,
  pub recall_order: String,
  pub recall_figures: String,
  pub recall_cuts: String,
}

crate::part!(pub JOB_NOTICES: JobNotices = "job-notices.toml");

/// The tag a kind is told under where it is not the kind's first word.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tags {
  /// The tag of a kind whose tag is not its first word, by event.
  pub publisher: std::collections::BTreeMap<String, String>,
}

/// Why a waiting item does not start and why an agent cannot be used now.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reasons {
  /// Why a waiting item does not start, each with its own marks.
  pub why: WaitingWhy,
  /// Why an agent cannot be used now, each with its own marks.
  pub unusable: Unusable,
}

/// Why an agent cannot be used now (docs/agent-control.md, 「An agent that cannot be used now」).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unusable {
  /// Its home node is not heard: `{node}`.
  pub node_unheard: String,
  /// Its provider is switched off: `{provider}`.
  pub provider_off: String,
  /// A block stands on its road: `{road}`, `{until}` and `{reason}`.
  pub road_blocked: String,
  /// Its registration is gone: `{model}`.
  pub registration_gone: String,
  /// Its registration is switched off: `{model}`.
  pub registration_off: String,
  /// Its registration holds no address and names no card service: `{model}`.
  pub registration_unplaced: String,
  /// Its registration's card service cannot load a card now: `{model}` and `{service}`.
  pub card_held: String,
  /// Its registration's engine stands aside: `{model}` and `{reason}`.
  pub engine_aside: String,
  /// Its registration's most runs are met: `{model}`, `{most}` and `{runs}`.
  pub most_runs: String,
}

/// Why a waiting item does not start, as the queue's standing says it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WaitingWhy {
  /// Its orderer lets it wait, saying why on its `waiting-why` label: `{why}`.
  pub let_wait: String,
  /// Its queue gives no lease: `{queue}`.
  pub paused: String,
  /// No checkout agency holds is of its assignee: `{assignee}`.
  pub unlaunchable: String,
  /// Its `role` label names no role agency holds: `{role}`.
  pub role_unknown: String,
  /// Its `agent` label takes no launch: `{why}`.
  pub agent_refused: String,
  /// No agent of its role switched on runs its model: `{role}` and `{model}`.
  pub no_candidate: String,
  /// No seat of its queue could take it: `{queue}` and `{role}`.
  pub no_seat: String,
  /// The item is no account's, so no seat asks for it.
  pub no_account: String,
  /// The agent a job's send asks for is at another job: `{role}`, `{agent}` and `{item}`.
  pub agent_at_job: String,
  /// No checkout it may go to is free: `{assignee}`.
  pub no_checkout: String,
  /// Every agent that could take it is busy: `{agents}`.
  pub agents_busy: String,
  /// Every agent that could take it cannot be used now: `{agents}`, each as `unusable_named` gives it.
  pub agents_unusable: String,
  /// Every seat that could take it is at rest: `{agents}`.
  pub agents_resting: String,
  /// Every seat that could take it rests for its provider's peak hours: `{agents}`.
  pub agents_peak_resting: String,
  /// Why a free agent resting for peak hours keeps its own reason row: `{until}`.
  pub peak_rest: String,
  /// One agent that cannot be used, as `{agents}` lists it: `{agent}` and `{why}`.
  pub unusable_named: String,
  /// Why a free agent at rest keeps its own reason row.
  pub at_rest: String,
  /// Why a free agent that can be used and is not idle does not take work.
  pub nothing_to_take: String,
  /// Why an idle agent's kept reason says it is idle: `{items}`.
  pub idle_for: String,
  /// Why a free agent keeps a row of its own while a job of its own stands resting: `{job}`,
  /// `{item}` and `{wait}`.
  pub job_resting: String,
  /// What the rest reads of a job a free agent holds: each fills no mark, and the three stand for
  /// the one reading a seat's resting job gives (`docs/agent-control.md`, 「When an agent is idle with a job of
  /// its own resting」).
  pub resting_work: String,
  pub resting_command: String,
  pub resting_marked: String,
  /// An idle agent could take it now: `{agents}`.
  pub could_start: String,
}
