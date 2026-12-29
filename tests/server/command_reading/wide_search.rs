//! A search over the whole machine, refused before it starts, and the searches of a named folder that run.

use agency_server::command_reading::wide_search::search_refusal;

const HOME: &str = "/home/tester";

fn refused(command: &str, cwd: &str) -> bool {
  search_refusal(command, HOME, Some(cwd)).is_some()
}

#[test]
fn a_walk_of_the_home_or_above_it_is_refused() {
  for command in [
    "find / -name x",
    "find -L /home -type f -maxdepth 4",
    "find ~/* -name x",
    "fd . ~",
    "fdfind -e rs . /home/tester/",
    "fd --search-path / x",
    "rg foo $HOME",
    "rg --files /",
    "rg -e foo ~",
    "grep -rn x ~/",
    "grep -R x /*",
    "grep -d recurse x ..",
    "du -sh ~",
    "du -d1 ~",
    "du -sh /home/*",
    "tree ~",
    "ls -R /",
    "ls -laR ${HOME}",
    "eza -T ~",
    "eza -R --level=9 /",
    "D=/; du -sh $D",
    "cd / && find . -name x",
    "cd $HOME && rg foo",
    "cd && rg foo",
    "bash -c 'find / -name x'",
    "eval 'du -sh ~'",
    "F=\"$(find / -name x)\"",
    "diff <(ls -R /) list",
    "timeout 60 nice find / -name x",
    "nice -n 19 find / -name x",
    "ionice -c 3 nice -n 19 du -sh ~",
    "sudo -u root find /",
    "ls -T ~",
    "ls --tree ~",
  ] {
    assert!(refused(command, "/home/tester/repo"), "{command}");
  }
}

#[test]
fn a_search_naming_no_path_is_judged_by_where_the_shell_stands() {
  for command in [
    "rg foo",
    "rg -A 3 foo",
    "grep -rn foo",
    "du -sh *",
    "find -name x",
    "ps aux | grep -r foo",
  ] {
    assert!(refused(command, HOME), "{command}");
    assert!(!refused(command, "/home/tester/repo"), "{command}");
  }

  assert!(search_refusal("rg foo", HOME, None).is_none(), "an unknown folder is not judged");
}

#[test]
fn a_named_folder_a_shallow_walk_and_an_unreadable_path_run() {
  for command in [
    "find ~ -maxdepth 3",
    "find / -maxdepth 2 -name x",
    "fd -d 3 x ~",
    "rg --max-depth=2 foo /",
    "tree -L 2 ~",
    "eza -T -L2 ~",
    "rg foo ~/repo",
    "rg --files /home/tester/repo",
    "grep -rn x /etc ~/.local/share/x",
    "find ~/repo -newer /",
    "du -sh ~/repo/*",
    "rg foo $D",
    "find \"$(pwd)\" -name x",
    "cd - && rg foo",
    "cd ~/repo && x=$(rg foo)",
    "ps aux | rg foo",
    "command -v rg",
    "printf 'a\\n' | xargs rg foo",
    "grep -n x ~/notes.md",
    "ls -lr ~",
    "eza ~",
    "du --help",
    "command -v find",
    "systemctl --user cat x.service",
    "echo 'find / -name x'",
  ] {
    assert!(!refused(command, HOME), "{command}");
  }
}
