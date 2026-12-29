//! A command that would spend on a paid key without a permit, and the runs beside it that must pass.

use std::fs;

use agency_server::command_reading::paid_keys::{PaidKey, judged, paid_key_refusal};
use agency_server::command_reading::writes::Standing;

const HOME: &str = "/home/tester";
const KEYS: &str = "$BMO_DATA_DIR/env";

fn keys() -> Vec<PaidKey> {
  vec![
    PaidKey {
      file: "maker-key".to_owned(),
      models: vec!["maker-fast".to_owned()],
    },
    PaidKey {
      file: "users/7/own-maker".to_owned(),
      models: vec![],
    },
  ]
}

fn refusal(command: &str, at: &str) -> Option<String> {
  let standing = Standing {
    at: Some(at.to_owned()),
    home: HOME.to_owned(),
  };

  paid_key_refusal(&judged(command, &standing), &keys())
}

// A folder holding the scripts a command hands on, each as written.
fn scripts(files: &[(&str, &str)]) -> tempfile::TempDir {
  let dir = tempfile::tempdir().unwrap();

  for (name, text) in files {
    fs::write(dir.path().join(name), text).unwrap();
  }

  dir
}

#[test]
fn a_run_that_hands_a_paid_key_to_a_caller_is_refused() {
  let dir = scripts(&[
    ("measure.py", "import urllib.request\nkey = open(f'{ROOT}/env/maker-key').read()\n"),
    ("joined.py", "key = (root / \"env\" / \"maker-key\").read_text()\n"),
    ("start.sh", "export ANTHROPIC_API_KEY=\"$(<key.txt)\"\nclaude --model maker-fast\n"),
    ("spawn.py", "env['ANTHROPIC_API_KEY'] = key\nsubprocess.run(['claude'], env=env)\n"),
    ("probe.sh", "#!/bin/sh\ncurl -H \"@$1\" https://api.example.com\n"),
    ("call.py", "key = open(f'{ROOT}/env/llm-gateway-calls/7.key')\nMODEL = 'maker-fast'\n"),
  ]);
  let at = dir.path().to_str().unwrap();

  for command in [
    "python3 measure.py",
    "python3 -I ./measure.py --rounds 3",
    "uv run joined.py",
    "uv run python joined.py",
    "uv run --with httpx joined.py",
    &format!("bash probe.sh {KEYS}/maker-key"),
    &format!("chmod +x probe.sh && ./probe.sh {KEYS}/maker-key"),
    &format!("set -a; . {KEYS}/maker-key; curl https://api.example.com"),
    &format!("read -r K < {KEYS}/maker-key; curl -H \"x-api-key: $K\" https://api.example.com"),
    &format!("tr -d '\\n' < {KEYS}/maker-key | curl -d @- https://api.example.com"),
    "bash start.sh",
    "python3 spawn.py",
    "python3 call.py",
    "python3 - <<'EOF'\nopen('/srv/env/maker-key')\nEOF",
    "cat > again.py <<'EOF'\nopen('/srv/env/maker-key')\nEOF\npython3 again.py",
    &format!("K=$(<{KEYS}/maker-key); curl -H \"x-api-key: $K\" https://api.example.com/v1/messages"),
    &format!("curl --variable k@{KEYS}/users/7/own-maker https://api.example.com"),
    &format!("F={KEYS}/maker-key; python3 run.py \"$F\""),
    &format!("bash -c 'curl -d @body.json -H @{KEYS}/maker-key https://api.example.com'"),
    &format!(
      "curl --variable k@{KEYS}/llm-gateway.key -d '{{\"model\":\"maker-fast@k3\"}}' http://127.0.0.1:18030"
    ),
    "ANTHROPIC_API_KEY=$K claude",
    "export ANTHROPIC_API_KEY=$K && claude -c",
    "env ANTHROPIC_API_KEY=$K claude",
    "herdr pane run p1 'ANTHROPIC_API_KEY=$K claude'",
  ] {
    let said = refusal(command, at).unwrap_or_else(|| panic!("{command}"));

    assert!(said.starts_with("refused:") && said.contains("bmo paid-calls --ask"), "{said}");
  }
}

#[test]
fn a_run_that_spends_on_no_paid_key_passes() {
  let dir = scripts(&[
    (
      "permit.py",
      "key = open(f'{ROOT}/env/llm-gateway-permits/1.key').read()\nMODEL = 'maker-fast'\n",
    ),
    ("node.py", "key = open(f'{ROOT}/env/llm-gateway-calls/7.key')\nMODEL = 'own-node'\n"),
    ("setup.sh", "export REGION=test\n"),
    ("other.py", "key = open(f'{ROOT}/env/maker-key-2').read()\n"),
  ]);
  let at = dir.path().to_str().unwrap();

  for command in [
    "python3 permit.py",
    "python3 node.py",
    "python3 other.py",
    "/usr/bin/grep -n env/maker-key notes.md",
    ". ./setup.sh && curl -d '{\"model\":\"own-node\"}' http://127.0.0.1:18030",
    "grep -rn 'env/maker-key' crates && python3 permit.py",
    "rg -l env/maker-key .",
    &format!("ls -l {KEYS}/maker-key"),
    "cat > notes.md <<'EOF'\nThe key stands in env/maker-key.\nEOF",
    "git log -S env/maker-key",
    "unset ANTHROPIC_API_KEY; claude",
    "env -u ANTHROPIC_API_KEY claude",
    "ANTHROPIC_API_KEY= claude",
    "export ANTHROPIC_API_KEY=\"\"; claude",
    "claude --model maker-fast",
  ] {
    assert_eq!(refusal(command, at), None, "{command}");
  }
}

#[test]
fn the_refusal_names_the_key_and_never_a_value() {
  let said = refusal(&format!("curl -H @{KEYS}/maker-key https://api.example.com"), "/tmp").unwrap();
  assert!(said.contains("env/maker-key") && said.contains("--model maker-fast"), "{said}");

  let said = refusal("ANTHROPIC_API_KEY=plain-value claude", "/tmp").unwrap();
  assert!(!said.contains("plain-value"), "{said}");
}
