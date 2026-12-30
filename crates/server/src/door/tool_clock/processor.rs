//! How long processes were ready to run and given no processor, summed across a watcher's reads of them.

use std::collections::HashMap;

// Each process's wait as it stood at the last read, and what the reads have added up to.
#[derive(Clone, Debug, Default)]
pub(super) struct ProcessorWait {
  stood_ns: HashMap<i32, u64>,
  total_ns: u64,
}

impl ProcessorWait {
  /// Reads the processes named and answers the wait summed over every read so far, in milliseconds. A process's
  /// wait is added as what it grew by since the read before, so one that ends takes nothing back out.
  pub(super) fn read_ms(&mut self, pids: impl Iterator<Item = i32>) -> i64 {
    let stand: HashMap<i32, u64> = pids.map(|pid| (pid, waited_ns(pid))).collect();

    self.total_ns += stand
      .iter()
      .map(|(pid, ns)| ns.saturating_sub(self.stood_ns.get(pid).copied().unwrap_or_default()))
      .sum::<u64>();
    self.stood_ns = stand;

    i64::try_from(self.total_ns / 1_000_000).unwrap_or(i64::MAX)
  }
}

// How long the threads a process now has waited for a processor, in nanoseconds; none where it has gone.
fn waited_ns(pid: i32) -> u64 {
  let Ok(threads) = std::fs::read_dir(format!("/proc/{pid}/task")) else { return 0 };

  threads
    .flatten()
    .filter_map(|thread| std::fs::read_to_string(thread.path().join("schedstat")).ok())
    .filter_map(|line| line.split_whitespace().nth(1)?.parse::<u64>().ok())
    .sum()
}
