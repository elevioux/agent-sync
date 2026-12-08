#!/usr/bin/env node
// Bump the app version in every place that must agree before a release:
//   npm run version:set 0.1.1
//
// package.json        -> installer + crate metadata source of truth
// package-lock.json   -> via `npm version`
// src-tauri/Cargo.toml, src-tauri/Cargo.lock -> the crate and the binary metadata
// src-tauri/tauri.conf.json -> the version baked into bundles and the app itself
//
// release.yml re-checks that all of these match the pushed tag.

import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync } from "node:fs";

const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?$/.test(version)) {
  console.error("usage: npm run version:set -- <major.minor.patch>");
  process.exit(1);
}

// npm keeps package.json and package-lock.json in sync for us.
// `npm run` exposes the npm CLI path; spawning npm.cmd directly is blocked on
// Windows (EINVAL), so run it through node when we know the path.
const npmArgs = ["version", version, "--no-git-tag-version", "--allow-same-version"];
if (process.env.npm_execpath) {
  execFileSync(process.execPath, [process.env.npm_execpath, ...npmArgs], { stdio: "inherit" });
} else {
  execFileSync("npm", npmArgs, { stdio: "inherit", shell: true });
}

function patch(path, pattern, replacement) {
  const before = readFileSync(path, "utf8");
  if (!pattern.test(before)) {
    throw new Error(`no version found to bump in ${path}`);
  }
  writeFileSync(path, before.replace(pattern, replacement));
}

// Only the [package] version, never a dependency version.
patch(
  "src-tauri/Cargo.toml",
  /(\[package\][\s\S]*?\nversion = ")[^"]+(")/,
  `$1${version}$2`,
);

// Only this crate's own [[package]] entry in the lockfile.
patch(
  "src-tauri/Cargo.lock",
  /(\[\[package\]\]\nname = "agent-sync"\nversion = ")[^"]+(")/,
  `$1${version}$2`,
);

patch(
  "src-tauri/tauri.conf.json",
  /("version":\s*")[^"]+(")/,
  `$1${version}$2`,
);

console.log(`\nversion ${version} written to package.json, Cargo.toml, Cargo.lock, tauri.conf.json`);
