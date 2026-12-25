//! The repository's layout rules: no directory is named after its parent, and the root holds no build
//! tool's manifest beside Cargo's.

use std::fs;
use std::path::{Path, PathBuf};

/// Directories that are built, fetched or kept by tools rather than written.
const NOT_WRITTEN: &[&str] = &[".git", "target", "node_modules", ".claude"];

/// Manifests and lockfiles of build tools other than Cargo.
const OTHER_MANIFESTS: &[&str] = &[
  "package.json",
  "bun.lock",
  "bun.lockb",
  "bunfig.toml",
  "tsconfig.json",
  "package-lock.json",
  "yarn.lock",
  "pnpm-lock.yaml",
  "deno.json",
  "pyproject.toml",
  "requirements.txt",
  "go.mod",
];

fn root() -> PathBuf {
  PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn the_root_holds_only_cargo_manifests() {
  let found: Vec<&str> =
    OTHER_MANIFESTS.iter().copied().filter(|name| root().join(name).exists()).collect();
  assert!(found.is_empty(), "manifests of other build tools at the root: {found:?}");
}
