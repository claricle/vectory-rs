# Fuzz seeds

Run from the repository root with a checkout of `claricle/vectory-testsuite`
(the same corpus used by the conformance CI):

```sh
python3 -m unittest discover -s fuzz/seeds -p 'test_*.py'
python3 fuzz/seeds/generate.py crates/vectory-svg/tests/fixtures vectory-testsuite/corpus/svg
cargo +nightly fuzz build
for target in parse_svg parse_path parse_transform svg_to_vim; do
  cargo +nightly fuzz run "$target" -- -max_total_time=300
done
```

Install nightly Rust and `cargo-fuzz` first. CI runs each target nightly for
300 seconds, with crashes uploaded from `fuzz/artifacts/<target>`.

`generate.py` writes generated seeds to the ignored `fuzz/corpus/<target>`
directories, which cargo-fuzz loads by default. Do not edit generated seeds:
rerun the command above. Whole SVG files (including malformed ones) seed both
SVG targets. XML-decoded `d` values seed path parsing; `transform`,
`gradientTransform`, and `patternTransform` values seed transform parsing.
Attributes encountered before a malformed XML section are retained. XML parse
errors do not discard the full document. Each input directory must contain SVG
files, and each target must receive seeds, or generation fails.

Filenames are SHA-256 content hashes, so duplicate inputs collapse and fresh
outputs are deterministic. Existing discoveries are retained when regenerating.
The existing parse_svg and parse_path round-trip assertions remain in place;
parse_transform checks canonical formatting and error offsets independently,
and svg_to_vim checks that successful conversions contain only groups and paths.
