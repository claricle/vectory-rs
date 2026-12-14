# SVG coverage counter schema v1

The coverage example writes one JSON object with integer `schema_version` set
to `1` and a `files` array. Each entry has a `path` relative to the supplied
directory and either `counts` or `parse_error`. It reads regular files with a
lowercase `.svg` extension directly in that directory. Entries are sorted by
path and counter keys by name.

`counts` has `elements` and `attributes` objects. Each has three maps,
`supported`, `partly_supported`, and `unknown`, from names to positive
integer occurrence counts. An empty category is `{}`. Every parsed element
(including the root) and every retained attribute contributes exactly once.
To get directory totals, sum counts across successful entries by kind, status,
and name.

| Status | Elements | Attributes |
| --- | --- | --- |
| `supported` | Typed shapes, `svg`, `g`, `use`, `defs`, and `symbol` | Geometry names whose values the parser interprets |
| `partly_supported` | Typed `style`, `title`, and `desc` | Other recognized names whose values the model keeps as text |
| `unknown` | `SvgElementName::Other` | `Attribute::Other` |

Element status follows the existing parsed model's local-name classification.
The parser does not retain element namespaces: a foreign `rect` is typed as
`rect`, and recognized geometry attributes are still parsed as geometry.
Coverage does not change parsing or serialization behavior.
For example, a nested SVG `svg` with a
`viewBox` is supported here, and any loss for that instance belongs in the VIM
ledger. Attributes in unknown namespaces are dropped at parse time, so they
never show up in the counts. Namespace declarations and text nodes also do
not contribute.

Malformed input has a `parse_error` code and no counts. The codes are
`invalid_utf8`, `malformed_xml`, `missing_svg_root`, `malformed_path`,
`malformed_transform`, and `malformed_numeric`. Parse errors stay in the report
and allow processing to continue. An I/O failure aborts the example with a
nonzero exit status.

Regenerate the fixture golden from the repository root:

```sh
cargo run -p vectory-svg --example coverage -- crates/vectory-svg/tests/fixtures > crates/vectory-svg/tests/fixtures/coverage.json
```
