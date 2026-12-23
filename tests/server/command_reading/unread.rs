//! The shapes Claude Code stops on because it cannot read them, and their neighbours it reads.

use agency_server::command_reading::unread::*;

#[test]
fn a_shape_the_cli_cannot_read_is_refused_with_the_way_to_write_it() {
  for command in [
    "for f in ${(f)x}; do echo $f; done",
    r#"echo "${(j:,:)x}""#,
    r#"a=(${(f)"$(printf a)"})"#,
    "echo $(echo ${(f)x})",
    "cat <<EOF\n${(f)x}\nEOF",
    "echo ${$(echo a)}",
    "echo ${${x}}",
    "echo ${#${x}}",
    "echo ${a[(r)1]}",
    "echo ${x:#a}",
    "echo ${P:h:h:h}",
    r#"echo 'p.$$("a")'"#,
    "cat <<'EOF'\np.$$('x')\nEOF",
    "echo '$${b}'",
    r#"cat <<< "${(f)x}""#,
    "cat <<EOF\nit's '${(f)x}'\nEOF",
    "echo ${x:-${(f)y}}",
    r#"echo "$(echo "it's" ${(f)x})""#,
  ] {
    assert!(
      unread_refusal(command).is_some_and(|refused| refused.contains("while IFS= read -r")),
      "{command}"
    );
  }
}

#[test]
fn a_neighbouring_shape_and_literal_text_pass() {
  for command in [
    "echo '${(f)x}'",
    r#"echo "\${(f)x}""#,
    "bash -c 'echo ${(f)x}'",
    "cat <<'EOF'\n${(f)x}\nEOF",
    "git commit -m \"$(cat <<'EOF'\nit's ${(f)x} :)\nEOF\n)\"",
    "echo ${=${x}}",
    "echo ${x:-$(echo a)}",
    "echo ${x:-${y}}",
    "echo $a[(i)2]",
    "echo ${P:h:h}",
    "echo '${P:h:h:h}'",
    "echo ${P:-a:b:c}",
    "echo 'p.$$eval(a)'",
    "echo $$",
    "echo '$$ (b)'",
  ] {
    assert_eq!(unread_refusal(command), None, "{command}");
  }
}
