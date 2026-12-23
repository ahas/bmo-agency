//! What a shell command waits, read off its text: the seconds it sleeps, what it may wait on a condition and
//! how far apart it looks.

use agency_server::command_reading::waits::waits_of;

const END: f64 = f64::INFINITY;

#[test]
fn the_seconds_a_command_waits() {
  // The plain sleeps, the most a wait on a condition holds, and the longest interval.
  for (command, slept, watched, interval) in [
    ("echo done", 0.0, 0.0, 0.0),
    ("sleep 1m 30 && sleep 0.5", 90.5, 0.0, 0.0),
    ("sleep \"5\" | cat; x=$(sleep 2)", 7.0, 0.0, 0.0),
    ("bash -c 'sleep 9'; eval 'sleep 9'", 18.0, 0.0, 0.0),
    ("for i in {1..3}; do sleep 2; done; sleep 4", 10.0, 0.0, 0.0),
    ("for i in {0..10..5}; do sleep 2; done", 6.0, 0.0, 0.0),
    ("for i in $(seq 1 90); do echo; sleep 1; done", 90.0, 0.0, 0.0),
    ("for i in a b; do for j in $(seq 3); do sleep 1; done; done", 6.0, 0.0, 0.0),
    ("if true; then for i in a b; do sleep 3; done; fi", 6.0, 0.0, 0.0),
    ("for i in {1..3}; do bash -c 'sleep 2'; done", 6.0, 0.0, 0.0),
    ("n=4; for i in {1..2}; do sleep $n; done", 8.0, 0.0, 0.0),
    ("sleep $N", END, 0.0, 0.0),
    ("for f in *.log; do sleep 1; done", END, 0.0, 0.0),
    ("for f in *.log; do echo $f; done", 0.0, 0.0, 0.0),
    ("for ((i=0;i<9;i++)); do sleep 1; done", END, 0.0, 0.0),
    ("for i in {1..5}; do sleep 8; sleep 8; test -f x && break; done", 0.0, 80.0, 16.0),
    ("for i in {1..5}; do if test -f x; then break; fi; sleep 2; done", 0.0, 10.0, 2.0),
    ("until test -f x; do sleep 3; done", 0.0, END, 3.0),
    ("while read -r line; do echo $line; done < list.txt", 0.0, 0.0, 0.0),
    ("timeout -k 10 20 zsh -c 'until test -f x; do sleep 3; done'", 0.0, 20.0, 3.0),
    ("timeout -k 1 5 sleep 60", 5.0, 0.0, 0.0),
    ("bmo wait run 12", 0.0, 300.0, 0.0),
    ("bmo-testbed wait log a.log --for up --timeout=20", 0.0, 20.0, 0.0),
    ("for i in a b; do bmo wait process 7 --timeout 15; done", 0.0, 30.0, 0.0),
    ("timeout -k 1 25 bmo wait run 12", 0.0, 25.0, 0.0),
    ("bmo wait log --help; echo bmo wait", 0.0, 0.0, 0.0),
  ] {
    let read = waits_of(command);

    assert_eq!((read.slept, read.watched, read.interval), (slept, watched, interval), "{command}");
  }
}
