# Canonical SVG from VIM

Use `vectory::vim_to_svg(&drawing)` for an SVG document and
`vectory::to_svg_string(&drawing)` for UTF-8 XML. The latter builds the same
document and writes it with `vectory_svg::serialize::serialize`. A Ruby writer
can use the following rules and the checked-in example to match those bytes.

## Element and attribute order

Preserve child order and attribute insertion order. A parsed SVG retains its
source attribute order. For a drawing, the converter supplies that order.

1. Write the root namespace declarations, then `width`, `height` and, when
   present, `viewBox`. Emit `title` and `desc` metadata in drawing order before
   the shapes.
2. Resolve shape transforms into geometry. Emit geometry attributes first.
   Paths use `d`, rectangles use `x y width height` followed by `rx ry` when
   both radii are positive, circles use `cx cy r`, ellipses use `cx cy rx ry`,
   lines use `x1 y1 x2 y2`, and polylines and polygons use `points`.
   Groups contain their children in drawing order.
3. Emit only style differences from the parent, starting with the default
   style at the root. Use this order for properties that are present:
   `fill`, `stroke`, `stroke-width`, `stroke-linecap`, `stroke-linejoin`,
   `opacity`, `fill-opacity`, `stroke-opacity`, `fill-rule`. Emit colors as
   lowercase `#rrggbb`, appending two alpha digits for non-opaque colors.

## Values

Use the shortest decimal that reads back to the same binary64 value, expanded
without exponent notation. Write both zeros and non-finite values as `0`.
For example, `1e3` becomes `1000` and `.50` becomes `0.5`. Append length units
directly. These rules apply to typed values. Raw attribute text stays intact
apart from XML escaping.

Separate absolute path commands and their arguments with single spaces
(`M 0 0 L 10 5 Z`). Arc flags are `0` or `1`. Separate the four `viewBox`
numbers with spaces. Separate points with spaces and join each pair with a
comma (`0,1 2,3`). When writing an SVG document with transform operations,
separate operations with spaces and arguments with commas
(`translate(10,20) scale(2)`). Angles are in degrees without a suffix.
Omit a zero second translation and a repeated second scale factor.

## XML bytes

Start with `<?xml version="1.0" encoding="UTF-8"?>` and LF, without a BOM.
Indent two spaces per level. Use one space before each double-quoted
attribute and no spaces around `=`. Close an empty element with `/>`.
Write text immediately after the opening tag, before any children. A
text-only element closes inline. Start children on the next line and align
the closing tag with the opening tag. End every element with LF, including
the root.

Declare `xmlns="http://www.w3.org/2000/svg"` on the root. Follow it with
`xmlns:xlink="http://www.w3.org/1999/xlink"` only if any attribute uses
`xlink:`. Write foreign namespace bindings on the element that uses them,
before ordinary attributes.

Escape `&`, `<` and `>` as `&amp;`, `&lt;` and `&gt;`. Write carriage returns
as `&#13;`. In attributes also escape double quotes as `&quot;`, line feeds
as `&#10;` and tabs as `&#9;`.

## Checking compatibility

The [presentation golden](../crates/vectory/tests/fixtures/canonical/presentation.svg)
comes from passing the [source fixture](../crates/vectory-svg/tests/fixtures/presentation.svg)
through `svg_to_vim` and `to_svg_string`. Compare the full bytes including
the final LF. Regenerate from the repository root with

```sh
env UPDATE_CANONICAL_SVG=1 cargo test -p vectory --test vim_to_svg canonical_presentation -- --exact
```

Run `cargo test -p vectory --test vim_to_svg` to check the golden and verify
that reparsing and serializing every convertible fixture's output preserves
the bytes and converting it back preserves the drawing.
