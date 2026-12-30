//! How long processes were ready to run and given no processor, summed across a watcher's reads of them.

use std::collections::HashMap;

use agent_host::identity::process_stat;

/// Each process's wait as it stood at the last read, and what the reads have added up to.
#[derive(Clone, Debug, Default)]
pub struct ProcessorWait {
  stood_ns: HashMap<i32, u64>,
  // The moment of the read before and whether a thread was then ready to run; none before the first.
  last: Option<(i64, bool)>,
  total_ns: u64,
}

impl ProcessorWait {
  /// Reads the processes named at `now`, in milliseconds, and answers the wait summed over every read so far,
  /// in milliseconds. A process's wait is added as what it grew by since the read before, so one that ends takes
  /// nothing back out.
  pub(super) fn read_ms(&mut self, now: i64, pids: impl Iterator<Item = i32>) -> i64 {
    let mut ready = false;
    let stand: HashMap<i32, u64> = pids
      .map(|pid| {
        let (waited, runs) = threads(pid);

        ready |= runs;
        (pid, waited)
      })
      .collect();
    let grown = stand
      .iter()
      .map(|(pid, ns)| ns.saturating_sub(self.stood_ns.get(pid).copied().unwrap_or_default()))
      .sum::<u64>();

    self.stood_ns = stand;
    self.add_ms(now, grown, ready)
  }

  /// Adds the span since the read before: what the waits grew by, or the whole span where a thread was ready to
  /// run at both ends of it and that is longer. The kernel counts a wait only once it is over, and a process
  /// that ended in between takes its wait with it, so a command waiting for its turn can show next to no growth.
  pub fn add_ms(&mut self, now: i64, grown_ns: u64, ready: bool) -> i64 {
    let span_ns = match self.last {
      Some((at, true)) if ready => u64::try_from(now - at).unwrap_or_default().saturating_mul(1_000_000),
      _ => 0,
    };

    self.last = Some((now, ready));
    self.total_ns = self.total_ns.saturating_add(grown_ns.max(span_ns));

    i64::try_from(self.total_ns / 1_000_000).unwrap_or(i64::MAX)
  }
}

// How long the threads a process now has waited for a processor, in nanoseconds, and whether any of them runs
// or waits to run; none and no where it has gone.
fn threads(pid: i32) -> (u64, bool) {
  let Ok(threads) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
    return (0, false);
  };

  threads.flatten().fold((0, false), |(waited, ready), thread| {
    let line = std::fs::read_to_string(thread.path().join("schedstat")).ok();
    let more = line
      .and_then(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
      .unwrap_or_default();
    let tid = thread.file_name().to_str().and_then(|name| name.parse().ok());
    let runs = tid.and_then(process_stat).is_some_and(|stat| stat.state == "R");

    (waited + more, ready || runs)
  })
}
