// The setup every test file stands on. `tests/packages/bunfig.toml` preloads it for a run started from
// tests/packages, and a test file imports it first as well, so that a runner starting the file from
// another folder gets the same setup before any of the file's other imports is read.

import "./test-home";
