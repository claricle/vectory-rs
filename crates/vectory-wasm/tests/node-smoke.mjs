// Run after wasm-pack build crates/vectory-wasm --target nodejs --out-dir ../../pkg/nodejs.
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { createRequire } from 'node:module';

const require = createRequire(import.meta.url);
const { parse, svg_to_vim, capabilities } = require('../../../pkg/nodejs/vectory_wasm.js');
const fixture = name => readFileSync(new URL(`../../vectory-svg/tests/fixtures/${name}.svg`, import.meta.url), 'utf8');

const document = parse(fixture('primitives'));
try {
  const result = JSON.parse(svg_to_vim(document));
  assert.equal(result.drawing.width, 120);
  assert.equal(result.drawing.height, 90);
  assert.equal(result.drawing.shapes.length, 7);
  for (const shape of result.drawing.shapes) {
    assert.ok(Array.isArray(shape.geometry.Path));
    assert.ok(shape.geometry.Path.length > 0);
  }
  assert.deepEqual(result.drawing.shapes[6].geometry.Path, [
    { MoveTo: { x: 10, y: 10 } },
    { LineTo: { x: 20, y: 20 } },
  ]);
  assert.deepEqual(result.losses, []);
  assert.deepEqual(JSON.parse(svg_to_vim(document)), result, 'document is reusable');
} finally {
  document.free();
}

const unsupported = parse(fixture('unsupported'));
try {
  const { losses } = JSON.parse(svg_to_vim(unsupported));
  assert.ok(losses.some(loss => loss.subject === 'text' && loss.kind === 'unsupported element'));
  assert.ok(losses.every(loss => typeof loss.detail === 'string' && loss.detail.length > 0));
} finally {
  unsupported.free();
}

for (const name of ['malformed-xml', 'malformed-path', 'malformed-transform']) {
  assert.throws(() => parse(fixture(name)), Error);
}
assert.throws(() => parse('<g/>'), Error);
const missingViewport = parse(fixture('minimal'));
try {
  assert.throws(() => svg_to_vim(missingViewport), Error);
} finally {
  missingViewport.free();
}

const declarations = JSON.parse(capabilities());
assert.equal(Object.keys(declarations.svg).length, 8);
assert.deepEqual(Object.keys(declarations.svg), Object.keys(declarations.vim));
assert.equal(declarations.svg.text_semantics, 'partial');
assert.equal(declarations.vim.text_semantics, 'none');
assert.equal(declarations.vim['color_spaces.srgb'], 'full');
assert.equal(declarations.vim['shadings.linear'], 'partial');
console.log('WASM Node smoke test passed');
