import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CONTEXT_CHARS, FUZZY_CONTEXT_CHARS, capture, normalize, reanchor, slice } from "./anchor.mjs";

const vectors = JSON.parse(readFileSync(new URL("./vectors.json", import.meta.url), "utf8"));
const encoder = new TextEncoder();
const utf8 = (s) => encoder.encode(s).length;
let failures = 0;
let passed = 0;

function check(section, name, run) {
  try {
    run();
    passed++;
  } catch (error) {
    failures++;
    console.error(`FAIL ${section}/${name}: ${error.message}`);
  }
}

check("constants", "context_sizes", () => {
  assert.equal(vectors.context_chars, CONTEXT_CHARS);
  assert.equal(vectors.fuzzy_context_chars, FUZZY_CONTEXT_CHARS);
});

for (const c of vectors.normalize) {
  check("normalize", c.name, () => assert.equal(normalize(c.input), c.output));
}

for (const c of vectors.slice) {
  check("slice", c.name, () => {
    const head = (i) => slice(c.text, 0, i);
    assert.equal(slice(c.text, c.start, c.end), c.substring);
    assert.deepEqual([utf8(head(c.start)), utf8(head(c.end))], c.utf8);
    assert.deepEqual([head(c.start).length, head(c.end).length], c.utf16);
  });
}

for (const c of vectors.capture) {
  check("capture", c.name, () =>
    assert.deepEqual(capture(c.text, c.start, c.end), { text: c.quote, prefix: c.prefix, suffix: c.suffix }),
  );
}

for (const c of vectors.reanchor) {
  check("reanchor", c.name, () =>
    assert.deepEqual(reanchor(c.new, capture(c.old, c.start, c.end)), {
      kind: c.kind,
      span: c.kind === "stale" ? null : c.span,
    }),
  );
}

console.log(`${passed} passed, ${failures} failed`);
process.exit(failures === 0 ? 0 : 1);
