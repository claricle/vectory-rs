# vectory-rs

The Rust engine carrying the SVG model, the eikogram Vector Image Model
(VIM), and the transformers between models. It is the native heart of the
eikogram conversion program, which holds that one model per format, with
transformers strictly between models, makes SVG one serialization among
several rather than the hub of the vector world.

## Status

In build-out. The program index registers this engine as in-build. The
work items for this repository are tracked in its SOTA roadmap issue, with
the program-wide roadmap on the eikogram site tracker
(https://github.com/eikogram/eikogram.github.io/issues).

## Building

Install a stable Rust toolchain with the `rustfmt` and `clippy` components.
From the repository root, run:

```sh
cargo build --workspace
cargo test --workspace
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
```

The workspace contains the `vectory-svg` and `vectory-vim` library crates.
CI runs formatting, lint, and test checks on Linux, macOS, and Windows.

## Part of eikogram

The Ruby libraries of the program live in the claricle organization, and
the program site is https://www.eikogram.org.
