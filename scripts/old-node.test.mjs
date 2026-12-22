// Older Node.js versions have no `import.meta.main`. The checks must fail there. Doing
// nothing would look like a pass.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { test } from "node:test";

for (const name of ["privacy-check.mjs", "check-npm-licences.mjs", "fetch-data.mjs"]) {
  test(`${name} refuses to run on a Node.js that is too old`, () => {
    const folder = mkdtempSync(path.join(tmpdir(), "old-node-"));
    try {
      const source = readFileSync(path.join(import.meta.dirname, name), "utf8");
      writeFileSync(path.join(folder, name), source.replaceAll("import.meta.main", "undefined"));
      const result = spawnSync(process.execPath, [name], { cwd: folder, encoding: "utf8" });
      assert.notEqual(result.status, 0);
      assert.match(result.stderr, /needs Node\.js 26/);
    } finally {
      rmSync(folder, { recursive: true, force: true });
    }
  });
}
