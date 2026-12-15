# Changelog

## Unreleased

Initial release preparation (workspace version 0.1.0). Real publishing remains
disabled until 1.0 is approved.

- `vectory-svg`: typed SVG model, XML parsing and canonical serialization, path
  and transform grammars, namespace preservation, and coverage counters.
- `vectory-vim`: Vector Image Model, SVG conversion, capability declarations,
  explicit loss ledger, and optional serde support.
- `vectory`: SVG-to-VIM path normalization and canonical VIM-to-SVG entry points.
- `vectory-wasm`: browser and Node bindings with web and Node npm package builds.
- Panic-free library lint gate and corpus-based qualification tests.
- Crates.io metadata and tag-triggered release rehearsals. Tags matching `v*`
  (including test tags such as `v0.1.0-test.1`) verify the three Rust packages
  with `cargo publish --dry-run -p vectory-svg -p vectory-vim -p vectory`, then
  upload native libraries for Linux, macOS and Windows and WASM packages for
  web and Node as workflow artifacts. Cargo stages the selected workspace
  dependencies and verifies them in dependency order: `vectory-svg`,
  `vectory-vim`, then `vectory`. The WASM crate is built for npm artifacts;
  it is not part of the crates.io package selection.

No crates.io upload, npm publish, or GitHub release is performed by the workflow.
