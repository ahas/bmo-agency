import { keptThroughLock, throughLock } from "@agency/archive/archive-lock";
import { NativeExecutions } from "./native-execution";
import { beginExecution, executionCancelled, executionRoot, type ExecutionIdentity } from "./execution-identity";
import { providerSettingsArchive } from "./provider-order";
// A job's send, run where it can be watched and read back out of the record it wrote.
//
// A run that prints its answer and a run that is watched while it works are not the same run, and
// this is where the second one lives. The first is a process on a pipe: it is spawned, its stream
// is read as it arrives, and its last frame says what it answered, what it cost and which session
// it was in. The second holds a terminal instead, so there is no stream and no last frame — and in
// exchange it can be spoken to for as long as it is going, which is the whole point.
//
// What replaces the stream is the transcript the CLI writes for itself. Nothing is scraped off the
// screen: the session is named on the way in, so the record's place is known before the run
// starts, and every figure the result frame used to carry is in it but one. What the run cost comes
// last, on the account line the CLI writes as its process ends, so it is read once the pane is
// closed. The account's own windows are in neither the record nor anywhere else a run like this can
// reach, and are named as absent rather than guessed at.
//
// A send is not one line of that record, and a request is not one line either. A send that uses a
// tool makes a request for the call and another for the answer; a co-worker writes its own lines
// into the same file marked as a side chain; and the CLI writes one response as a line per content
// block — its thinking, its text, its tool call — with the same message id and the whole
// response's usage repeated on every one of them. So a send's cost is every response it added,
// each counted once, and its answer is the text of the last response that was not a side chain's.

import { guardClaudeLaunch, guardPanePrompt } from "./live-claude-guard";
import { registeredRoad } from "./claude-road";
import type { Overtime, OvertimeAnswer } from "./overtime-clock";
import { mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { dataRoot } from "@agency/support/roots";
import { transcriptRecords } from "./transcript-tail";

import { herdrCall, isBlocked } from "./herdr";
import { closePane, openPane, relabelHome, stopInstruction, type AgentHome } from "./herdr-run";
import { agentPlace, beginPlaceRun, endPlaceRun, endsSend, handPlaceRun, pushPlaceRun, readHooks, readRun, residentEnvironment, runVariables, statusAfterSend } from "./agent-place";
import type { ProcessIdentity } from "./agent-host";
import { interruptProgram, placeAlive, programAlive, programDrawn, readRunning, standResident, type ResidentProgram, type RunningProgram } from "./resident-pane";
import { commandDigest } from "./resident";
import declaredRun from "@agency/policy/resident-run.toml";
import doorWords from "@agency/policy/door-words.toml";
import { fillMarks } from "@agency/support/marks";
import { choiceKeys, confirmationKey, confirmationOf, type ConfirmAnswer, type PaneConfirmation } from "./pane-confirm";
import { readClaudeResidentSend, recordsDirIn, residentSendsOwed, statusFigures } from "./claude-code";
import { claudeAccounts } from "./claude-account";
import { claudeConfigFile, trustFolder, type FolderTrust } from "./claude-trust";
import { accountOfLogin, programLogin } from "./program-login";
import type { ClaudeAccount } from "./claude-account";
import type { AgentProviderName, HarnessRun, ResidentInterrupt, RunLine } from "./harness";
import { cliProjectsRoot, transcriptPath } from "./cli-transcripts";

import type { AgentReply } from "./agent-reply";
import type { HerdrAnswer } from "./herdr";
import type { LiveTask, RunWorkflow } from "./finished";
import type { RunLog } from "./runlog";
import { claudeSpendOf } from "./spend";

import type { ClaudeModelUsage, ModelSpend } from "./spend";

// How often the agent is asked what it is doing. A send runs for minutes or hours, so this is
// paced for the watching rather than for the answer.
const pollMs: number = declaredRun.poll_ms;

// How often `enter` is pressed again while a prompt that went in is not yet seen submitted. A
// submitted prompt shows within a second or two, so this paces the presses; it never ends the send.
const submitMs: number = declaredRun.submit_ms;

// The program a standing agent's send goes into: the send's own command where the program has to be
// started for it, and the same command resuming the session for every start after that. Its
// environment is the pane's without the send's own variables, which go into the place instead, so a
// program started for one run is the program every run after it finds (docs/agent-control.md,
// 「The keepalive ping goes into the same program as the sends」). It is compared by the resuming
// form, which is the same for the send that opened the session and for every send that continues it.
export function residentOf(home: AgentHome, send: { cwd: string; command: readonly string[]; env: Record<string, string>; sessionId: string }): { place: string; program: ResidentProgram } {
  const place = agentPlace(home.agent);
  const env = residentEnvironment(send.env, place);
  const restart = resumedCommand(send.command, send.sessionId);
  // A command that opens its session is started again on the resume only once that session's record
  // exists (「A session is resumed only once it exists」).
  const opened = send.command.includes("--session-id") ? transcriptPath(send.cwd, send.sessionId, cliProjectsRoot(recordsDirIn(env))) : null;
  const login = loginFileOf(env);
  const handed = login === null ? {} : { login_file: login };

  return {
    place,
    program: {
      identity: commandDigest({ args: restart, cwd: send.cwd, env }),
      command: { args: [...send.command], cwd: send.cwd, env, ...handed },
      restart: { args: restart, cwd: send.cwd, env, ...handed },
      opened,
    },
  };
}

// The configuration file of the login a standing program's environment names, which the agent host that starts the
// program readies as the user it runs as, a node's own among them; a program handed no configuration directory goes
// out on the machine's own login, which the server readies itself (docs/agent-control.md, 「A first interactive run
// stops at the trust-this-folder check」).
export function loginFileOf(env: Record<string, string | undefined>): string | null {
  const named = env.CLAUDE_CONFIG_DIR;

  return named === undefined || named === "" ? null : claudeConfigFile(env);
}

// A person's send working in the place's program, waited out: while the place names a person's send
// still open and the pane reads working or waiting on a question, a send of the bot's neither stands,
// replaces nor resets the program nor puts words in. A person's send cut short by an Escape never has
// its end recorded, and its end is the pane come to rest, so the wait lasts until the record or the
// pane says the send is over. `onWait` is told once, as the wait begins. Answers whether there was one
// to wait for.
export async function personSendDone(
  place: string,
  options: { everyMs?: number; socket?: string; check?: () => void | Promise<unknown>; onWait?: () => void | Promise<unknown>; alive?: Parameters<typeof programAlive>[1] } = {},
): Promise<boolean> {
  let waited = false;

  for (;;) {
    const run = readRun(place);
    const pane = programAlive(place, options.alive)?.paneId ?? null;

    if (run === null || !run.person || run.endedAt !== null || pane === null) return waited;

    const status = await statusOf(pane, { socket: options.socket });

    // A herdr that did not answer has not said the person's send is over.
    if (status !== "working" && status !== "blocked" && status !== herdrSilent) return waited;

    await options.check?.();
    if (!waited) await options.onWait?.();
    waited = true;
    await Bun.sleep(options.everyMs ?? pollMs);
  }
}

// A command that opens a session under a name it chose, as the command that resumes that session.
export function resumedCommand(args: readonly string[], sessionId: string): string[] {
  const at = args.indexOf("--session-id");
  const resumed = [...args];

  if (at !== -1) resumed.splice(at, 2, "--resume", sessionId);

  return resumed;
}

// The first line of a prompt put into a resident program: which run it is, what it is and when it
// went in, so the screen says where one run ends and the next begins.
export function runHeader(name: string, title: string, at: number): string {
  const clock = new Intl.DateTimeFormat("en-GB", { timeZone: "Asia/Seoul", hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(new Date(at));

  return `[${name} · ${title} · ${clock}]`;
}

// A moment as the line grammar shows it: month-day and hour-minute on the deployment's clock, which is fixed at
// UTC+9 whatever the machine's zone is (the door's `line_time`).
export function lineTime(at: number): string {
  return new Date(at + 9 * 3_600_000).toISOString().slice(5, 16).replace("T", " ");
}

// Words the door puts into a chat's working send, as the one line the chat's page reads: under the session tag,
// with the moment they went in (the door's `chat_line`); words on several lines are joined into one.
export function chatLine(words: string, at: number): string {
  const one = words.split(/\r?\n/).map((line) => line.trim()).filter((line) => line !== "").join(" ");

  return fillMarks(doorWords.chat.line, { time: lineTime(at), words: one });
}

// What the typed lead says about the paste after it. Claude Code records what arrives by paste as
// pasted material and, on its default system prompt, acts on an instruction inside it only where the
// person's own words ask it to; typed text is cut once it is long, so the words go in pasted behind a
// typed line that is those words (docs/agent-control.md, 「The order for putting in one send」).
export const pastedLead: string = declaredRun.pasted_lead;
// What it says about a room's round pasted after it: nothing. The program's own instructions say how a
// round is read, and a round grants nothing, so its head line alone is typed before the paste.
export const roundLead: string = declaredRun.round_lead;

// Words put into a Claude Code program as one message: the lead typed, then the words pasted after it
// and submitted with it. A round's lead is nothing, and nothing is typed before its paste.
export async function promptWithLead(pane: string, lead: string, text: string, where: { socket?: string }): Promise<HerdrAnswer<unknown>> {
  if (lead !== "") {
    const typed = await herdrCall("pane.send_text", { pane_id: pane, text: `${lead} ` }, where);

    if (!typed.ok) return typed;
  }

  return herdrCall("agent.prompt", { target: pane, text }, where);
}

// A round of a resident program read out of what its record gained since it went in: where it stands
// and the answer built out of every send it spanned.
function residentReading(records: TranscriptRecord[], execution: { model?: string | null; effort?: string | null }) {
  return readClaudeResidentSend({ lines: records }, { model: execution.model ?? "", effort: execution.effort ?? "", account: null } as HarnessRun);
}

// The key Claude Code reads as an interruption, which leaves its session usable (「What a resident
// send reads」): the interrupt of a send whose caller named none.
const escapeInterrupt: ResidentInterrupt = { keys: ["escape"] };
// How long a question just answered may still stand on the screen before its answer is read as not
// taken and typed again. The CLI redraws within a poll or two of the keys.
const redrawMs: number = declaredRun.redraw_ms;
// How many times one wait answers a question the line answers itself, the folder-trust question and the
// plugin offer together, where an answer typed did not take and the question still stands.
const screenAnswers: number = declaredRun.screen_answers;

// What one send in a pane came to.
//
// `answered` is the ordinary ending. `blocked` means the CLI is asking a person something and
// nothing was delivered — the folder-trust confirmation on a directory nobody has accepted yet is
// the case that arrives at launch — and it is not a failed run. `vanished` is the pane going away
// under the run: herdr died, or somebody closed it. `overran` is a send whose clock's policy answered
// cut once its clock had passed, and which was interrupted on that call. `silent` is a send that came
// back to rest with no answer in its record. `errored` is a send whose last word was the CLI's own
// error in the place of an answer — a usage limit, an overloaded API, a refused request, a lost login —
// and what it carries is that error's wording, which is what a limit is recognised by.
export type PaneSend =
  | { outcome: "answered"; reply: AgentReply; records: number }
  | { outcome: "blocked"; screen: string }
  // The program would not get past the folder-trust question, for a run that trusts its folder: the
  // trust was written and the program stood up again, and the question still stood. Nobody is meant to
  // answer it, so it is not a question left for a person; what it names is the folder and the
  // configuration file the trust was written to.
  | { outcome: "untrusted"; screen: string; folder: string; config: string }
  | { outcome: "vanished"; screen: string }
  | { outcome: "overran"; screen: string }
  | { outcome: "silent"; screen: string }
  // What it carries is that error as the record holds it, which is the run's own words and not a
  // screen at all: the CLI wrote it where the answer would have gone. So it is the one payload here
  // a caller may hand on, and it is also what a limit and an outage are recognised by — a judgement
  // a screen must never reach (`docs/agent-control.md`, 「What a failed send may say」).
  | { outcome: "errored"; error: string }
  // The prompt never became a send: the call putting it in was refused twice, or it stood in the input
  // box and `enter` did not send it either. Nothing of the work began. The screen is what the box held.
  | { outcome: "unsubmitted"; screen: string }
  // Ended from outside while it was running: a cancellation stood over this run's own name or its
  // root, and the send ended itself on meeting it. It is its own ending rather than a failure,
  // because nothing about the work went wrong and nothing is to be retried on another road.
  | { outcome: "stopped"; screen: string }
  // The program's process the send was put into is gone, or its place stands another in its stead, and its
  // record never closed the send (`docs/agent-control.md`, 「Telling that a send's program is gone」).
  | { outcome: "program-lost"; screen: string };

const activityDetailLimit = 160;

// The last line a send wrote to its record, read for when it was written and what it was: the tool a
// response called with what it was given, words written, thinking, or a tool's answer coming back.
export function lastActivityOf(records: readonly TranscriptRecord[], from: number): { at: number | null; what: string | null } {
  const last = records.slice(from).findLast((record) => record.type === "assistant" || record.type === "user");

  if (last === undefined) return { at: null, what: null };

  const at = last.timestamp === undefined ? Number.NaN : Date.parse(last.timestamp);
  const blocks = blocksOf(last);
  const tool = blocks.findLast((block) => block.type === "tool_use");
  const detail = (input: Record<string, unknown> | undefined): string => {
    const value = [input?.command, input?.file_path, input?.path, input?.description].find((field) => typeof field === "string" && field !== "");

    return typeof value === "string" ? ` (${value.replace(/\s+/g, " ").slice(0, activityDetailLimit)})` : "";
  };
  const what = tool !== undefined
    ? `called ${tool.name ?? "a tool"}${detail(tool.input)}`
    : blocks.some((block) => block.type === "tool_result")
      ? "a tool's answer came back"
      : blocks.some((block) => block.type === "text")
        ? last.type === "assistant" ? "wrote words" : "was handed words"
        : blocks.some((block) => block.type === "thinking")
          ? "was thinking"
          : null;

  return { at: Number.isNaN(at) ? null : at, what };
}

interface TranscriptRecord {
  type?: string;
  // What kind of a system line it is; `turn_duration` is the one the CLI writes once a send is over.
  subtype?: string;
  // What a queue line did with a word handed over: `enqueue` the moment it arrived.
  operation?: string;
  uuid?: string;
  sessionId?: string;
  isSidechain?: boolean;
  // Set on a line the CLI wrote itself in the place of a model's answer, when the request failed.
  isApiErrorMessage?: boolean;
  // On the account line the CLI writes as its process ends: what the session has cost so far, model
  // by model, in the words a print-mode result frame uses.
  modelUsage?: Record<string, ClaudeModelUsage>;
  effort?: string;
  message?: {
    id?: string;
    role?: string;
    model?: string;
    content?: unknown;
    usage?: Record<string, unknown>;
  };
  // When the CLI wrote the line, as an ISO time.
  timestamp?: string;
  // Interactive Claude Code records put structured evidence for a tool answer beside the
  // message. The activity ledger consumes it to distinguish a request from a proven outcome.
  toolUseResult?: unknown;
}

interface ContentBlock {
  type?: string;
  text?: string;
  name?: string;
  id?: string;
  tool_use_id?: string;
  input?: Record<string, unknown>;
}

const blocksOf = (record: TranscriptRecord): ContentBlock[] =>
  Array.isArray(record.message?.content) ? (record.message?.content as ContentBlock[]) : [];

const count = (usage: Record<string, unknown> | undefined, name: string): number => {
  const value = usage?.[name];

  return typeof value === "number" ? value : 0;
};

// What a send added to the record, read as a reply.
//
// Given the record and how much of it had already been read, this is the send: its cost is every
// response it added, side chains included, because a co-worker's tokens are that run's tokens; its
// answer is the last response that was not a side chain's, because a side chain answers the agent
// and not the caller. A response is known by its message id, since the lines it was split into all
// carry it; a line with no id is a response of its own.
export function readSend(records: TranscriptRecord[], from: number): {
  text: string;
  model: string | null;
  effort: string | null;
  spend: ModelSpend[];
  contextTokens: number | null;
  // The CLI's own error where the send ended on one instead of an answer, and nothing otherwise.
  error: string | null;
  liveTasks: LiveTask[];
  workflows: RunWorkflow[];
} {
  const send = records.slice(from);
  const assistants = send.filter((record) => record.type === "assistant");
  const mine = assistants.filter((record) => record.isSidechain !== true);
  const last = mine[mine.length - 1];
  const lastResponse =
    last?.message?.id === undefined ? (last === undefined ? [] : [last]) : mine.filter((record) => record.message?.id === last.message?.id);
  const byModel = new Map<string, ModelSpend>();
  // One entry per response. The last of a response's lines is the one kept, since it is the one
  // written once the response was whole.
  const responses = new Map<string, TranscriptRecord>();

  assistants.forEach((record, at) => responses.set(record.message?.id ?? `line ${at}`, record));

  for (const record of responses.values()) {
    const model = record.message?.model ?? "";
    const usage = record.message?.usage;
    const held = byModel.get(model) ?? {
      mode: "claude-code" as const,
      model,
      tokens: 0,
      inputTokens: 0,
      outputTokens: 0,
      cacheReadTokens: 0,
      cacheWriteTokens: 0,
      // The record carries the four token counts and no price. A figure nobody reported is left
      // at nothing rather than worked out here from a table that would go out of date.
      cost: 0,
    };
    const inputTokens = count(usage, "input_tokens");
    const outputTokens = count(usage, "output_tokens");
    const cacheReadTokens = count(usage, "cache_read_input_tokens");
    const cacheWriteTokens = count(usage, "cache_creation_input_tokens");

    held.inputTokens += inputTokens;
    held.outputTokens += outputTokens;
    held.cacheReadTokens += cacheReadTokens;
    held.cacheWriteTokens += cacheWriteTokens;
    held.tokens += inputTokens + outputTokens + cacheReadTokens + cacheWriteTokens;
    byModel.set(model, held);
  }

  const spoken = lastResponse
    .flatMap(blocksOf)
    .filter((block) => block.type === "text" && typeof block.text === "string")
    .map((block) => block.text ?? "")
    .join("")
    .trim();
  // How much the model was holding on its last request of the send, which is what the fold's
  // clock is read against. The record states it per request rather than as a window, so it is the
  // sum of what that request carried.
  const contextTokens =
    last === undefined
      ? null
      : count(last.message?.usage, "input_tokens") +
        count(last.message?.usage, "cache_read_input_tokens") +
        count(last.message?.usage, "cache_creation_input_tokens");

  return {
    text: spoken,
    model: last?.message?.model ?? null,
    effort: last?.effort ?? null,
    spend: [...byModel.values()].filter((held) => held.model !== ""),
    contextTokens,
    error: last?.isApiErrorMessage === true ? spoken : null,
    ...leftGoing(records, from),
  };
}

// Whether the record holds an answer written after the point a send began: an assistant line of the
// run's own, not a co-worker's.
export function answeredSince(records: TranscriptRecord[], from: number): boolean {
  return records.slice(from).some((record) => record.type === "assistant" && record.isSidechain !== true);
}

// Whether the record holds a prompt put in by a person after that point: a user line of the main
// conversation carrying words, never one carrying a tool's answer.
export function promptedSince(records: TranscriptRecord[], from: number): boolean {
  return records.slice(from).some((record) => {
    if (record.type !== "user" || record.isSidechain === true || (record as { isMeta?: boolean }).isMeta === true) return false;

    const content = record.message?.content;

    return typeof content === "string" || (Array.isArray(content) && content.some((part) => (part as { type?: string }).type === "text"));
  });
}

// Whether the record holds the line the CLI writes once a send is over, written after that point.
export function sendClosedSince(records: TranscriptRecord[], from: number): boolean {
  return records.slice(from).some((record) => record.type === "system" && record.subtype === "turn_duration");
}

// Whether the last line of the main conversation in these records is the one the CLI writes once a send
// is over: of the conversation's own lines — a person's, the program's and its system lines, never a
// co-worker's — the newest is that closing line.
export function closesOnEnd(records: readonly TranscriptRecord[]): boolean {
  const last = records.findLast((record) => record.isSidechain !== true && (record.type === "user" || record.type === "assistant" || record.type === "system"));

  return last !== undefined && last.type === "system" && last.subtype === "turn_duration";
}

// The code a push answers with where the send it was meant for has already ended: a refusal like any
// other, so its words go back to wait for the next round.
export const sendEndedCode = "send_ended";

// Waits until the record holds a word pushed at the point it stood — queued by a working send, or
// submitted straight as a prompt by a program at rest — or until `givenUp` says to wait no longer, and
// answers whether the record holds it.
async function wordWrittenDown(path: string, from: number, timing: { givenUp: () => boolean; everyMs: number }): Promise<boolean> {
  for (;;) {
    const records = lines(path);

    if (promptedSince(records, from) || records.slice(from).some((record) => record.type === "queue-operation" && record.operation === "enqueue")) return true;
    if (timing.givenUp()) return false;

    await Bun.sleep(timing.everyMs);
  }
}

// The work a run walked away from, read out of the record the way the record says it.
//
// A run's background work — a Claude Workflow, a co-worker sent off on its own, a shell command left going
// — is launched by a call that is answered at once, with a line saying the work is now running in the
// background, and it ends later in a task notification naming the call it was launched by and the status it
// ended with. So what was still going when the send stopped is a launch this send made with no ending
// anywhere after it, and a Claude Workflow is one it walked away from unless its ending said it ran to the
// end. A call that never got an answer at all was cut off in the middle, which is the same state. Only this
// send's own launches are counted: a session carries every earlier send too, and a launch some earlier run
// abandoned is that run's to have been judged by.
//
// The launch line stands where the program writes it: a call sent to the background is answered with it
// alone, so it counts only as the answer's first line, and a shell pushed back after its timeout has it after
// the output so far, closing the answer with nothing after it but the program's own notes. The same words
// anywhere else are a command's output quoting them and launch nothing.
const openingLaunch = /^(?:(?:Command )?running in background with ID|\w+ launched in background|Async agent launched)/i;
const movedLaunch = /^Command [^\n]*moved to the background[^\n]*$/gim;
const programReminder = /<system-reminder>[\s\S]*?<\/system-reminder>/g;
const programNote = /^(?:Session|Shell) cwd /;

function isLaunch(answer: string): boolean {
  if (openingLaunch.test(answer)) {
    return true;
  }

  const moved = [...answer.matchAll(movedLaunch)].at(-1);

  if (moved === undefined) {
    return false;
  }

  return answer
    .slice(moved.index + moved[0].length)
    .replace(programReminder, "")
    .split("\n")
    .map((line) => line.trim())
    .every((line) => line === "" || programNote.test(line));
}
const notification = /<task-notification>([\s\S]*?)<\/task-notification>/g;

function leftGoing(records: TranscriptRecord[], from: number): { liveTasks: LiveTask[]; workflows: RunWorkflow[] } {
  const send = records.slice(from);
  const asked = new Map<string, ContentBlock>();
  const answers = new Map<string, string>();
  const endings = new Map<string, string>();

  for (const record of send) {
    for (const block of blocksOf(record)) {
      if (block.type === "tool_use" && block.id !== undefined) {
        asked.set(block.id, block);
      }

      if (block.type === "tool_result" && block.tool_use_id !== undefined) {
        answers.set(block.tool_use_id, resultText(block));
      }
    }

    // A notification reaches the record as a queued prompt, an attachment or the user line it was
    // taken up as, so it is looked for in the whole of the line rather than in one field of it.
    for (const found of JSON.stringify(record).matchAll(notification)) {
      const body = (found[1] ?? "").replaceAll("\\n", "\n");
      const call = /<tool-use-id>([^<]+)<\/tool-use-id>/.exec(body)?.[1];
      const status = /<status>([^<]+)<\/status>/.exec(body)?.[1];

      if (call !== undefined && status !== undefined) {
        endings.set(call, status);
      }
    }
  }

  const liveTasks: LiveTask[] = [];
  const workflows: RunWorkflow[] = [];

  for (const [id, block] of asked) {
    const answer = answers.get(id);
    const launched = answer !== undefined && isLaunch(answer);

    if (block.name === "Workflow") {
      if (answer === undefined || launched) {
        workflows.push({ call: id, name: workflowName(block), status: endings.get(id) ?? null });
      }

      continue;
    }

    const branch = block.name === "Task" || block.name === "Agent";

    if ((branch && answer === undefined) || (launched && !endings.has(id))) {
      liveTasks.push({ id, description: taskDescription(block) });
    }
  }

  return { liveTasks, workflows };
}

function resultText(block: ContentBlock & { content?: unknown }): string {
  if (typeof block.content === "string") {
    return block.content;
  }

  return Array.isArray(block.content)
    ? (block.content as ContentBlock[]).map((part) => part.text ?? "").join("")
    : "";
}

function taskDescription(block: ContentBlock): string {
  const said = block.input?.["description"];
  const kind = block.input?.["subagent_type"];

  return typeof said === "string" && said !== "" ? said : typeof kind === "string" ? kind : (block.name ?? "");
}

// What a Claude Workflow was launched as. The call carries the script rather than a name of its own, and
// the script names itself in the block every one of them opens with, so that is where the name is
// read from; a script that named itself some other way is reported by its call instead.
function workflowName(block: ContentBlock): string {
  const script = block.input?.["script"];
  const named = typeof script === "string" ? /name:\s*['"`]([^'"`]+)['"`]/.exec(script) : null;

  return named?.[1] ?? (typeof block.input?.["name"] === "string" ? (block.input["name"] as string) : "");
}

// A choice the CLI puts on its screen whose answer is settled before it is asked, read by the words its
// rows show, which fit on a line however narrow the pane: the heading that names it, where its own rows
// do not, a row it offers, and the row to choose. The keys move the cursor the CLI marks down to the row
// to choose and confirm it, counted off the screen rather than assumed.
interface SettledChoice {
  heading: string | null;
  offered: string;
  chosen: string;
}

const cursorMark = "❯";

function settledChoiceKeys(choice: SettledChoice, screen: string): string[] | null {
  const rows = screen.split("\n");

  if (choice.heading !== null && !rows.some((row) => row.includes(choice.heading as string))) {
    return null;
  }

  const offered = rows.findIndex((row) => row.includes(choice.offered));
  const chosen = rows.findIndex((row) => row.includes(choice.chosen));

  if (offered < 0 || chosen < 0) {
    return null;
  }

  const first = Math.min(offered, chosen);
  const cursor = rows.findIndex((row, at) => at >= first && at <= chosen && row.trimStart().startsWith(cursorMark));

  if (cursor < 0) {
    return null;
  }

  return [...Array.from({ length: chosen - cursor }, () => "down"), "enter"];
}

// The folder-trust question a CLI asks the first time it comes up in a directory nobody has accepted.
// The cursor stands on refusing, so the one key that is obviously an answer ends the CLI, and so does
// escape.
const folderTrust: SettledChoice = { heading: null, offered: "No, exit", chosen: "Yes, I trust this folder" };

// The CLI's offer of a code-intelligence plugin, declined for every plugin so it is never offered again
// (`docs/agent-control.md`, 「A send's end stops at a plugin recommendation」).
const pluginOffer: SettledChoice = {
  heading: "LSP plugin recommendation",
  offered: "Yes, install",
  chosen: "Disable all LSP recommendations",
};

// The keys that accept the folder-trust question, read off the screen — or nothing, where the screen is
// not that question.
export function folderTrustKeys(screen: string): string[] | null {
  return settledChoiceKeys(folderTrust, screen);
}

// The keys that decline the plugin offer for good, read off the screen — or nothing, where the screen is
// not that offer.
export function pluginOfferKeys(screen: string): string[] | null {
  return settledChoiceKeys(pluginOffer, screen);
}

// The value a command line gives a flag, where it gives the flag at all.
function flagValue(command: readonly string[], flag: string): string | null {
  return command.includes(flag) ? command[command.indexOf(flag) + 1] ?? null : null;
}

// One send, start to finish, in a pane of its own.
//
// The order is the measured one and every step of it is there for a reason. The pane comes up
// with no work in it, because a run told its work on the command line cannot be told a second
// thing; it is waited for until it is ready, because a prompt pushed at an agent that is not
// ready is refused; the prompt goes in without a wait attached, because a wait would hold this
// call for the whole length of the send; and the send is over when the agent has been seen
// working and has stopped, because the idle it starts in looks exactly like the idle it ends in.
export async function runSendInPane(options: {
  identity?: ExecutionIdentity;
  name: string;
  // What the send is, for a person watching herdr, and the standing agent whose workspace it opens
  // in — none for a send that is nobody's standing session.
  title: string;
  home?: AgentHome | null;
  cwd: string;
  command: readonly string[];
  env: Record<string, string>;
  prompt: string;
  sessionId: string;
  // Where the record already stood, so the answer read back is this send's and not the session's.
  from: number;
  log?: RunLog | null;
  // Anything to say to the run while it is still working, asked on every look. It is handed the
  // way to say it rather than the pane, so what decides whether there is something to say — the
  // archive, in the job's case — stays with whoever knows, and the socket stays here.
  //
  // This is the whole reason a job holds a terminal instead of a pipe: a word can reach it while
  // it works. Measured: a word pushed at an agent that is `working` is accepted and acted on
  // inside the send it is already in, not held over to the next one.
  aside?: (say: (text: string) => Promise<HerdrAnswer<unknown>>) => Promise<void>;
  // How often the pane is asked what it is doing. Nothing about the send is bounded by a clock: it
  // waits for the program to come up, to take its prompt and to come to rest however long each takes,
  // and whatever is holding this run owns its lifetime, exactly as it did when the run was a process on
  // a pipe.
  pollMs?: number;
  // How long a question just answered may still stand on the screen before the answer is typed again.
  redrawMs?: number;
  // How often `enter` is pressed again while the prompt that went in is not seen submitted.
  submitMs?: number;
  // The run's clock: how long before its caller's overtime policy is asked about it, a run such as a
  // word said to a worker. It is read only with a policy beside it; a run handed none carries no clock,
  // and a job's send and a chat round carry none.
  sendMs?: number;
  // What is asked each time the clock passes: the caller's policy, which answers cut — the caller's
  // own call, on which the send is interrupted — or the next moment to ask again, while the send goes on
  // being watched. A policy that fails or says nothing leaves the send going, asked again after the
  // clock's own length (docs/agent-control.md, 「A clock asks, it never cuts」).
  overtime?: Overtime;
  // Whether the run trusts the directory it works in. A CLI brought up in a directory nobody has
  // accepted sits on that one question before it will take anything, and a run whose caller says
  // the place is its own answers it and goes on; any other question is still a person's. It is
  // the caller's to say, because whether a place is trusted is a decision about the place and not
  // about how a send is run.
  trustsFolder?: boolean;
  // What to do about a question the CLI puts to a person in the middle of the send — a safety check
  // that asks even in bypass mode. Asked once per question while the send goes on being watched,
  // and the answer is applied only if the pane still shows that question; the signal is aborted
  // when the pane stops asking first — a person answering it in herdr — or the send ends. A send given none
  // leaves such a question for a person.
  confirm?: (asked: PaneConfirmation, answeredElsewhere: AbortSignal) => Promise<ConfirmAnswer>;
  // Which herdr. Named only where it is not the machine's own — a test drives a herdr of its own
  // rather than handing the real one a pane.
  socket?: string;
  // How a pane found missing is confirmed gone; a test shortens it.
  goneConfirm?: { looks?: number; gapMs?: number };
  // Every line the record gains while the send runs, as it is read.
  onLine?: (line: string) => void;
  // How the resident program's working send is cut short: its surface's own interrupt.
  interrupt?: ResidentInterrupt;
  // The line the send runs on, for its execution row: a job's by default, a room's round where the
  // chat's own resident program takes it.
  line?: RunLine;
  // The provider the send goes out on, for its execution row: Claude Code's own by default, or the
  // road the program is pointed at.
  provider?: AgentProviderName;
  // What the typed lead says the pasted words are. A job's and an upkeep send's are the owner's own
  // words; a room's round says what it is and grants nothing, since what a room says is not the owner's.
  lead?: string;
}): Promise<PaneSend> {
  // A home on a work node names its own herdr (docs/work-nodes.md).
  const where = { socket: options.socket ?? options.home?.socket };
  const lead = options.lead ?? pastedLead;
  const everyMs = options.pollMs ?? pollMs;
  const goneConfirm = options.goneConfirm ?? {};
  // Since when herdr has answered none of the send's looks, while it goes on answering none.
  let silentSince: number | null = null;
  // A pane that will hold a Claude Code session is a session opened, and one opened from inside a
  // job or a test is asked about first (docs/live-claude-guard.md).
  const archive = providerSettingsArchive();
  if (!archive) throw new Error("execution archive unavailable");
  // Which registered login answered the send: the one its status reading names where there is one,
  // and otherwise the one the pane was launched on, as the environment it was handed names it. Left
  // out where neither is a registered login, so the one who launched the send says.
  const loginAnswered = async (named: ClaudeAccount | null): Promise<{ account?: string }> => {
    const account = named ?? accountOfLogin(await claudeAccounts(archive), programLogin(options.env));

    return account === null ? {} : { account: account.id };
  };
  // The row the send is, and the one write it cannot go on without: a lock refusing it is waited
  // out rather than read as a failure to launch.
  const execution = await throughLock(async () => beginExecution(archive, options.provider ?? "claude-code", options.line ?? "worker", {
    root: executionRoot(options.name), parent: options.name, sessionId: options.sessionId,
    model: flagValue(options.command, "--model"),
    effort: flagValue(options.command, "--effort"),
    // What the caller names stands over what the command and the run's name say; what it leaves
    // unnamed keeps them.
    ...Object.fromEntries(Object.entries(options.identity ?? {}).filter((entry) => entry[1] !== undefined)),
    // The pane is this send's own process, whatever else the caller said about who it is. Written
    // by the insert rather than by a later save, so a collector killed before its first save still
    // leaves a row that says which evidence ends it.
    panePath: true,
  }));
  const owner = { pid: process.pid, birth: processBirth(process.pid) };
  // The send's own record-keeping, and a lock another writer holds is not the send's to die of:
  // what the caller is owed is the answer, so a row the lock never lets through is said in the
  // journal and left as it stood.
  const recorded = async (what: string, work: () => Promise<void>): Promise<void> => {
    await keptThroughLock(`${options.name}: ${what}`, work);
  };
  const saveRow = () => recorded(`the execution row (${execution.state})`, () => archive.executions().saveExecution(execution));
  // Closing the row with how the send ended: the envelope first, so a collector killed before the
  // archive's write still leaves the cause behind.
  const closeRow = async (state: PaneSendEnd | "launch-error"): Promise<void> => {
    publishEnvelope(execution.id, { owner, cause: state });
    execution.state = state;
    execution.endedAt = Date.now();
    await saveRow();
  };
  publishEnvelope(execution.id, { owner });
  const cancelled = () => executionCancelled(archive.settings(), [options.name, execution.id, execution.root]);
  const checkLaunch = async () => {
    if (await cancelled()) throw new Error("execution cancelled");
    await guardClaudeLaunch("pane", options.command, options.env);
    // A program on the registered models' road writes no Claude session and Claude being off does
    // not close it; an endpoint account's program writes one and is closed with Claude.
    await guardPanePrompt({ claude: !registeredRoad(options.env) });
  };
  // An agent with a standing workspace takes its send in the program standing in its pane, which is
  // stood up or replaced first where it is not the program this send needs; a send that is nobody's
  // standing session opens a pane of its own for as long as it runs (docs/agent-control.md, 「One
  // standing pane per agent」).
  const resident = options.home === undefined || options.home === null ? null : residentOf(options.home, options);
  // A run that trusts its folder has the folder written as trusted, in the file its own login reads,
  // before any program comes up in it, so the question never stands; the log is told what was written
  // and what could not be (`docs/agent-control.md`, 「A first interactive run stops at the
  // trust-this-folder check」).
  const trustConfig = claudeConfigFile(options.env);
  const trustHere = async (): Promise<void> => {
    if (options.trustsFolder !== true) return;
    // A standing program whose login is handed to the agent host that starts it is readied there, as the user it
    // runs as: on an account's isolation node, another user whose home the server cannot write in.
    if (resident !== null && loginFileOf(options.env) !== null) return;

    let trust: FolderTrust | string;

    try {
      trust = trustFolder(trustConfig, options.cwd);
    } catch (error) {
      trust = String(error);
    }

    if (trust === "written") await options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.trust_written, { config: trustConfig, cwd: options.cwd }) });
    else if (trust !== "trusted") await options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.trust_unwritten, { config: trustConfig, cwd: options.cwd, why: trust }) });
  };
  let opened: Awaited<ReturnType<typeof openPane>>;
  try {
    await checkLaunch();
    await trustHere();
    if (resident !== null) {
      await personSendDone(resident.place, {
        everyMs: options.pollMs,
        socket: where.socket,
        check: checkLaunch,
        onWait: () => options.log?.write({ kind: "note", text: doorWords.notes.person_send }),
      });
      const stood = await standResident({ place: resident.place, home: options.home as AgentHome, program: resident.program, line: options.line ?? "worker", socket: where.socket, check: checkLaunch });

      opened = stood.ok ? { ok: true, result: { workspaceId: "", paneId: stood.result.paneId } } : stood;
    } else {
      opened = await openPane(
        { name: execution.id, title: fillMarks(doorWords.notes.title, { title: options.title, model: execution.model ?? "claude-code", attempt: String(execution.attempt) }), home: options.home, cwd: options.cwd, command: options.command, env: options.env },
        where,
      );
    }
  } catch (error) {
    await closeRow("launch-error");
    throw error;
  }

  if (!opened.ok) {
    await closeRow("launch-error");
    throw new Error(`herdr would not take ${options.name}: ${opened.error.code}: ${opened.error.message}`);
  }

  const pane = opened.result.paneId;
  execution.paneId = pane;
  // The records of the login this pane was handed, which is where its CLI writes them.
  const path = transcriptPath(options.cwd, options.sessionId, cliProjectsRoot(recordsDirIn(options.env)));
  // Everything the record has gained since a point, handed on as it is read; answers where it now ends.
  const readOn = async (at: number): Promise<number> => report(path, at, options.log ?? null, options.onLine);
  // A send of a resident program says so on its row, with where its program's record is read from
  // and which process the program was, since the pane outlives the send and cannot be what closes it.
  if (resident !== null) {
    const running = readRunning(resident.place);

    execution.resident = { place: resident.place, record: path, from: options.from, pid: running?.pid ?? null, birth: running?.birth ?? null };
  }
  const native = new NativeExecutions(archive, execution);
  let observed = options.from;
  // Where this send's own lines begin in the record. It is read again as the prompt goes in: a program
  // started again for this send writes lines of its own on the way up, and an earlier send's lines —
  // an upkeep ping that went in just before — are not this send's either.
  let from = options.from;
  const recordChildren = async () => {
    const records = lines(path);
    await recorded("a child run's row", async () => {
      for (const record of records.slice(observed)) await native.observe(record);
    });
    observed = records.length;
  };

  // A screen is evidence and never words to hand on (`docs/agent-control.md`, 「What a failed send
  // may say」). Every screen this send captures is written to the run's log where it is taken, so a
  // person has the whole of it to read, and what the send itself says names the state instead.
  const keptScreen = async (why: string, screen: string): Promise<string> => {
    await options.log?.write({ kind: "note", text: screen === "" ? why : `${why}\n\n${screen}` });

    return screen;
  };

  let attemptedPrompt = false;
  let promptedAt = Date.now();
  // The process the send's words went into, named by its place as they go in, and whether a wait after rest
  // ended on its going (`docs/agent-control.md`, 「Telling that a send's program is gone」).
  let sendProgram: RunningProgram | null = null;
  let lostAfterRest = false;
  // Whether that process is gone: no longer alive, or its place stands another in its stead.
  const programGone = (): boolean => {
    if (resident === null || sendProgram === null) return false;

    const now = readRunning(resident.place);

    if (now !== null && now.pid > 0 && now.pid !== sendProgram.pid) return true;

    return !placeAlive(resident.place)({ pid: sendProgram.pid, birth: sendProgram.birth } as ProcessIdentity);
  };
  const lostProgram = async (): Promise<PaneSend> => {
    const why = `program-lost: the program ${sendProgram?.pid ?? "?"} the send was put into is gone, and its record never closed the send`;

    return { outcome: "program-lost", screen: await keptScreen(why, await screenOf(pane, where)) };
  };
  let stopAskedAt: number | null = null;
  // The questions the pane puts to the caller while the send is watched. Held out here so a send
  // that ends while one is out withdraws it.
  const questions = new PaneQuestions(pane, where, options.log ?? null, options.confirm, options.redrawMs ?? redrawMs);
  // How the send ended, for its execution row. A send the collector gave up on is cancelled, one
  // past its time timed out; every other ending is the CLI's own and it exited.
  let ending: PaneSendEnd = "exited";
  // Bringing a wedged program back to rest: it is ended, its loop starts it again on the same
  // session with an empty input box — the same reset an unsubmitted prompt makes below — and the
  // place is watched until the program standing is a different one, because until its record says
  // so a prompt put in would go into the program just ended. A send with no resident program has
  // none of this: nothing of it outlives the send and there is nothing standing to reset
  // (`docs/agent-control.md`, 「When a program will not come to rest」).
  const standAgain = async (why: string): Promise<boolean> => {
    if (resident === null || await cancelled()) return false;

    const was = readRunning(resident.place);

    await options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.stand_again, { why }) });
    await interruptProgram(resident.place, pane, { endProgram: true }, where);

    return programStoodAgain(resident.place, was, { everyMs, stop: cancelled });
  };

  try {
    await saveRow();
    // One reset and one retry per send, never a loop. A send given up here leaves the program as it
    // stands, and the same wedge meets the next round, and the one after that, until the room has
    // gone quiet with nothing in the record saying why.
    let reset = false;

    for (;;) {
      // Ready is the program at its input box: idle when it has just come up, and done once it has
      // finished a send, which is how herdr reads a resident program between its sends (measured).
      const ready = await settled(pane, {
        check: checkLaunch,
        until: ["idle", "done"],
        everyMs,
        socket: where.socket,
        confirm: goneConfirm,
        // A resident program started again for this send reads at rest from the one before it until it
        // is up, and words put in meanwhile are lost whole.
        drawn: resident === null ? undefined : () => programDrawn(resident.place),
        answer: (screen) => answerOwn(pane, screen, options.trustsFolder === true, where, options.log ?? null),
        answerAgainMs: options.redrawMs,
        // A herdr answering none of the looks is waited out; the silence is written down where it begins.
        onSilent: () => options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.herdr_silent, { cause: String(silenceCause) }) }),
      });

      if (ready.status === "gone") {
        // Gone before it was ever ready, and what it said on the way out is the whole of why.
        ending = "cancelled";
        return { outcome: "vanished", screen: await keptScreen(doorWords.screens.vanished, ready.screen) };
      }

      if (ready.status !== "idle" && ready.status !== "done") {
        // A question a person must answer (`docs/agent-control.md`, 「blocked before the prompt is an
        // end in itself」); the screen the pane stood at goes to the log, where it is evidence.
        //
        // A question is left standing for whoever is to answer it, and only a send that can put one
        // to somebody has such a question: a chat round is given no way to ask, so a pane blocked in
        // front of one is a question nobody is coming to answer, which is a wedge like any other.
        // Everything that is not a question is a wedge outright. The folder-trust question in a run that
        // trusts its folder is nobody's to answer: the trust is written again and the program stood up
        // again, which reads it afresh, and where even that leaves it standing the send names it. A plugin
        // offer its answers did not clear is nobody's either: a wedge like any other.
        const untrusted = options.trustsFolder === true && ready.status === "blocked" && folderTrustKeys(ready.screen) !== null;
        const offered = ready.status === "blocked" && pluginOfferKeys(ready.screen) !== null;
        const asksSomebody = ready.status === "blocked" && options.confirm !== undefined && !untrusted && !offered;
        const screen = await keptScreen(
          doorWords.screens.not_ready,
          ready.screen === "" ? await screenOf(pane, where) : ready.screen,
        );

        if (!reset && !asksSomebody) {
          reset = true;

          if (untrusted) await trustHere();
          if (await standAgain(untrusted ? doorWords.notes.untrusted : doorWords.notes.not_ready)) continue;
        }

        ending = "cancelled";
        return untrusted ? { outcome: "untrusted", screen, folder: options.cwd, config: trustConfig } : { outcome: "blocked", screen };
      }

      if (await cancelled()) throw new Error("execution cancelled");
      await checkLaunch();
      attemptedPrompt = true;
      // A resident program stands across many runs, so the run this send is — its name, what it is,
      // its own variables — goes into the place before the prompt, and the prompt's first line names
      // it where the screen shows it (「Runs and sessions in one pane」). A command of the program's own
      // — the fold word — is the whole of what it is told, since the program reads it as a command only
      // when nothing stands before it.
      promptedAt = Date.now();
      if (resident !== null) beginPlaceRun(resident.place, options.name, options.title, promptedAt, runVariables(options.env));
      // The program the words go into is the one standing now, a reset before them included.
      sendProgram = resident === null ? null : programAlive(resident.place);
      from = Math.max(from, lines(path).length);
      if (execution.resident !== undefined && execution.resident !== null) execution.resident.from = from;
      const header = runHeader(options.name, options.title, promptedAt);
      // A round's lead is nothing and it has no head line either: nothing is typed before its lines, each of
      // which opens with its own tag. Any other send's lead follows the head line where the program stands,
      // and is the whole of the typed line where it does not.
      const typed = resident === null ? lead : lead === "" ? "" : `${header} ${lead}`;
      const sent = options.prompt.startsWith("/")
        ? await herdrCall("agent.prompt", { target: pane, text: options.prompt }, where)
        : await promptWithLead(pane, typed, options.prompt, where);

      if (!sent.ok) {
        // Nothing of the send went in, and a program that will not take the words stands in a state
        // it should not be in. It is the same wedge and takes the same one reset — unless the refusal
        // is a question somebody is to be asked, which is left standing like the one above.
        const screen = await keptScreen(
          fillMarks(doorWords.screens.not_taken, { code: String(sent.error.code), message: sent.error.message }),
          await screenOf(pane, where),
        );

        if (isBlocked(sent) && options.confirm !== undefined) {
          ending = "cancelled";
          return { outcome: "blocked", screen };
        }

        if (!reset) {
          reset = true;

          if (await standAgain(doorWords.notes.not_taken)) continue;
        }

        // Refused twice, the words never became a send, and nothing asks anybody anything. The lead
        // typed before the refusal is still in the box, so a resident program is started again with
        // it empty, as it is for words that stood there unsent.
        if (resident !== null) await interruptProgram(resident.place, pane, { endProgram: true }, where);
        ending = "cancelled";
        return { outcome: "unsubmitted", screen };
      }

      break;
    }

    // Accepted is not submitted: pasted words can stand in the input box unsent, and a program at rest
    // with words in its box reads exactly like one that has finished (「The measured, fixed order」).
    // `enter` is pressed again at the submit pace until the words are seen submitted; the box standing
    // unsent never ends the send. Stopped meanwhile, the words left in the box would go out in front of
    // the next send's prompt, so a resident program is started again on its session with the box empty.
    const taking = { waitMs: options.submitMs ?? submitMs, everyMs };
    let taken = await promptTaken(pane, path, from, where, taking);
    let pressed = false;

    while (taken === "unsent") {
      if (await cancelled()) {
        if (resident !== null) await interruptProgram(resident.place, pane, { endProgram: true }, where);
        ending = "cancelled";
        return { outcome: "stopped", screen: await keptScreen(doorWords.screens.stopped, await screenOf(pane, where)) };
      }

      if (!pressed) await options.log?.write({ kind: "note", text: doorWords.notes.enter_pressed });
      pressed = true;
      await sendKeys(pane, ["enter"], where);
      taken = await promptTaken(pane, path, from, where, taking);
    }

    execution.state = "running"; await saveRow();
    let seen = from;
    // A look that saw the program at work while the prompt was being seen submitted is a look of this
    // send's.
    let worked = taken === "working";
    // The answers typed to a plugin offer while the send is watched, and when the last went in.
    const offers: { typed: number; at: number | null } = { typed: 0, at: null };
    // When the caller's overtime policy is next asked about the send: its clock first, then the moment
    // each answer names. A send handed no policy carries no clock.
    let askAt = options.sendMs === undefined || options.overtime === undefined ? null : Date.now() + options.sendMs;
    // Where this send's answer is looked for. It moves when the run is told something more after a
    // refusal, since whatever it had written before that is not the end of the send.
    let answerFrom = from;
    // A word pushed into the working send (docs/agent-control.md, 「Words that arrive while a send is
    // working」). Herdr's working can trail the send's real end by a look, and making the push takes
    // seconds more, so whether the send still works is read again just before the keys go: off the
    // place, whose stop hook closes the run at the end, and off the record. The run is marked as
    // handed the word first, so an end landing between that reading and the keys still finds the
    // word the bot's, and as pushing it, so that end closes no run; a push that does not go in takes
    // both marks back. One that does is waited on until the record holds it, whatever the record says
    // of the round meanwhile: the program can write its end line before the word it queued.
    const pushWord = async (text: string): Promise<HerdrAnswer<unknown>> => {
      if (resident !== null) {
        handPlaceRun(resident.place);
        pushPlaceRun(resident.place);
      }

      const run = resident === null ? null : readRun(resident.place);
      const over = (run !== null && (run.person || run.endedAt !== null)) || residentReading(lines(path).slice(from), execution).state !== "working";
      const at = lines(path).length;
      const said: HerdrAnswer<unknown> = over ? { ok: false, error: { code: sendEndedCode, message: "the send ended before the words could go in" } } : await promptWithLead(pane, lead, text, where);

      if (!said.ok) {
        if (resident !== null) {
          pushPlaceRun(resident.place, false);
          handPlaceRun(resident.place, false);
        }

        return said;
      }

      // The keys have only now gone, however long they took, so the mark's freshness runs from here.
      if (resident !== null) pushPlaceRun(resident.place);

      const by = Date.now() + (options.submitMs ?? submitMs);
      const givenUp = () => Date.now() >= by || residentReading(lines(path).slice(from), execution).state === "interrupted";
      const written = await wordWrittenDown(path, at, { givenUp, everyMs });

      if (resident !== null) {
        // A word the record never took has no submit coming, which would leave its mark to a person's line.
        if (!written) handPlaceRun(resident.place, false);
        pushPlaceRun(resident.place, false);
      }

      return said;
    };

    for (;;) {
      // Stopped from outside while the send was running. The marker by itself only refuses the
      // next launch, so a send already under way would go on for as long as its CLI kept working
      // — alive, and unable to take any step that needs a launch. It ends here instead, by its own
      // collector, which closes the pane in the ending below and hands its caller a stop to report.
      if (await cancelled()) {
        // A resident program is not closed to stop its send. A job is asked to end the work first —
        // commit, report, exit — and is waited on until it comes to rest, however long its ending
        // takes, with nothing cut behind the words; a chat round has no work of its own to wind down and
        // is cut short at once with the surface's interrupt, then waited on until the program writes
        // its interrupted marker or comes to rest.
        const asksFirst = options.line !== "chat";

        if (resident !== null && stopAskedAt === null) {
          stopAskedAt = Date.now();

          if (asksFirst) {
            await guardPanePrompt({ claude: !registeredRoad(options.env) });
            await promptWithLead(pane, lead, stopInstruction, where);
            await Bun.sleep(everyMs);
            continue;
          }

          if (await statusOf(pane, where) === "working") {
            await interruptProgram(resident.place, pane, options.interrupt ?? escapeInterrupt, where);
          }
        }

        if (resident !== null && stopAskedAt !== null) {
          for (;;) {
            const standing = await statusOf(pane, where, goneConfirm);

            if (standing === null || standing === "idle" || standing === "done") break;
            if (!asksFirst && residentReading(lines(path).slice(from), execution).state !== "working") break;

            // A question the winding down puts is put to whoever answers this send's questions, as
            // during the send.
            if (asksFirst && standing !== herdrSilent) await questions.look(standing);

            seen = await readOn(seen);
            await Bun.sleep(everyMs);
          }
        }

        await readOn(seen);

        ending = "cancelled";
        return { outcome: "stopped", screen: await keptScreen(doorWords.screens.stopped, await screenOf(pane, where)) };
      }

      // Past its clock the send's caller is asked about it, and only the caller's cut ends it; a policy
      // that fails or says nothing leaves the send going, asked again after the clock's own length.
      if (askAt !== null && Date.now() >= askAt && options.overtime !== undefined && options.sendMs !== undefined) {
        seen = await readOn(seen);
        const last = lastActivityOf(lines(path), from);
        const clockMs = options.sendMs;
        const answer = await options.overtime({ startedAt: promptedAt, boundMs: clockMs, lastActivityAt: last.at, lastActivity: last.what }).catch(async (error: unknown): Promise<OvertimeAnswer> => {
          await options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.overrun_unasked, { why: error instanceof Error ? error.message : String(error) }) });

          return { cut: false, askAgainAt: Date.now() + clockMs };
        });

        if (answer.cut) {
          await readOn(seen);

          if (resident !== null) await interruptProgram(resident.place, pane, options.interrupt ?? escapeInterrupt, where);

          ending = "timeout";
          return { outcome: "overran", screen: await keptScreen(doorWords.screens.overran, await screenOf(pane, where)) };
        }

        askAt = Math.max(answer.askAgainAt, Date.now() + 1);
      }

      // The program is read before herdr, so a program gone ends the send while herdr does not answer as
      // well; a record that closed the send meanwhile is read as it stands.
      if (programGone()) {
        if (sendClosedSince(lines(path), answerFrom)) break;

        await readOn(seen);

        ending = "exited";
        return lostProgram();
      }

      const now = await statusOf(pane, where, goneConfirm);

      if (now === null) {
        // Gone mid-send, as herdr has said look after look, which is somebody closing it rather than
        // anything the run said. What it had written is already in the record and in the log.
        await readOn(seen);

        ending = "cancelled";
        return { outcome: "vanished", screen: "the pane went away while the send was running" };
      }

      // Herdr said nothing either way: the record is read on and herdr asked again, here and on a work
      // node whose link is down, until herdr answers; a silence ends nothing (docs/work-nodes.md, 「When a
      // node drops」).
      if (now === herdrSilent) {
        if (silentSince === null) {
          silentSince = Date.now();
          await options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.herdr_silent, { cause: String(silenceCause) }) });
        }

        seen = await readOn(seen);
        await Bun.sleep(everyMs);
        continue;
      }

      // The silence's end is written as its start was, so the newest line of the job does not go on
      // saying herdr is silent (`docs/agent-control.md`, 「A silence is written down where it begins
      // and where it ends」).
      if (silentSince !== null) {
        await options.log?.write({ kind: "note", text: fillMarks(doorWords.notes.herdr_back, { seconds: String(Math.round((Date.now() - silentSince) / 1_000)), state: String(now) }) });
        silentSince = null;
      }

      // Everything the record has gained since the last look, handed on as it arrives. The lines
      // are the same shape the stream's were, so what reads them is what always read them.
      seen = await readOn(seen);
      await recordChildren();

      if (now === "working") {
        worked = true;
      }

      // The plugin offer is no question of the send's: it is declined from the screen ahead of any
      // question put to a person, and the watching waits for its answer to clear it. One its answers did
      // not clear is left to the questions.
      if (now === "blocked" && offers.typed < screenAnswers) {
        const offer = await screenOf(pane, where);

        if (pluginOfferKeys(offer) !== null) {
          if ((offers.at === null || Date.now() - offers.at >= (options.redrawMs ?? redrawMs)) && await answerOwn(pane, offer, false, where, options.log ?? null)) {
            offers.typed += 1;
            offers.at = Date.now();
          }

          await Bun.sleep(everyMs);
          continue;
        }
      }

      await questions.look(now);

      // Words owed after a refusal the screen could not carry go in once the run is back at rest,
      // and the send goes on: what it does with them is still this send's work.
      if ((now === "idle" || now === "done") && questions.owed !== null) {
        await checkLaunch();
        // Typed into a program at rest, the words are a prompt of their own, and the run's all the same.
        if (resident !== null) handPlaceRun(resident.place);
        // A chat's send is told the refusal as its one line; a job's keeps the words as they were given.
        const owed = options.line === "chat" ? chatLine(fillMarks(doorWords.chat.refused, { what: questions.owed }), Date.now()) : questions.owed;
        const told = await promptWithLead(pane, lead, owed, where);

        questions.paid();

        if (!told.ok && resident !== null) handPlaceRun(resident.place, false);

        if (told.ok) {
          answerFrom = lines(path).length;
          worked = false;
          await Bun.sleep(everyMs);
          continue;
        }
      }

      // Over when it has come back to rest having done something. Seeing it at work is one way to
      // know that, and the record is the other: a send short enough to start and finish between
      // two looks is never seen working, but it has written its answer, and an answer after the
      // point this send began is not something the idle before the prompt can have.
      if ((now === "idle" || now === "done") && (worked || answeredSince(lines(path), answerFrom))) {
        break;
      }

      // Back at rest, never seen at work and with no answer: a prompt the program took and closed with
      // nothing to say is over once the record closes a send after it, and a command of the program's own
      // once the record has grown past it. Until then it is waited on, since a look can read the program
      // at rest before it has started on the words.
      if ((now === "idle" || now === "done") && !worked && (options.prompt.startsWith("/") ? lines(path).length > answerFrom : sendClosedSince(lines(path), answerFrom))) {
        break;
      }

      // Only while it is working. A word pushed at an agent that has not started is a word the
      // send's own prompt has not reached yet, and one pushed after it has stopped belongs to the
      // next send rather than this one.
      if (options.aside !== undefined && now === "working") {
        await options.aside(async (text) => {
          await guardPanePrompt();

          return pushWord(text);
        });
      }

      await Bun.sleep(everyMs);
    }

    // At rest is not over. The record says when a send is: its closing line comes after the last of
    // the answer's words, and an answer read before it can be missing all of them. The send is waited on
    // until that line, or the marker of an interruption, is in the record; a command of the program's own
    // writes no such line.
    if (!options.prompt.startsWith("/")) {
      while (!sendClosedSince(lines(path), answerFrom) && residentReading(lines(path).slice(answerFrom), execution).state !== "interrupted" && !await cancelled()) {
        // A program gone before the line comes writes nothing more.
        if (programGone()) {
          lostAfterRest = true;
          break;
        }

        if (await statusOf(pane, where, goneConfirm) === null) break;

        seen = await readOn(seen);
        await Bun.sleep(everyMs);
      }
    }

    // A program gone with nothing of an answer written is the send's ending; one that answered is read as
    // its record stands.
    if (lostAfterRest && !answeredSince(lines(path), answerFrom) && !sendClosedSince(lines(path), answerFrom)) {
      await readOn(seen);

      ending = "exited";
      return lostProgram();
    }

    // A resident program holds on to what it was handed and takes it as a send of its own once the
    // send it was in has ended, so the round is over only once nothing it was handed is still queued
    // and every send it owes has written its end (「Words that arrive while a send is working」).
    // A send that answered nothing owes nothing more, and is read below as the silent send it is.
    // The count can expect a send the program will never write — a notice it kept once of two queued —
    // so the round is also over where the program reads at rest on two looks in a row, its record
    // unchanged between them and its last line of the main conversation the line that closes a send;
    // the wait ends there and says what the count still expected.
    if (resident !== null && answeredSince(lines(path), from)) {
      let restingAt: number | null = null;

      while (!await cancelled()) {
        const round = lines(path).slice(from);

        if (residentReading(round, execution).state !== "working") break;

        seen = await readOn(seen);

        const now = await statusOf(pane, where, goneConfirm);

        if (now === null) break;

        const resting = (now === "idle" || now === "done") && closesOnEnd(round);

        if (resting && restingAt === round.length) {
          const { queued, owed } = residentSendsOwed(round);
          const ended = round.filter((record) => record.type === "system" && record.subtype === "turn_duration").length;

          await options.log?.write({
            kind: "note",
            text: fillMarks(doorWords.notes.quiet, { queued: String(queued), owed: String(owed), ended: String(ended) }),
          });
          break;
        }

        restingAt = resting ? round.length : null;
        await Bun.sleep(everyMs);
      }
    }

    await readOn(seen);

    // The round is read to its end, so no word of it is still to arrive, and a mark left by a word
    // whose submit never came would take the next person's line for the bot's.
    if (resident !== null) handPlaceRun(resident.place, false);

    const records = lines(path);

    // Back at rest with nothing written: whatever it did, there is no answer here to read, and a
    // send counted as answered on that would record a session that does not exist. The screen goes
    // with it, since the likeliest reason is something the CLI is saying there — a transcript it
    // was told not to keep, most of all.
    if (!answeredSince(records, from)) {
      return { outcome: "silent", screen: await keptScreen(doorWords.screens.silent, await screenOf(pane, where)) };
    }

    await recordChildren();
    const read = readSend(records, from);

    // The CLI writes its own error into the record in the answer's place, so an answer that is one
    // is not an answer: a usage limit read as a job's report would close the job on it.
    if (read.error !== null) {
      return { outcome: "errored", error: read.error };
    }

    if (resident !== null) {
      // The program stays up, so what the send cost is its status line's running total after the
      // send less the total before it, with the account's windows beside it (「What a resident send
      // reads」). A reading that does not come keeps what the record says, with no price.
      // The send ended where its Stop hook says, and the reading that follows comes about a second after.
      const stoppedAt = readHooks(resident.place).findLast((hook) => endsSend(hook.kind) && hook.at >= promptedAt)?.at ?? Date.now();
      const around = await statusAfterSend(resident.place, promptedAt, stoppedAt, {
        standing: () => programAlive(resident.place) !== null,
        pollMs: everyMs,
        sessionId: options.sessionId,
      });
      // The windows are the login's that made the reading, named by the reading itself — never the
      // login the caller meant to use — and a reading that names no registered login is written
      // under nobody.
      const wrote = around.login === null ? null : accountOfLogin(await claudeAccounts(archive), around.login);
      const figures = statusFigures(around.before, around.after);
      const spend = figures.money !== null && read.spend.length === 1 ? read.spend.map((row) => ({ ...row, cost: figures.money as number })) : read.spend;
      // The answer is built out of every send the round spanned.
      const round = residentReading(records.slice(from), execution).reply;
      const spanned = round.text;

      await closeRow("exited");
      return {
        outcome: "answered",
        reply: {
          ...replyOf(read, options.sessionId, spend),
          text: spanned === "" ? read.text : spanned,
          sessionUsage: wrote === null ? null : figures.sessionUsage,
          windows: wrote === null ? [] : figures.windows,
          contextRatio: figures.contextRatio,
          ...await loginAnswered(wrote),
          contextTokens: figures.contextTokens ?? read.contextTokens,
          ...(round.answers === undefined ? {} : { answers: round.answers }),
        },
        records: records.length,
      };
    }

    // What the run cost is written by the CLI as its process ends, so the pane is closed first and
    // the record watched for that line until it comes or herdr says the pane is gone, then read once
    // more. A run whose account never comes keeps what its own lines say, with no price.
    await closePane(pane, where);

    const spend = await accountOf(path, records.length, () => paneStanding(pane, where).then((evidence) => evidence !== "absent"), everyMs);

    await closeRow("exited");
    return {
      outcome: "answered",
      reply: { ...replyOf(read, options.sessionId, spend ?? read.spend), ...await loginAnswered(null) },
      records: records.length,
    };
  } catch (error) {
    // A send thrown out of is not a send that exited: whatever it was doing was cut off, and the
    // row must not read as a clean ending because the throw happened to arrive first.
    ending = "cancelled";
    throw error;
  } finally {
    // A question still being put is about a pane that is going away.
    questions.withdraw();

    if (resident !== null) {
      // The program and its pane stay for the next send; the run it was ends here, and the place
      // says so to the program's status line.
      endPlaceRun(resident.place);

      if (execution.endedAt === null) await closeRow(attemptedPrompt ? ending : "launch-error");

      await recorded("the child runs' rows", async () => native.finish());

      // A label that named the run goes back to what the agent is, once the row is closed.
      const home = options.home as AgentHome;

      if (home.resting !== undefined && home.resting !== home.label) {
        await relabelHome(home, home.resting, pane, where).catch(async () => undefined);
      }
    } else {
    // Close before archive writes: a broken archive must not strand the CLI.
    await closePane(pane, where);
    if (execution.endedAt === null) {
      // The pane is the CLI, so what herdr says about the pane is what it says about the send's
      // process — asked here for its own answer rather than inferred from the close above, since a
      // close herdr refused and a close herdr never heard look the same from this side.
      const settled = paneSendEnding(attemptedPrompt, ending, attemptedPrompt ? await paneStanding(pane, where) : "absent");
      execution.state = settled.state;
      // The durable half goes down before the archive's, so a collector killed between the two
      // leaves the reconciler the cause rather than only the absence.
      if (settled.ended && settled.state !== "unknown") publishEnvelope(execution.id, { owner, cause: settled.state });
      if (settled.ended) execution.endedAt = Date.now();
      await saveRow();
    }
    await recorded("the child runs' rows", async () => native.finish());
    }
  }
}

export type PaneSendEnd = "exited" | "timeout" | "cancelled";

/**
 * What herdr says about a pane when its send is over. Three answers, not two: the pane is gone,
 * the pane is still there, or herdr said nothing at all. Only the first is a process gone. The
 * other two both leave the row open, and they are kept apart because they are different facts —
 * one is a run that may still be working, the other is a question nobody answered.
 */
export type PaneEvidence = "absent" | "present" | "unanswered";

/**
 * What a pane send's execution row says once its own collector has closed the pane. A send that
 * never got its prompt did not launch; one whose pane herdr answers is gone has ended the way the
 * collector read; one whose pane herdr still holds, and one herdr does not answer about, stay
 * unknown and keep their owner alive.
 */
export function paneSendEnding(attemptedPrompt: boolean, ending: PaneSendEnd, pane: PaneEvidence): { state: PaneSendEnd | "launch-error" | "unknown"; ended: boolean } {
  if (!attemptedPrompt) return { state: "launch-error", ended: true };
  return pane === "absent" ? { state: ending, ended: true } : { state: "unknown", ended: false };
}

// What herdr says about a pane. Asked after the collector has closed it, so the ordinary answer is
// that it is gone. A refused or unreachable call is not an absent pane and is not a present one
// either; it is the third answer.
async function paneStanding(pane: string, where: { socket?: string } = {}): Promise<PaneEvidence> {
  try {
    const listed = await paneListed(pane, where);
    if (listed === null) return "unanswered";
    return listed ? "present" : "absent";
  } catch {
    return "unanswered";
  }
}

// The envelope a pane send keeps beside the supervised path's, under the same executions root.
//
// A collector cannot write anything at the moment it is killed, so what a killed collector leaves
// behind has to have been written before it died. This is that: one file, written when the pane
// opens with the identity of the collector that owns the row, and written again when the send ends
// with how it ended. The reconciler reads both halves — the owner to say whose death left the row
// standing, the cause to close it with what the collector actually read rather than with a guess
// drawn from the pane's absence. It carries no exit code, because a pane send's CLI is the pane's
// own process and its collector never sees one.
export interface PaneSendEnvelope {
  owner: { pid: number; birth: string | null };
  cause?: PaneSendEnd | "launch-error";
}

/** The envelope's file, named where it is written so that whatever reads it reads one name. */
export const PANE_ENVELOPE = "collector.json";

function processBirth(pid: number): string | null {
  try { return readFileSync(`/proc/${pid}/stat`, "utf8").split(") ").at(-1)!.split(" ")[19] ?? null; } catch { return null; }
}

// Written whole or not at all: a reader that catches this half-way through must see the old file
// or no file, never half a JSON document.
export function publishEnvelope(id: string, value: PaneSendEnvelope): void {
  const directory = join(dataRoot(), "executions", id);
  const path = join(directory, PANE_ENVELOPE);
  try {
    mkdirSync(directory, { recursive: true, mode: 0o700 });
    writeFileSync(`${path}.new`, JSON.stringify(value), { mode: 0o600 });
    renameSync(`${path}.new`, path);
  } catch (error) {
    // The envelope is evidence for afterwards, never the send's own path. A machine that cannot
    // write it still runs the send; what it loses is the account of an abnormal death.
    console.error("pane execution envelope:", error);
  }
}

// The record as records, read off the file the CLI is appending to. A last line that is not JSON
// yet is a line still being written, and it is passed over rather than waited for — the next look
// will have the whole of it.
export function lines(path: string): TranscriptRecord[] {
  return transcriptRecords(path) as TranscriptRecord[];
}

// What the run said and did since the last look, in the shape a stream would have said it. The
// record's assistant and user lines are the stream's assistant and user events, so handing the
// whole record over gives the log, the job's spans and the Claude Workflow trail all at once. In
// particular, a user record's `toolUseResult` stands beside `message`, and reducing the record to
// those two fields would throw away the only structured evidence some file tools leave.
export function newLines(records: TranscriptRecord[], from: number): string {
  const fed = records
    .slice(from)
    .filter((record) => record.type === "assistant" || record.type === "user")
    .map((record) => JSON.stringify(record))
    .join("\n");

  return fed === "" ? "" : `${fed}\n`;
}

async function report(path: string, from: number, log: RunLog | null, onLine?: (line: string) => void): Promise<number> {
  const records = lines(path);

  // What the record gained is handed on line by line in the stream's own shape, which is the shape a
  // record line has, so whoever draws a run's progress reads a send in a pane as it reads a stream.
  if (onLine !== undefined) {
    for (const record of records.slice(from)) onLine(JSON.stringify(record));
  }

  if (log !== null) {
    const fed = newLines(records, from);

    if (fed !== "") {
      await log.feed(new TextEncoder().encode(fed));
    }
  }

  return records.length;
}

// What a run cost, out of the account line its CLI wrote as it ended.
//
// The line states the whole session's running total — a resumed session's line carries every
// process before it — so what this run spent is its line less the last one written before the run
// began. A model whose total did not move was not used by this run. A process is one pane and a pane
// is one send, so the difference is the send's. Nothing is returned where no line was written after
// the run began, or where it names no model at all.
export function spendSince(records: TranscriptRecord[], from: number): ModelSpend[] | null {
  const accounts = records.map((record, at) => ({ record, at })).filter((one) => one.record.type === "cost-state");
  const after = accounts.filter((one) => one.at >= from).at(-1)?.record.modelUsage;
  const before = accounts.filter((one) => one.at < from).at(-1)?.record.modelUsage ?? {};

  if (after === undefined) {
    return null;
  }

  const moved: Record<string, ClaudeModelUsage> = {};

  for (const [model, total] of Object.entries(after)) {
    const earlier = before[model] ?? {};
    const less = (name: keyof ClaudeModelUsage) => Math.max(0, (total[name] ?? 0) - (earlier[name] ?? 0));
    const usage = {
      inputTokens: less("inputTokens"),
      outputTokens: less("outputTokens"),
      cacheReadInputTokens: less("cacheReadInputTokens"),
      cacheCreationInputTokens: less("cacheCreationInputTokens"),
      costUSD: less("costUSD"),
    };

    if (Object.values(usage).some((value) => value > 0)) {
      moved[model] = usage;
    }
  }

  return Object.keys(moved).length === 0 ? null : claudeSpendOf(moved);
}

// The record's account line written after `from`, waited for while `standing` says the program that
// writes it may still do so, and read once more after it no longer may.
async function accountOf(path: string, from: number, standing: () => Promise<boolean>, everyMs: number): Promise<ModelSpend[] | null> {
  for (;;) {
    const written = (): boolean => lines(path).slice(from).some((record) => record.type === "cost-state");

    if (written()) return spendSince(lines(path), from);

    if (!await standing()) return written() ? spendSince(lines(path), from) : null;

    await Bun.sleep(Math.min(everyMs, 100));
  }
}

function replyOf(send: ReturnType<typeof readSend>, sessionId: string, spend: ModelSpend[]): AgentReply {
  return {
    mode: "claude-code",
    model: send.model,
    effort: send.effort,
    text: send.text,
    sessionId,
    // A record states what one request carried, never a share of a window, so the ratio is left
    // to whoever knows the window rather than worked out from a number that is not one.
    contextRatio: null,
    contextTokens: send.contextTokens,
    // The account's windows are nowhere in a record. Absent is the truthful answer; a zero here
    // would read as a quota that is empty.
    sessionUsage: null,
    windows: [],
    spend,
    liveTasks: send.liveTasks,
    workflows: send.workflows,
  };
}

// Whether a program ended for a reset is standing again: its place's record naming a different
// process from the one just ended. The record is what says so, since a pane whose program is gone
// can still read as it did a moment before, and a prompt put in then would reach nothing. It is waited
// for until the place names the new process, and a send cancelled while it waits stops here.
async function programStoodAgain(
  place: string,
  was: { pid: number; startedAt: number } | null,
  within: { everyMs: number; stop: () => Promise<boolean> },
): Promise<boolean> {
  for (;;) {
    const now = readRunning(place);

    if (now !== null && (was === null || now.pid !== was.pid || now.startedAt !== was.startedAt)) return true;
    if (await within.stop()) return false;

    await Bun.sleep(within.everyMs);
  }
}

// Whether a prompt put into a pane was submitted: the program's record gained a prompt of a person's
// after the point the send began, or the pane went to work, within one submit span; `unsent` says the
// span passed without either, and is the pace for pressing `enter` again. Any other line is not the
// prompt — a program resuming its session writes lines of its own as it comes up, and a pane that has
// only just come up can still read at rest from the program before it. `working` says the pane was seen
// at work, which the send's watching counts as its own look. A pane that has gone, or one stopped on a
// question, counts as taken, so the send's own watching reads what it is doing and says so.
async function promptTaken(
  pane: string,
  path: string,
  from: number,
  where: { socket?: string },
  timing: { waitMs: number; everyMs: number },
): Promise<"working" | "taken" | "unsent"> {
  const by = Date.now() + timing.waitMs;

  for (;;) {
    if (promptedSince(lines(path), from)) return "taken";

    const now = await statusOf(pane, where);

    if (now === "working") return "working";
    if (now === null || now === "blocked") return "taken";
    if (Date.now() >= by) return "unsent";

    await Bun.sleep(timing.everyMs);
  }
}

// The status a look reads when herdr answered none of it: no word on the pane either way, which is
// neither a pane at work nor a pane gone (`docs/agent-control.md`, 「A pane is gone only on herdr's
// own word」). A caller that only compares against the statuses it waits for reads it as neither.
export const herdrSilent = "herdr-silent";

// How a pane found missing is confirmed gone: looks in a row, each herdr answering without it.
const goneLooks: number = declaredRun.gone_looks;
const goneGapMs: number = declaredRun.gone_gap_ms;

// Why herdr last failed to answer a look, as its call said — a socket it would not take, a connection
// that closed — so a send that meets the silence can write down what it was.
let silenceCause = "";

// One look: what the agent in the pane is doing, null where herdr answered that the pane is not
// there, or herdr's silence where it answered neither question.
async function lookAt(pane: string, where: { socket?: string }): Promise<string | null> {
  const answer = await listCall<{ agents: { pane_id?: string; agent_status?: string }[] }>("agent.list", where);

  if (!answer.ok) {
    silenceCause = `agent.list: ${answer.error.code}: ${answer.error.message}`;
    return herdrSilent;
  }

  const found = answer.result.agents.find((agent) => agent.pane_id === pane);

  if (found !== undefined) {
    return found.agent_status ?? "unknown";
  }

  // A pane with no agent detected in it yet is not a pane that has gone: the CLI is still drawing
  // itself. A pane herdr no longer lists at all is.
  const listed = await paneListed(pane, where);

  if (listed === null) {
    silenceCause = "pane.list did not answer";
    return herdrSilent;
  }

  return listed ? "unknown" : null;
}

// What the agent in a pane is doing; null only where herdr has said, look after look, that the pane
// is not there; `herdrSilent` where herdr did not answer.
export async function statusOf(
  pane: string,
  where: { socket?: string } = {},
  confirm: { looks?: number; gapMs?: number } = {},
): Promise<string | null> {
  let now = await lookAt(pane, where);

  for (let look = 1; now === null && look < (confirm.looks ?? goneLooks); look += 1) {
    await Bun.sleep(confirm.gapMs ?? goneGapMs);
    now = await lookAt(pane, where);
  }

  return now;
}

// One of a look's list calls. A refusal or a broken connection is herdr's answer as it stands.
function listCall<T>(method: "agent.list" | "pane.list", where: { socket?: string }): Promise<HerdrAnswer<T>> {
  return herdrCall<T>(method, {}, where);
}

// Whether herdr lists a pane, or nothing where it did not answer.
async function paneListed(pane: string, where: { socket?: string }): Promise<boolean | null> {
  const answer = await listCall<{ panes: { pane_id?: string }[] }>("pane.list", where);

  return answer.ok ? answer.result.panes.some((one) => one.pane_id === pane) : null;
}

// Keys pressed in a pane, as a person at its keyboard would.
function sendKeys(pane: string, keys: string[], where: { socket?: string }): Promise<HerdrAnswer<unknown>> {
  return herdrCall("pane.send_keys", { pane_id: pane, keys }, where);
}

// Waiting for a pane to be ready to be told something, and keeping what it said while we waited.
//
// The screen is read on every look, not only at the end, because the thing most worth reading is
// said by a run that is about to be gone: told to continue a session the CLI no longer has, it
// prints `No conversation found with session ID: …` and exits inside two seconds. That line is the
// only thing that tells the caller to drop the session it was holding, and a pane that has gone
// can no longer be read — so it is kept as it goes past.
//
// A question it is allowed to answer for itself is answered here, and the wait goes on: the CLI
// takes a few seconds to come up after the answer. It is answered again once an answer has had its
// redraw to take and the question still stands, a counted number of times, because keys typed may not
// reach the program. Any other question, and one still standing once its answers are spent, is handed
// back at once as the blocked program it is.
//
// Nothing else ends the wait: a program that has not drawn itself yet, and a herdr that answers none
// of the looks, are waited out until the program is at rest, its pane is gone, or `check` throws for a
// send cancelled meanwhile. `onSilent` is told where a silence begins.
async function settled(
  pane: string,
  options: {
    until: string[];
    everyMs: number;
    socket?: string;
    answer?: (screen: string) => Promise<boolean>;
    // How long an answer is given to take before the question still standing is answered again.
    answerAgainMs?: number;
    check?: () => void | Promise<unknown>;
    confirm?: { looks?: number; gapMs?: number };
    // Whether the program in the pane is the one the status is about. A status of the program before
    // it is not ready, however it reads.
    drawn?: () => boolean;
    onSilent?: () => void | Promise<unknown>;
  },
): Promise<{ status: string | "gone"; screen: string }> {
  let screen = "";
  let answers = 0;
  let answeredAt: number | null = null;
  let silent = false;

  for (;;) {
    await options.check?.();
    const now = await statusOf(pane, { socket: options.socket }, options.confirm);

    if (now === null) {
      return { status: "gone", screen };
    }

    // Nothing to read off a screen herdr will not answer about; the wait goes on until it answers.
    if (now === herdrSilent) {
      if (!silent) await options.onSilent?.();
      silent = true;

      await Bun.sleep(options.everyMs);
      continue;
    }

    silent = false;

    const seen = await screenOf(pane, { socket: options.socket });

    if (seen.trim() !== "") {
      screen = seen;
    }

    if (options.until.includes(now) && (options.drawn?.() ?? true)) {
      return { status: now, screen };
    }

    if (now === "blocked") {
      const answerDue = answeredAt === null || Date.now() - answeredAt >= (options.answerAgainMs ?? redrawMs);

      if (answers < screenAnswers && answerDue && options.answer !== undefined && await options.answer(seen)) {
        answers += 1;
        answeredAt = Date.now();
      } else if (answerDue) {
        return { status: now, screen };
      }
    }

    await Bun.sleep(options.everyMs);
  }
}

// Answering a question on a pane's screen the line answers itself, where that is the question on it: the
// folder-trust question in a run that trusts its folder, and the plugin offer in every run. The log is
// told, since a question answered without a person is something whoever reads the run afterwards should
// find written down.
async function answerOwn(pane: string, screen: string, trustsFolder: boolean, where: { socket?: string }, log: RunLog | null): Promise<boolean> {
  const trust = trustsFolder ? folderTrustKeys(screen) : null;
  const keys = trust ?? pluginOfferKeys(screen);

  if (keys === null) {
    return false;
  }

  const sent = (await sendKeys(pane, keys, where)).ok;

  if (sent) {
    await log?.write({ kind: "note", text: trust !== null ? doorWords.notes.trusted_folder : doorWords.notes.declined_offer });
  }

  return sent;
}

// A question put to a send's caller, and the answer once it has come.
interface PendingConfirmation {
  asked: PaneConfirmation;
  stop: AbortController;
  answer: ConfirmAnswer | null;
}

// Answering a question in the pane the way the caller decided (`docs/agent-control.md`, 「A
// confirmation in the middle of a send」), and the words still owed to the run where the screen could
// not carry them. The log is told either way, since a question answered by somebody other than the
// person watching is something whoever reads the run afterwards should find written down.
async function answerConfirmation(
  pane: string,
  screen: string,
  asked: PaneConfirmation,
  answer: ConfirmAnswer,
  left: Set<string>,
  where: { socket?: string },
  log: RunLog | null,
): Promise<string | null> {
  const keys = (list: string[]) => sendKeys(pane, list, where);

  if ("leave" in answer) {
    left.add(confirmationKey(asked));
    await log?.write({ kind: "note", text: doorWords.confirm.left_to_person });
    return null;
  }

  if (answer.allow) {
    const moves = asked.kind === "permission" ? choiceKeys(screen, "Yes") : null;

    if (moves === null) {
      left.add(confirmationKey(asked));
      await log?.write({ kind: "note", text: doorWords.confirm.no_allow });
      return null;
    }

    await keys([...moves, "enter"]);
    await log?.write({ kind: "note", text: doorWords.confirm.allowed });
    return null;
  }

  const moves = asked.kind === "permission" ? choiceKeys(screen, "No") : null;

  if (moves !== null && asked.amendable) {
    // The refusal row takes words of its own once `tab` opens it, and those words reach the run in
    // the refused command's place, inside the same send. A line break would send them half typed.
    await keys([...moves, "tab"]);
    await herdrCall("pane.send_text", { pane_id: pane, text: answer.reason.replace(/\s*\n\s*/g, " ") }, where);
    await keys(["enter"]);
    await log?.write({ kind: "note", text: doorWords.confirm.refused_with_reason });
    return null;
  }

  await keys(moves === null ? ["esc"] : [...moves, "enter"]);
  await log?.write({ kind: "note", text: moves === null ? doorWords.confirm.closed : doorWords.confirm.refused });
  return answer.reason;
}

// How many times one answer is typed into a question that stays on the screen after it, before the
// question is left for a person.
const answerTries = 3;

// The questions a send's pane puts to its caller while the send is watched: the one out now, the
// ones left for a person, the answer each question already had, the one last typed in and not yet
// seen gone, and the words a refusal still owes the run where the screen could not carry them. A
// send given no way to ask leaves every question for a person.
class PaneQuestions {
  private asking: PendingConfirmation | null = null;
  private readonly left = new Set<string>();
  // Every answer given in this send, by its question: the same question again is answered with it
  // and never put to the caller a second time.
  private readonly decided = new Map<string, ConfirmAnswer>();
  private typed: { key: string; at: number; tries: number } | null = null;
  private words: string | null = null;

  constructor(
    private readonly pane: string,
    private readonly where: { socket?: string },
    private readonly log: RunLog | null,
    private readonly confirm: ((asked: PaneConfirmation, answeredElsewhere: AbortSignal) => Promise<ConfirmAnswer>) | undefined,
    private readonly redrawMs: number,
  ) {}

  // The words a refusal owes the run, until they have gone in.
  get owed(): string | null {
    return this.words;
  }

  paid(): void {
    this.words = null;
  }

  withdraw(): void {
    this.asking?.stop.abort();
  }

  // Typing an answer into the question on the screen, and remembering it was typed so the next looks
  // can see whether the question went.
  private async answer(screen: string, asked: PaneConfirmation, answer: ConfirmAnswer, tries: number): Promise<void> {
    const key = confirmationKey(asked);

    this.words = (await answerConfirmation(this.pane, screen, asked, answer, this.left, this.where, this.log)) ?? this.words;
    this.typed = this.left.has(key) ? null : { key, at: Date.now(), tries };
  }

  // Whether the answer last typed has been seen through: the question it answered gone from the
  // screen, or stood on past every try and left for a person. Otherwise the look is spent on it —
  // waiting out the redraw, or typing the same answer again.
  private async settleTyped(screen: string, asked: PaneConfirmation | null, key: string): Promise<boolean> {
    const typed = this.typed;

    if (typed === null) {
      return true;
    }

    // A screen not readable yet says nothing either way.
    if (asked === null) {
      return false;
    }

    if (typed.key !== key) {
      await this.typedGone();
      return true;
    }

    // A question just answered can still be on the screen for a look or two.
    if (Date.now() - typed.at < this.redrawMs) {
      return false;
    }

    if (typed.tries >= answerTries) {
      this.left.add(key);
      this.typed = null;
      await this.log?.write({ kind: "note", text: fillMarks(doorWords.confirm.tries, { tries: String(answerTries) }) });
      return false;
    }

    const answer = this.decided.get(key);

    if (answer === undefined) {
      this.typed = null;
      return true;
    }

    await this.log?.write({ kind: "note", text: doorWords.confirm.again });
    await this.answer(screen, asked, answer, typed.tries + 1);
    return false;
  }

  private async typedGone(): Promise<void> {
    await this.log?.write({ kind: "note", text: doorWords.confirm.answered });
    this.typed = null;
  }

  // One look at the pane, in the state herdr reads it in.
  async look(now: string): Promise<void> {
    const confirm = this.confirm;

    if (now === "blocked" && confirm !== undefined) {
      const screen = await screenOf(this.pane, this.where);
      const asked = confirmationOf(screen);
      const key = asked === null ? "" : confirmationKey(asked);
      const asking = this.asking;

      if (asking !== null && asking.answer !== null) {
        const askedKey = confirmationKey(asking.asked);

        this.decided.set(askedKey, asking.answer);
        this.asking = null;

        if (asked !== null && key === askedKey) {
          await this.answer(screen, asked, asking.answer, 1);
        } else {
          await this.log?.write({ kind: "note", text: doorWords.confirm.changed });
        }

        return;
      }

      if (!(await this.settleTyped(screen, asked, key)) || asking !== null || asked === null || this.left.has(key)) {
        return;
      }

      const given = this.decided.get(key);

      if (given !== undefined) {
        await this.log?.write({ kind: "note", text: doorWords.confirm.repeated });
        await this.answer(screen, asked, given, 1);
        return;
      }

      await this.put(screen, asked, confirm);
      return;
    }

    if (this.typed !== null) {
      await this.typedGone();
    }

    if (this.asking !== null) {
      // The pane stopped asking before the answer came: a person answered it where it stands.
      this.asking.stop.abort();
      await this.log?.write({ kind: "note", text: doorWords.confirm.closed_early });
      this.asking = null;
    }
  }

  // Putting a question to the caller and polling on while it decides.
  private async put(screen: string, asked: PaneConfirmation, confirm: (asked: PaneConfirmation, answeredElsewhere: AbortSignal) => Promise<ConfirmAnswer>): Promise<void> {
    const entry: PendingConfirmation = { asked, stop: new AbortController(), answer: null };

    this.asking = entry;
    // A question this reading knows is named by its own first line. One it does not know has
    // no question to name, so the whole of what stood there is kept here and nowhere else.
    await this.log?.write({
      kind: "note",
      text:
        asked.kind === "permission"
          ? fillMarks(doorWords.confirm.stopped_at, { question: asked.text.split("\n").find((row) => row.trim() !== "")?.trim() ?? "" })
          : fillMarks(doorWords.screens.unknown_window, { screen }),
    });
    confirm(asked, entry.stop.signal).then(
      (answer) => {
        entry.answer = answer;
      },
      async (error: unknown) => {
        await this.log?.write({ kind: "note", text: fillMarks(doorWords.confirm.unasked, { why: error instanceof Error ? error.message : String(error) }) });
        entry.answer = { leave: true };
      },
    );
  }
}

// What a person looking at the pane would read. Always the read, never the scroll: the CLI draws
// on the alternate screen, so the host's scrollback is empty however much has happened.
export async function screenOf(pane: string, where: { socket?: string } = {}): Promise<string> {
  const answer = await herdrCall<{ read: { text?: string } }>("pane.read", { pane_id: pane, source: "visible" }, where);

  return answer.ok ? (answer.result.read.text ?? "") : "";
}
