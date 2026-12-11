#!/usr/bin/env node
// Builds latest.json, the file the in-app updater reads from
// https://github.com/VarunGotmare/wisp/releases/latest/download/latest.json,
// from the NSIS installer's .sig that `tauri build` writes when
// TAURI_SIGNING_PRIVATE_KEY is set. See docs/RELEASING.md.
//
//   node scripts/release-manifest.mjs [--notes "What changed"] [--bundle <dir>] [--out <file>]
//
// Defaults: the version in src-tauri/tauri.conf.json, the bundle folder
// src-tauri/target/release/bundle, and latest.json written into that folder.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "VarunGotmare/wisp";
const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");

const args = process.argv.slice(2);
const option = (name) => {
  const i = args.indexOf(`--${name}`);
  return i >= 0 ? args[i + 1] : undefined;
};

const conf = JSON.parse(readFileSync(join(root, "src-tauri", "tauri.conf.json"), "utf8"));
const version = conf.version;
const product = conf.productName;
const bundle = resolve(option("bundle") ?? join(root, "src-tauri", "target", "release", "bundle"));
const installer = `${product}_${version}_x64-setup.exe`;
const sigPath = join(bundle, "nsis", `${installer}.sig`);

if (!existsSync(sigPath)) {
  console.error(`No signature at ${sigPath}.`);
  console.error("Build with TAURI_SIGNING_PRIVATE_KEY set (see docs/RELEASING.md).");
  process.exit(1);
}

const manifest = {
  version,
  notes: option("notes") ?? `Wisp ${version}`,
  pub_date: new Date().toISOString(),
  platforms: {
    "windows-x86_64": {
      signature: readFileSync(sigPath, "utf8").trim(),
      url: `https://github.com/${REPO}/releases/download/v${version}/${installer}`,
    },
  },
};

const out = resolve(option("out") ?? join(bundle, "latest.json"));
writeFileSync(out, JSON.stringify(manifest, null, 2) + "\n");
console.log(`Wrote ${out}`);
