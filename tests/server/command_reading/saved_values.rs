//! A command that would print the data root's saved values, and the readings the refusal names instead,
//! which must pass.

use agency_server::command_reading::saved_values::print_refusal;

const HOME: &str = "/home/tester";

#[test]
fn print_refusal_reads_a_command_that_prints_a_saved_value() {
  for command in [
    "cat /home/tester/.local/share/bmo/data/env/receiver.toml",
    "cat ~/.local/share/bmo/data/env/receiver.toml",
    "head -20 \"$HOME/.local/share/bmo/data/env/web.toml\"",
    "cat ${HOME}/.local/share/bmo/data/secrets/BMO_JOB_TOKEN",
    "cat $BMO_DATA_DIR/env/artifact.token",
    "cat ${BMO_DATA_DIR}/env/web.toml",
    "grep -rn token ~/.local/share/bmo/data/env/",
    "rg -n token $BMO_DATA_DIR/env/web.toml",
    "grep -o 'token.*' $BMO_DATA_DIR/env/artifact.toml",
    "jq .server.token $BMO_DATA_DIR/env/web.toml",
    "sed -n 's/token = //p' $BMO_DATA_DIR/env/web.toml",
    "awk '{print $3}' $BMO_DATA_DIR/env/gate.token",
    "cut -d= -f2 $BMO_DATA_DIR/env/agency.env",
    "cut -f1- $BMO_DATA_DIR/env/agency.env",
    "cut -s -d= -f1 $BMO_DATA_DIR/env/agency.env",
    "cut -f1 -d= $BMO_DATA_DIR/env/agency.env",
    "cut --fields=1 -d= $BMO_DATA_DIR/env/agency.env",
    "strings $BMO_DATA_DIR/env/artifact.token",
    "base64 $BMO_DATA_DIR/env/gate.token",
    "tail -5 $BMO_DATA_DIR/secrets/AGENCY_CONTROL_TOKEN",
    "less ~/.local/share/bmo/data/env/web.toml",
    "diff $BMO_DATA_DIR/env/web.toml /tmp/web.toml",
    "cd $BMO_DATA_DIR/env && cat web.toml",
    "bash -c 'cat $BMO_DATA_DIR/env/web.toml'",
    r#"zsh -c "grep -n token \$BMO_DATA_DIR/env/receiver.toml""#,
    "eval 'cat $BMO_DATA_DIR/env/web.toml'",
    "D=$BMO_DATA_DIR/env; cat $D/web.toml",
    "sudo cat $BMO_DATA_DIR/secrets/BMO_JOB_TOKEN",
    "timeout -k 10 30 cat $BMO_DATA_DIR/env/web.toml",
    "echo $(cat $BMO_DATA_DIR/env/receiver.token)",
    "cat /home/tester/.local/share/bmo/data/env/agency-hooks/supply.token",
  ] {
    assert!(
      print_refusal(command, HOME, None).is_some_and(|refused| refused.starts_with("refused:")),
      "{command}"
    );
  }
}

#[test]
fn print_refusal_lets_through_the_readings_that_answer_without_a_value() {
  for command in [
    "ls -la $BMO_DATA_DIR/env",
    "find $BMO_DATA_DIR/env -name '*.toml'",
    "stat $BMO_DATA_DIR/env/web.toml",
    "wc -l $BMO_DATA_DIR/env/receiver.toml",
    "md5sum $BMO_DATA_DIR/env/web.token",
    "cmp /tmp/a.toml $BMO_DATA_DIR/env/web.toml",
    "bmo saved-keys agency.env",
    "grep -rl token $BMO_DATA_DIR/env",
    "grep -c token $BMO_DATA_DIR/env/web.toml",
    "grep -q token $BMO_DATA_DIR/env/web.toml",
    "rg -l -f /tmp/pats $BMO_DATA_DIR/env",
    "rg --count-matches token $BMO_DATA_DIR/env/web.toml",
    "sed -i s/old/new/ $BMO_DATA_DIR/env/web.toml",
    "cp $BMO_DATA_DIR/env/web.toml /tmp/backup.toml",
    "tar -czf /tmp/settings.tgz -C $BMO_DATA_DIR env",
    "echo PORT=1 > $BMO_DATA_DIR/env/new.env",
    "grep -r token $BMO_DATA_DIR/docs",
    "cat $BMO_DATA_DIR/workbench/items/12/env.toml",
    "cat docs/api.md",
    "cd $BMO_DATA_DIR/env && ls",
    "systemctl --user restart bmo-receiver",
    "python3 -I /tmp/rotate.py --apply",
  ] {
    assert_eq!(print_refusal(command, HOME, None), None, "{command}");
  }
}
