// Starts a second program that goes online and ends at once, like a hidden download would.
const { spawnSync } = require("node:child_process");
const { join } = require("node:path");

const { status } = spawnSync(process.execPath, [join(__dirname, "child.js")]);
process.exit(status ?? 1);
