import assert from "node:assert/strict";
import { test } from "node:test";
import { builtIn, grouped } from "./make-licences.mjs";

const dep = (pkg, ...kinds) => ({ pkg, dep_kinds: kinds.map((kind) => ({ kind })) });

test("only what ends up in the programs counts", () => {
  const packages = [
    { id: "app", name: "mukhbir", source: null },
    { id: "fake", name: "mukhbir", source: "somewhere else" },
    ...["used", "deep", "build-tool", "test-tool", "loop"].map((name) => ({ id: name, name, source: "registry" })),
  ];
  const nodes = [
    { id: "app", deps: [dep("used", null), dep("build-tool", "build"), dep("test-tool", "dev")] },
    { id: "used", deps: [dep("deep", "build", null)] },
    { id: "deep", deps: [dep("used", null)] },
    ...["fake", "build-tool", "test-tool", "loop"].map((id) => ({ id, deps: [] })),
  ];
  assert.deepEqual([...builtIn({ packages, resolve: { nodes } })].sort(), ["app", "deep", "used"]);
});

test("the same text appears once, with everyone who uses it", () => {
  const texts = grouped([
    { name: "b 1", text: "MIT\r\nBe kind.\n" },
    { name: "a 1", text: "MIT\nBe kind." },
    { name: "c 1", text: "Another" },
  ]);
  assert.deepEqual(texts, [
    { text: "MIT\nBe kind.", names: ["a 1", "b 1"] },
    { text: "Another", names: ["c 1"] },
  ]);
});
