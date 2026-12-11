#!/usr/bin/env node
// Builds Wisp Setup: first Wisp itself (the signed NSIS installer the updater
// also uses), then the setup app in setup/ with that installer baked in.
// See docs/RELEASING.md.
//
//   npm run build:setup [-- --skip-app]
//
// --skip-app reuses an NSIS installer already in src-tauri/target/release/bundle.
// Output: src-tauri/target/release/bundle/setup/WispSetup_<version>_x64.exe
import { spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const read = (...p) => readFileSync(join(root, ...p), "utf8");
const fail = (msg) => {
  console.error(`build:setup: ${msg}`);
  process.exit(1);
};

// One version everywhere: the app, the setup crate and its config.
const version = JSON.parse(read("package.json")).version;
const versions = {
  "src-tauri/tauri.conf.json": JSON.parse(read("src-tauri", "tauri.conf.json")).version,
  "setup/src-tauri/tauri.conf.json": JSON.parse(read("setup", "src-tauri", "tauri.conf.json")).version,
  "setup/src-tauri/Cargo.toml": read("setup", "src-tauri", "Cargo.toml").match(/^version = "(.+)"/m)?.[1],
};
for (const [file, v] of Object.entries(versions)) {
  if (v !== version) fail(`${file} says ${v}, package.json says ${version}`);
}

const tauri = join(root, "node_modules", "@tauri-apps", "cli", "tauri.js");
const run = (args, cwd, env = {}) => {
  const r = spawnSync(process.execPath, [tauri, ...args], { cwd, stdio: "inherit", env: { ...process.env, ...env } });
  if (r.status !== 0) fail(`tauri ${args.join(" ")} failed in ${cwd}`);
};

const bundle = join(root, "src-tauri", "target", "release", "bundle");
const installer = join(bundle, "nsis", `Wisp_${version}_x64-setup.exe`);

if (!process.argv.includes("--skip-app")) {
  // The updater key signs the installer (bundle.createUpdaterArtifacts).
  const env = {};
  if (!process.env.TAURI_SIGNING_PRIVATE_KEY) {
    const key = join(homedir(), ".tauri", "wisp-updater.key");
    if (!existsSync(key)) fail(`set TAURI_SIGNING_PRIVATE_KEY or put the key at ${key}`);
    env.TAURI_SIGNING_PRIVATE_KEY = key;
    env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD = process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD ?? "";
  }
  run(["build", "--bundles", "nsis"], root, env);
}
if (!existsSync(installer)) fail(`no Wisp installer at ${installer}`);

run(["build", "--no-bundle"], join(root, "setup"), { WISP_NSIS_INSTALLER: installer });

const exe = join(root, "setup", "src-tauri", "target", "release", "wisp-setup.exe");
const out = join(bundle, "setup", `WispSetup_${version}_x64.exe`);
mkdirSync(dirname(out), { recursive: true });
copyFileSync(exe, out);
console.log(`build:setup: ${out} (${(statSync(out).size / 2 ** 20).toFixed(1)} MB)`);
