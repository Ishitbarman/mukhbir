// Contacts one well-known test server. It sends nothing about this computer.
const socket = require("node:net").connect(443, "example.com", () => process.exit(0));
socket.on("error", () => process.exit(1));
