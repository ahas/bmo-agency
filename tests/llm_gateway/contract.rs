//! The model gateway's wire contract (docs/own-llm.md, 「The gateway」), asked of the command under test as a
//! run asks it: the gateway started as a process on a free port over a scratch data root, its keys and a
//! scratch store holding the registry, with a stand-in for LiteLLM first on its `PATH` that answers as a
//! child does and writes down how it was started, what it was asked and when it was stopped. The command is
//! the crate's binary, or the one `LLM_GATEWAY_CONTRACT_COMMAND` names.

mod call_keys;
mod cards;
mod litellm;
mod permits;
mod stalls;
mod tables;

use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use axum::response::IntoResponse;
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::postgres::PgConnection;
use sqlx::{Connection, Executor, Row};
use tokio::net::TcpStream;

use crate::support::common::executable;
use crate::support::scratch::Scratch;

const GATEWAY_KEY: &str = "gateway-key-0123456789";

// LiteLLM, standing in: started as the gateway starts it, it writes down its table, port, arguments
// and environment; answers its liveliness path; answers a request for chat or vectors naming a model its
// table holds no entry for 400, as LiteLLM does; streams a chat request carrying `x-standin-stream` back as
// events, `x-standin-count` of them `x-standin-gap` milliseconds apart, ending the stream where it names
// `whole` and holding it open with nothing more where it names `stall`, and writes down its caller going;
// echoes every other request, the model list's and the model information routes' with each name its table
// holds as a model of the list's `data`, named as LiteLLM names it there; answers a request carrying
// `x-standin-busy` busy as many times as it names; holds `/held` open until the test lets it go; holds a
// request carrying `x-standin-before-headers` before it sends any response header and writes that down; ends at
// `/die`; and writes down its stop. A
// `fail-start` file beside it makes it end before it answers.
const STANDIN: &str = r#"
import { appendFileSync, existsSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
const dir = dirname(import.meta.dir);
const args = process.argv.slice(2);
const at = (flag) => args[args.indexOf(flag) + 1];
const config = at("--config");
const table = /config-(\w+)\.yaml$/.exec(config)[1];
const models = JSON.parse(readFileSync(config, "utf8")).model_list.map((entry) => entry.model_name);
const log = (entry) => appendFileSync(join(dir, "children.log"), JSON.stringify({ table, ...entry }) + "\n");
if (existsSync(join(dir, "fail-start"))) {
  log({ event: "failed" });
  process.exit(3);
}
log({ event: "started", args, cwd: process.cwd(), env: process.env, limits: readFileSync("/proc/self/limits", "utf8") });
process.on("SIGTERM", () => {
  if (existsSync(join(dir, "stubborn"))) {
    log({ event: "refused" });
    return;
  }
  log({ event: "stopped" });
  process.exit(0);
});
const busy = new Map();
Bun.serve({
  hostname: "127.0.0.1",
  port: Number(at("--port")),
  idleTimeout: 0,
  async fetch(request) {
    const url = new URL(request.url);
    if (request.headers.get("x-standin-before-headers")) {
      log({ event: "before-headers", table, path: url.pathname });
      await new Promise(() => {});
    }
    if (url.pathname === "/health/liveliness") return new Response("I'm alive!");
    if (url.pathname === "/die") process.exit(1);
    if (url.pathname === "/held") {
      log({ event: "holding" });
      return new Response(new ReadableStream({
        async start(controller) {
          controller.enqueue(new TextEncoder().encode(`${table}-first;`));
          while (!existsSync(join(dir, `release-${table}`))) await Bun.sleep(20);
          controller.enqueue(new TextEncoder().encode(`${table}-second`));
          controller.close();
        },
      }));
    }
    const body = await request.text();
    if (request.method === "POST" && ["/v1/chat/completions", "/chat/completions", "/v1/embeddings", "/embeddings", "/v1/messages"].includes(url.pathname)) {
      let named;
      try { named = JSON.parse(body).model; } catch {}
      if (typeof named === "string" && !models.includes(named)) {
        return Response.json(
          { error: { message: `Invalid model name passed in model=${named}` } },
          { status: 400, headers: { "x-standin": table } },
        );
      }
    }
    // A Messages answer whose one text block writes four bytes at a time, held open after its first delta until
    // the release file stands.
    if (request.headers.get("x-standin-messages")) {
      const event = (data) => new TextEncoder().encode(`event: ${data.type}\ndata: ${JSON.stringify(data)}\n\n`);
      return new Response(new ReadableStream({
        async start(controller) {
          controller.enqueue(event({ type: "message_start", message: { id: "m-1" } }));
          controller.enqueue(event({ type: "content_block_start", index: 0, content_block: { type: "text", text: "" } }));
          controller.enqueue(event({ type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "abcd" } }));
          controller.enqueue(event({ type: "content_block_delta", index: 0, delta: { type: "text_delta", text: "efgh" } }));
          while (!existsSync(join(dir, "release-messages"))) await Bun.sleep(20);
          controller.enqueue(event({ type: "content_block_stop", index: 0 }));
          controller.enqueue(event({ type: "message_stop" }));
          controller.close();
        },
      }), { headers: { "content-type": "text/event-stream; charset=utf-8", "x-standin": table } });
    }
    const stream = request.headers.get("x-standin-stream");
    if (stream) {
      const gap = Number(request.headers.get("x-standin-gap") ?? 0);
      const count = Number(request.headers.get("x-standin-count") ?? 0);
      let ended = false;
      const gone = () => {
        if (!ended) {
          ended = true;
          log({ event: "cancelled", stream });
        }
      };
      request.signal.addEventListener("abort", gone);
      return new Response(new ReadableStream({
        async start(controller) {
          for (let at = 0; at < count; at++) {
            if (at > 0) await Bun.sleep(gap);
            controller.enqueue(new TextEncoder().encode(`data: ${at}\n\n`));
          }
          if (stream === "whole") {
            ended = true;
            controller.close();
          }
        },
        cancel: gone,
      }), { headers: { "content-type": "text/event-stream; charset=utf-8", "x-standin": table } });
    }
    // `x-standin-busy: <key>:<times>` answers 429 the first times a request carrying that key is asked, with a
    // retry-after of no seconds, and writes each ask down with the model its body names.
    const busyAsk = request.headers.get("x-standin-busy");
    if (busyAsk) {
      const [key, times] = busyAsk.split(":");
      const seen = (busy.get(key) ?? 0) + 1;
      busy.set(key, seen);
      let model = null;
      try { model = JSON.parse(body).model; } catch {}
      log({ event: "busy-asked", key, seen, model });
      if (seen <= Number(times)) {
        return new Response("busy", { status: 429, headers: { "retry-after": "0", "x-standin": table } });
      }
    }
    const named = { "/v1/models": "id", "/model/info": "model_name", "/model_group/info": "model_group" }[url.pathname];
    const listed = named ? { data: [...new Set(models)].map((name) => ({ [named]: name })) } : {};
    return Response.json(
      { table, method: request.method, path: url.pathname, search: url.search, headers: Object.fromEntries(request.headers), body, ...listed },
      { status: Number(request.headers.get("x-standin-status") ?? 200), headers: { "x-standin": table, "content-encoding": "identity" } },
    );
  },
});
"#;

// A child, standing in, whose every chat request is answered `200` with a stream's headers and then
// nothing, its connection held open; it answers its liveliness path, and writes down its caller going.
const SILENT: &str = r#"
import json, os, select, sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

args = sys.argv[1:]
port = int(args[args.index("--port") + 1])
log_path = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "children.log")

def log(entry):
    with open(log_path, "a") as log_file:
        log_file.write(json.dumps(entry) + "\n")

class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *_):
        pass

    def do_GET(self):
        body = b"I'm alive!"
        self.send_response(200)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def do_POST(self):
        self.rfile.read(int(self.headers.get("content-length", 0)))
        self.send_response(200)
        self.send_header("content-type", "text/event-stream")
        self.send_header("transfer-encoding", "chunked")
        self.end_headers()
        self.wfile.flush()
        while True:
            readable, _, _ = select.select([self.connection], [], [], 60)
            if readable and not self.connection.recv(1):
                log({"event": "cancelled", "stream": "silent"})
                return

log({"event": "started"})
ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()
"#;

// A registration served by two nodes.
const PAIR: &str = "
  INSERT INTO registered_models VALUES ('pair-0-1', 'Pair 0.1', 'pair-model', 32768, 4096, 0, 0, 1, 0);
  INSERT INTO registered_model_addresses VALUES ('pair-0-1', 'alpha', 1, 'http://127.0.0.1:18021/v1/chat/completions', 'alpha-llm.token', 0, NULL);
  INSERT INTO registered_model_addresses VALUES ('pair-0-1', 'bravo', 2, 'http://127.0.0.1:18023/v1/chat/completions', NULL, 0, NULL);
";

// A registration served by one address.
const SINGLE: &str = "
  INSERT INTO registered_models VALUES ('single', 'Single', 'single-model', 65536, 8192, 0, 0, 2, 0);
  INSERT INTO registered_model_addresses VALUES ('single', 'example-node', 1, 'https://llm.example.com/v1/chat/completions', NULL, 0, NULL);
";

fn private(path: &Path, text: &str, mode: u32) {
  std::fs::create_dir_all(path.parent().unwrap()).unwrap();
  std::fs::write(path, text).unwrap();
  std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

fn command() -> Command {
  match std::env::var("LLM_GATEWAY_CONTRACT_COMMAND") {
    Ok(named) if !named.trim().is_empty() => {
      let mut words = named.split_whitespace();
      let mut command = Command::new(words.next().unwrap());
      command.args(words);
      command
    }
    _ => Command::new(crate::support::binary::path("llm-gateway")),
  }
}

struct World {
  dir: tempfile::TempDir,
  store: Scratch,
  gateway: Option<Child>,
  port: u16,
  /// The arbiter's master the gateway is pointed at, where the test stands one.
  master: Option<String>,
  /// The stall span the gateway is told in place of its policy's, in milliseconds, where the test names one.
  stall_ms: Option<u64>,
  /// How long a request before any table waits for one, in place of the policy's, in milliseconds, where the test
  /// names one.
  table_wait_ms: Option<u64>,
  /// How long a call waits for the cost of the one before it, in place of the policy's, in milliseconds.
  cost_wait_ms: Option<u64>,
  /// How long a child asked to end is given to end before it is killed, in place of the policy's, in
  /// milliseconds, where the test names one.
  child_stop_ms: Option<u64>,
  /// How long a stop lets the requests in hand go on before letting the rest go, in place of the policy's, in
  /// milliseconds, where the test names one.
  drain_ms: Option<u64>,
  /// Whether the gateway is started through the world's `live` link, as its unit starts it through the
  /// deploy link, and told no code root.
  linked: bool,
  /// How often the gateway reads the store, in milliseconds.
  beat_ms: u64,
  /// The soft open-file limit the gateway is started with, where the test names one below its hard limit.
  soft_files: Option<u64>,
}

impl World {
  /// A scratch world: the gateway's key and a node's key in place, the stand-in first on the `PATH`,
  /// and a migrated store holding the registrations given.
  async fn new(registry: &str) -> World {
    World::over(Scratch::new().await, registry).await
  }

  async fn over(store: Scratch, registry: &str) -> World {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    private(&root.join("data/env/llm-gateway.key"), &format!("{GATEWAY_KEY}\n"), 0o600);
    private(&root.join("data/env/alpha-llm.token"), "alpha-key\n", 0o600);
    std::fs::create_dir_all(root.join("bin")).unwrap();
    std::fs::write(root.join("bin/standin.ts"), STANDIN).unwrap();
    let wrapper = format!("#!/bin/sh\nexec bun {} \"$@\"\n", root.join("bin/standin.ts").display());
    executable(&root.join("bin/litellm"), &wrapper);
    std::fs::write(root.join("children.log"), "").unwrap();
    let world = World {
      dir,
      store,
      gateway: None,
      port: 0,
      master: None,
      stall_ms: None,
      table_wait_ms: None,
      cost_wait_ms: None,
      child_stop_ms: None,
      drain_ms: None,
      linked: false,
      beat_ms: 100,
      soft_files: None,
    };
    world.write(registry).await;
    world
  }

  /// The world with LiteLLM itself in place of the stand-in, found as the gateway's unit finds it.
  fn on_litellm(self) -> World {
    std::fs::remove_file(self.root().join("bin/litellm")).unwrap();
    self
  }

  /// The world with a child that answers every chat request with a stream's headers and nothing after
  /// them, which Bun cannot stand in for: it holds a stream's headers back until its first byte.
  fn with_silent_child(self) -> World {
    std::fs::write(self.root().join("bin/silent.py"), SILENT).unwrap();
    let wrapper =
      format!("#!/bin/sh\nexec python3 -I {} \"$@\"\n", self.root().join("bin/silent.py").display());
    executable(&self.root().join("bin/litellm"), &wrapper);
    self
  }

  /// The world with a gateway that cuts a streamed answer silent for `ms` milliseconds.
  fn stalling_after(mut self, ms: u64) -> World {
    self.stall_ms = Some(ms);
    self
  }

  /// The world with a gateway that holds a request before any table for `ms` milliseconds at most.
  fn waiting_for_a_table(mut self, ms: u64) -> World {
    self.table_wait_ms = Some(ms);
    self
  }

  /// The world with a gateway that gives a child asked to end `ms` milliseconds before it kills it.
  fn killing_a_child_after(mut self, ms: u64) -> World {
    self.child_stop_ms = Some(ms);
    self
  }

  /// The world with a gateway whose stop lets the requests in hand go on for `ms` milliseconds before letting
  /// the rest go.
  fn draining_after(mut self, ms: u64) -> World {
    self.drain_ms = Some(ms);
    self
  }

  /// The world whose gateway reads the store once as it starts and not again within any test's span, so
  /// what is written after that reading reaches it only by a lookup of its own.
  fn reading_the_store_once(mut self) -> World {
    self.beat_ms = 3_600_000;
    self
  }

  /// The world whose gateway is started with a soft open-file limit of `files`, its hard limit unchanged.
  fn with_soft_open_file_limit(mut self, files: u64) -> World {
    self.soft_files = Some(files);
    self
  }

  /// The world whose gateway serves the members given, as the deployment's members file names them.
  fn with_members(self, members: Value) -> World {
    private(&self.folder().join("members.json"), &members.to_string(), 0o600);
    self
  }

  /// The world whose gateway is started through its `live` link, which stands on the tree named.
  fn started_through_the_link_at(mut self, tree: &str) -> World {
    self.linked = true;
    self.point_live_at(tree);
    self
  }

  /// A tree as a release lays it: the launcher under `bin/` and the repository's hooks, with the role
  /// hook ending in the line given, so two trees' hooks differ.
  fn lay_tree(&self, tree: &str, last_line: &str) {
    let at = self.root().join("trees").join(tree);
    let hooks = at.join("crates/llm-gateway/hooks");
    std::fs::create_dir_all(at.join("bin")).unwrap();
    std::fs::create_dir_all(&hooks).unwrap();
    std::os::unix::fs::symlink(crate::support::binary::path("llm-gateway"), at.join("bin/llm-gateway"))
      .unwrap();
    let own = Path::new(env!("CARGO_MANIFEST_DIR")).join("crates/llm-gateway/hooks");
    for hook in std::fs::read_dir(own).unwrap() {
      let hook = hook.unwrap();
      if hook.path().extension().is_some_and(|extension| extension == "py") {
        std::fs::copy(hook.path(), hooks.join(hook.file_name())).unwrap();
      }
    }
    let role = hooks.join("roles.py");
    let text = std::fs::read_to_string(&role).unwrap();
    std::fs::write(role, format!("{text}\n{last_line}\n")).unwrap();
  }

  /// The `live` link put on the tree named, in one step as a deployment flips its link.
  fn point_live_at(&self, tree: &str) {
    let next = self.root().join("live.next");
    std::os::unix::fs::symlink(self.root().join("trees").join(tree), &next).unwrap();
    std::fs::rename(next, self.root().join("live")).unwrap();
  }

  fn root(&self) -> &Path {
    self.dir.path()
  }

  fn folder(&self) -> PathBuf {
    self.root().join("data/llm-gateway")
  }

  async fn write(&self, statements: &str) {
    if statements.trim().is_empty() {
      return;
    }
    let mut store = PgConnection::connect(&self.store.address()).await.unwrap();
    store.execute(statements).await.unwrap();
    store.close().await.unwrap();
  }

  fn spawn(&self) -> Child {
    // The account's own programs come after the stand-in, as on the unit's path.
    let path = format!(
      "{}:{}/.local/bin:{}",
      self.root().join("bin").display(),
      std::env::var("HOME").unwrap_or_default(),
      std::env::var("PATH").unwrap_or_default()
    );
    let log = std::fs::File::create(self.root().join("gateway.log")).unwrap();
    let mut command = if self.linked {
      Command::new(self.root().join("live/bin/llm-gateway"))
    } else {
      let mut command = command();
      command.env("BMO_CODE_ROOT", env!("CARGO_MANIFEST_DIR"));
      command
    };
    // No master but the test's own, filling the cards slot.
    if let Some(master) = &self.master {
      crate::support::attached::filled(&self.root().join("data"), "agency/cards", master);
    }
    command
      .env_remove("LLM_GATEWAY_STALL_MS")
      .env_remove("LLM_GATEWAY_TABLE_WAIT_MS")
      .env_remove("LLM_GATEWAY_CHILD_STOP_MS")
      .env_remove("LLM_GATEWAY_DRAIN_MS")
      .env_remove("LLM_GATEWAY_COST_WAIT_MS")
      .env_remove("BMO_LLM_GATEWAY_MEMBERS");
    // Agency's server is the test's own, named in the world's env file.
    command
      .env_remove("AGENCY_CONTROL_PORT")
      .env_remove("AGENCY_CONTROL_TOKEN")
      .env_remove("AGENCY_CONTROL_TOKEN_FILE");
    // The account service is the world's own stand-in, named in its env file, never the one the worker's environment
    // names.
    command.env_remove("WEB_ADDRESS").env_remove("WEB_TOKEN").env_remove("WEB_TOKEN_FILE");
    if let Some(ms) = self.stall_ms {
      command.env("LLM_GATEWAY_STALL_MS", ms.to_string());
    }
    if let Some(ms) = self.table_wait_ms {
      command.env("LLM_GATEWAY_TABLE_WAIT_MS", ms.to_string());
    }
    if let Some(ms) = self.cost_wait_ms {
      command.env("LLM_GATEWAY_COST_WAIT_MS", ms.to_string());
    }
    if let Some(ms) = self.child_stop_ms {
      command.env("LLM_GATEWAY_CHILD_STOP_MS", ms.to_string());
    }
    if let Some(ms) = self.drain_ms {
      command.env("LLM_GATEWAY_DRAIN_MS", ms.to_string());
    }
    command
      .args(["--port", &self.port.to_string()])
      .env("PATH", path)
      .env("BMO_DATA_DIR", self.root().join("data"))
      .env("BMO_ARCHIVE_URL", self.store.address())
      .env("LLM_GATEWAY_REFRESH_MS", self.beat_ms.to_string())
      .stdin(Stdio::null())
      .stdout(log.try_clone().unwrap())
      .stderr(log)
      .process_group(0);
    if let Some(files) = self.soft_files {
      // SAFETY: getrlimit and setrlimit are async-signal-safe and touch only the child's own limit.
      unsafe {
        command.pre_exec(move || {
          let mut limit = libc::rlimit {
            rlim_cur: 0,
            rlim_max: 0,
          };

          if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) < 0 {
            return Err(std::io::Error::last_os_error());
          }

          limit.rlim_cur = files.min(limit.rlim_max);

          if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) < 0 {
            return Err(std::io::Error::last_os_error());
          }

          Ok(())
        });
      }
    }
    command.spawn().expect("the gateway starts")
  }

  /// The gateway started on a port of its own choosing, read off the line it names it in, so no
  /// other process can take the port between its choosing and its binding.
  async fn start(mut self) -> World {
    self.gateway = Some(self.spawn());
    let ready = Instant::now() + Duration::from_secs(20);
    self.port = loop {
      let heard = self.said().lines().find_map(|line| {
        line
          .strip_prefix("llm-gateway: serving on http://127.0.0.1:")?
          .trim()
          .parse::<u16>()
          .ok()
      });
      if let Some(port) = heard {
        break port;
      }
      assert!(Instant::now() < ready, "the gateway never listened; it said {}", self.said());
      tokio::time::sleep(Duration::from_millis(20)).await;
    };
    self
  }

  fn said(&self) -> String {
    std::fs::read_to_string(self.root().join("gateway.log")).unwrap_or_default()
  }

  /// What the stand-in children wrote down, in order.
  fn children(&self) -> Vec<Value> {
    std::fs::read_to_string(self.root().join("children.log"))
      .unwrap_or_default()
      .lines()
      .map(|line| serde_json::from_str(line).unwrap())
      .collect()
  }

  /// How many child starts the gateway says it gave up: a port another process held, or a child that ended
  /// before it answered.
  fn starts_given_up(&self) -> usize {
    self
      .said()
      .lines()
      .filter(|line| line.contains("LiteLLM starts again on another") || line.contains("did not start"))
      .count()
  }

  fn events(&self, event: &str) -> Vec<Value> {
    self.children().into_iter().filter(|entry| entry["event"] == event).collect()
  }

  fn status(&self) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(self.folder().join("status.json")).ok()?).ok()
  }

  /// The table the gateway serves once it serves one other than `not`.
  async fn serving(&self, not: Option<&str>) -> String {
    self.serving_within(not, wait_bound()).await
  }

  async fn serving_within(&self, not: Option<&str>, bound: Duration) -> String {
    let mut seen = None;
    until_within(&format!("a table other than {not:?} to be served"), bound, || {
      seen = self.status().and_then(|status| status["serving"].as_str().map(str::to_owned));
      seen.is_some() && seen.as_deref() != not
    })
    .await;
    seen.unwrap()
  }

  /// The table the gateway serves once it serves one holding an entry under `name`. A store migrated
  /// while the gateway runs is read as an empty registry first, so the table holding the registrations
  /// written after it follows that one.
  async fn serving_holding(&self, name: &str) -> String {
    let mut seen = None;
    until_within(&format!("a table holding {name} to be served"), wait_bound(), || {
      seen = self.status().and_then(|status| status["serving"].as_str().map(str::to_owned));
      seen
        .as_deref()
        .is_some_and(|table| self.table_names(table).iter().any(|held| held == name))
    })
    .await;
    seen.unwrap()
  }

  /// The model names `table` holds entries under, in its order; none where its file is not written.
  fn table_names(&self, table: &str) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(self.folder().join(format!("config-{table}.yaml"))) else {
      return Vec::new();
    };
    let config: Value = serde_json::from_str(&text).unwrap();
    config["model_list"]
      .as_array()
      .unwrap()
      .iter()
      .map(|entry| entry["model_name"].as_str().unwrap().to_owned())
      .collect()
  }

  /// A request as a caller of the gateway sends it: with the gateway's key as its Bearer unless the
  /// headers name an authorization of their own.
  async fn open(
    &self,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
  ) -> hyper::Response<Incoming> {
    let keyed = format!("Bearer {GATEWAY_KEY}");
    let mut headers = headers.to_vec();
    if !headers.iter().any(|(name, _)| name.eq_ignore_ascii_case("authorization")) {
      headers.push(("authorization", &keyed));
    }
    self.open_bare(method, path, &headers, body).await
  }

  /// A request carrying the headers named and nothing more.
  async fn open_bare(
    &self,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
  ) -> hyper::Response<Incoming> {
    let stream = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
    let (mut sender, connection) =
      hyper::client::conn::http1::handshake(TokioIo::new(stream)).await.unwrap();
    tokio::spawn(connection);
    let mut request = hyper::Request::builder().method(method).uri(path).header("host", "127.0.0.1:18030");
    for (name, value) in headers {
      request = request.header(*name, *value);
    }
    sender
      .send_request(request.body(Full::new(Bytes::from(body.to_owned()))).unwrap())
      .await
      .unwrap()
  }

  async fn ask(
    &self,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
  ) -> (u16, hyper::HeaderMap, String) {
    read_whole(self.open(method, path, headers, body).await).await
  }

  /// Which child answered a plain request.
  async fn answered_by(&self) -> String {
    let (status, headers, body) = self.ask("GET", "/v1/models", &[], "").await;
    assert_eq!(status, 200, "{body}");
    headers["x-standin"].to_str().unwrap().to_owned()
  }

  /// The request records the store holds, in the order they were written.
  async fn recorded(&self) -> Vec<Value> {
    let mut store = PgConnection::connect(&self.store.address()).await.unwrap();
    let rows = sqlx::query(
      "SELECT account, model, run, session, input_tokens, output_tokens, cost_micros FROM gateway_requests \
       ORDER BY id",
    )
    .fetch_all(&mut store)
    .await
    .unwrap();
    store.close().await.unwrap();
    rows
      .iter()
      .map(|row| {
        json!({
          "account": row.get::<Option<i64>, _>("account"),
          "model": row.get::<String, _>("model"),
          "run": row.get::<Option<String>, _>("run"),
          "session": row.get::<Option<String>, _>("session"),
          "inputTokens": row.get::<Option<i64>, _>("input_tokens"),
          "outputTokens": row.get::<Option<i64>, _>("output_tokens"),
          "costMicros": row.get::<i64, _>("cost_micros"),
        })
      })
      .collect()
  }

  /// The request records once the store holds `count` of them.
  async fn recorded_once(&self, count: usize) -> Vec<Value> {
    let bound = Instant::now() + wait_bound();
    loop {
      let recorded = self.recorded().await;
      if recorded.len() >= count {
        return recorded;
      }
      assert!(
        Instant::now() < bound,
        "waited in vain for {count} request records: {recorded:?}\n{}",
        self.said()
      );
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
  }

  fn terminate(&self) {
    unsafe {
      libc::kill(self.gateway.as_ref().unwrap().id() as i32, libc::SIGTERM);
    }
  }
}

/// The wall time and the gateway process's own CPU time of `rounds` runs of `requests` chat requests, each
/// taking its place in its registration's line and answered by the stand-in.
pub(crate) async fn timed_requests(rounds: usize, requests: usize) -> (Vec<Duration>, Vec<Duration>) {
  let world = World::new(PAIR).await.start().await;
  world.serving(None).await;
  let stat = format!("/proc/{}/stat", world.gateway.as_ref().unwrap().id());
  // SAFETY: sysconf reads one configuration value of the system.
  let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
  // utime and stime stand twelfth and thirteenth after the command's closing bracket.
  let cpu = || {
    let text = std::fs::read_to_string(&stat).unwrap();
    let fields: Vec<&str> = text.rsplit_once(')').unwrap().1.split_whitespace().collect();
    let used: u64 = fields[11..13].iter().map(|field| field.parse::<u64>().unwrap()).sum();

    Duration::from_secs_f64(used as f64 / ticks)
  };
  let (mut walls, mut cpus) = (Vec::new(), Vec::new());

  for _ in 0..rounds {
    let (wall, used) = (Instant::now(), cpu());

    for _ in 0..requests {
      let (status, _, body) = world
        .ask("POST", "/v1/chat/completions", &[], r#"{"model":"pair-0-1","messages":[]}"#)
        .await;

      assert_eq!(status, 200, "{body}");
    }

    walls.push(wall.elapsed());
    cpus.push(cpu() - used);
  }

  (walls, cpus)
}

async fn read_whole(answer: hyper::Response<Incoming>) -> (u16, hyper::HeaderMap, String) {
  let (status, headers) = (answer.status().as_u16(), answer.headers().clone());
  let body = answer.into_body().collect().await.unwrap().to_bytes();
  (status, headers, String::from_utf8_lossy(&body).into_owned())
}

impl Drop for World {
  fn drop(&mut self) {
    // The gateway and every child it started, as one process group.
    if let Some(gateway) = &mut self.gateway {
      unsafe {
        libc::kill(-(gateway.id() as i32), libc::SIGKILL);
      }
      let _ = gateway.wait();
    }
  }
}

/// The bound every bounded wait in these checks keeps. The gateway serves a table only after its first
/// beat reads the store, builds the table and its child answers its readiness, which under load takes far
/// longer than a quick machine's seconds; a check keyed to a fixed short span then fails on the clock, not
/// on the contract. `LLM_GATEWAY_CONTRACT_WAIT_MS` names the bound where a run sets one, so a loaded
/// machine can widen it and a quick one narrow it; the default is generous.
fn wait_bound() -> Duration {
  std::env::var("LLM_GATEWAY_CONTRACT_WAIT_MS")
    .ok()
    .and_then(|named| named.trim().parse::<u64>().ok())
    .filter(|ms| *ms > 0)
    .map_or(Duration::from_secs(180), Duration::from_millis)
}

async fn until(what: &str, holds: impl FnMut() -> bool) {
  until_within(what, wait_bound(), holds).await
}

async fn until_within(what: &str, bound: Duration, mut holds: impl FnMut() -> bool) {
  let bound = Instant::now() + bound;
  while !holds() {
    assert!(Instant::now() < bound, "waited in vain for {what}");
    tokio::time::sleep(Duration::from_millis(20)).await;
  }
}

// A refusal for want of the key, as the front answers it: 401 in the OpenAI error shape.
fn assert_refused((status, headers, body): (u16, hyper::HeaderMap, String)) {
  assert_eq!(status, 401, "{body}");
  assert_eq!(headers["www-authenticate"], "Bearer");
  assert_eq!(headers["content-type"], "application/json");
  let error: Value = serde_json::from_str(&body).unwrap();
  assert_eq!(error["error"]["type"], "authentication_error", "{body}");
  assert_eq!(error["error"]["code"], "401", "{body}");
  assert!(error["error"]["message"].as_str().is_some_and(|message| !message.is_empty()), "{body}");
}

// The lines the gateway wrote of a stream it cut.
fn cut_lines(world: &World) -> Vec<String> {
  world
    .said()
    .lines()
    .filter(|line| line.contains("was cut"))
    .map(str::to_owned)
    .collect()
}

// A watch request's header stays at the gateway, and an answer says what it waited on in the line.
#[tokio::test(flavor = "multi_thread")]
async fn an_answer_says_what_its_request_waited_on_and_the_watch_header_goes_no_further() {
  let world = World::new(PAIR).await.start().await;
  world.serving(None).await;
  let asked = r#"{"model":"pair-0-1","messages":[]}"#;
  let waited = |headers: &hyper::HeaderMap| headers["x-bmo-waited-ms"].to_str().unwrap().parse::<u64>();

  let (status, headers, body) =
    world.ask("POST", "/v1/chat/completions", &[("x-bmo-watch", "1")], asked).await;

  assert_eq!(status, 200, "{body}");
  let sent: Value = serde_json::from_str(&body).unwrap();
  assert!(sent["headers"].get("x-bmo-watch").is_none(), "{body}");
  assert!(waited(&headers).is_ok());
  assert_eq!(headers["x-bmo-beside"], "0");

  let streamed = &[("x-standin-stream", "whole"), ("x-standin-count", "1")];
  let (status, headers, body) = world.ask("POST", "/v1/chat/completions", streamed, asked).await;

  assert_eq!(status, 200, "{body}");
  assert!(waited(&headers).is_ok());
  assert_eq!(headers["x-bmo-beside"], "0");
}
