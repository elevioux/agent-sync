/**
 * Fail if any Tauri command is missing rename_all = "snake_case"
 * (default camelCase is what caused the sourcePath bug).
 */
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const commandsPath = path.join(root, "src-tauri", "src", "commands.rs");
const src = fs.readFileSync(commandsPath, "utf8");

const commandAttrs = [...src.matchAll(/#\[tauri::command([^\]]*)\]\s*\n\s*(?:pub\s+)?fn\s+(\w+)/g)];

if (commandAttrs.length === 0) {
  console.error("No tauri::command handlers found in commands.rs");
  process.exit(1);
}

const bad = [];
for (const [, attrs, name] of commandAttrs) {
  if (!attrs.includes('rename_all = "snake_case"') && !attrs.includes("rename_all = \"snake_case\"")) {
    bad.push(name);
  }
}

if (bad.length) {
  console.error(
    "These commands lack rename_all = \"snake_case\" (IPC will expect camelCase):\n- " +
      bad.join("\n- "),
  );
  process.exit(1);
}

// Ensure frontend invoke payloads are built only via ipcArgs helpers.
const apiSrc = fs.readFileSync(path.join(root, "src", "api.ts"), "utf8");
if (!apiSrc.includes('from "./ipc"') && !apiSrc.includes("from './ipc'")) {
  console.error("src/api.ts must import ipcArgs from ./ipc");
  process.exit(1);
}
const rawInvokeWithCamel = /invoke\s*<[^>]*>\s*\(\s*["'][^"']+["']\s*,\s*\{[^}]*[a-z][A-Z]/;
if (rawInvokeWithCamel.test(apiSrc.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, ""))) {
  console.error(
    "src/api.ts appears to pass camelCase keys directly to invoke(); use ipcArgs instead.",
  );
  process.exit(1);
}

// Ensure every registered command is actually invoked, and every invoke is registered.
const libSrc = fs.readFileSync(
  path.join(root, "src-tauri", "src", "lib.rs"),
  "utf8",
);
const handlerBlock = libSrc.match(/generate_handler!\[([\s\S]*?)\]/);
const registered = handlerBlock
  ? [...handlerBlock[1].matchAll(/commands::(\w+)/g)].map((m) => m[1])
  : [];
const invoked = [
  ...apiSrc.matchAll(/invoke\s*(?:<[^>]*>)?\s*\(\s*["']([a-z_]+)["']/g),
].map((m) => m[1]);

if (registered.length === 0) {
  console.error("No commands registered in src-tauri/src/lib.rs generate_handler!");
  process.exit(1);
}

const registeredSet = new Set(registered);
const invokedSet = new Set(invoked);
const unusedCommands = registered.filter((name) => !invokedSet.has(name));
const missingCommands = [...invokedSet].filter((name) => !registeredSet.has(name));

if (unusedCommands.length || missingCommands.length) {
  if (unusedCommands.length) {
    console.error(
      "Registered but never invoked by src/api.ts:\n- " +
        unusedCommands.join("\n- "),
    );
  }
  if (missingCommands.length) {
    console.error(
      "Invoked by src/api.ts but not registered in lib.rs:\n- " +
        missingCommands.join("\n- "),
    );
  }
  process.exit(1);
}

console.log(
  `OK: ${commandAttrs.length} commands use snake_case IPC; ${registered.length} registered commands match api.ts; api.ts uses ipcArgs.`,
);
