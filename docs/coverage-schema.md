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

Element status depends on the name and namespace. Elements in the SVG namespace
and namespace-free elements use the SVG name classification. Elements in any
other namespace, and all their retained attributes, are unknown; their values
are not parsed as SVG geometry. Foreign element counters use local names, so
different foreign namespaces with the same local name share an unknown count.
Foreign element namespaces are retained as default namespace declarations for
serialization, so reparsing does not reclassify them as SVG.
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
