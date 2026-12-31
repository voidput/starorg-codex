#!/usr/bin/env node
// Makes a key, packs and signs a private plugin, and checks the result, all on this PC.
// The guide is docs/private-plugins.md.
//
//   node scripts/private-plugin.mjs key   <file.key> [--no-password]
//   node scripts/private-plugin.mjs pack  <plugin folder> --key <file.key> [--out <folder>]
//   node scripts/private-plugin.mjs check <plugin.starorg or .zip> [<file.key.pub>]
//
// Signing is the signing command of the app's own releases (the Tauri CLI in app/node_modules).
// Reading is the app's own reader, limits and engine (app/src-tauri/examples/private-plugin.rs),
// so "Good" here is what the app says. Nothing here goes on the network, apart from what cargo
// fetches for a first build.
//
// The signing command asks for the key's password (just Enter for a key without one). For
// "pack" it can also be in TAURI_SIGNING_PRIVATE_KEY_PASSWORD.
// STARORG_PLUGIN_TOOL names an example that is already built, instead of asking cargo for it.
import { spawnSync } from 'node:child_process';
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, rmSync, statSync } from 'node:fs';
import { homedir, tmpdir } from 'node:os';
import { dirname, join, relative, resolve as absolute, isAbsolute } from 'node:path';
import { fileURLToPath } from 'node:url';

const repo = join(dirname(fileURLToPath(import.meta.url)), '..');
const cli = join(repo, 'app', 'node_modules', '@tauri-apps', 'cli', 'tauri.js');

const USAGE = `Usage:
  node scripts/private-plugin.mjs key   <file.key> [--no-password]
  node scripts/private-plugin.mjs pack  <plugin folder> --key <file.key> [--out <folder>]
  node scripts/private-plugin.mjs check <plugin.starorg or .zip> [<file.key.pub>]`;

class Stop extends Error {}
const stop = (why) => {
  throw new Stop(why);
};

/** Runs a program; its own words go to the window, its output too unless `quiet`. */
function run(program, args, { quiet = false, env } = {}) {
  const r = spawnSync(program, args, {
    stdio: ['inherit', quiet ? 'pipe' : 'inherit', 'inherit'],
    encoding: 'utf8',
    env: { ...process.env, ...env },
  });
  if (r.error) stop(`${program}: ${r.error.message}`);
  if (r.status !== 0) stop('');
  return r.stdout ?? '';
}

/** The signing command. Its output is not shown: it repeats keys and signatures. */
function sign(args) {
  if (!existsSync(cli)) stop('The signing command is not there. Run "npm ci" in the app folder first.');
  // A key in the environment would win over the file that was named.
  const env = { TAURI_SIGNING_PRIVATE_KEY: undefined, TAURI_SIGNING_PRIVATE_KEY_PATH: undefined, TAURI_PRIVATE_KEY: undefined, TAURI_PRIVATE_KEY_PATH: undefined };
  run(process.execPath, [cli, 'signer', ...args], { quiet: true, env });
}

function tool(args, quiet = false) {
  const built = process.env.STARORG_PLUGIN_TOOL;
  if (built) return run(built, args, { quiet });
  const cargo = ['run', '--quiet', '--locked', '--manifest-path', join(repo, 'app', 'src-tauri', 'Cargo.toml'), '--features', 'sandbox', '--example', 'private-plugin', '--', ...args];
  return run('cargo', cargo, { quiet });
}

/** `~/` means the home folder also where the shell leaves it as it is (Windows). */
const resolve = (path) => absolute(path.replace(/^~(?=$|[\\/])/, () => homedir()));

function inRepo(path) {
  const r = relative(repo, path);
  return r !== '' && !r.startsWith('..') && !isAbsolute(r);
}

function key(args) {
  const bare = args.includes('--no-password');
  const [file, ...rest] = args.filter((a) => a !== '--no-password');
  if (!file || file.startsWith('-') || rest.length) stop(USAGE);
  const path = resolve(file);
  if (inRepo(path)) stop('Keep a private key outside this repository: choose another folder.');
  if (existsSync(path) || existsSync(`${path}.pub`)) stop(`${path} is there already. A key is never written over: what it signed would need a new one.`);
  mkdirSync(dirname(path), { recursive: true });
  sign(['generate', '--write-keys', path, ...(bare ? ['--password', ''] : [])]);
  if (process.platform !== 'win32') chmodSync(path, 0o600);
  console.log(`Private key  ${path}      Keep it to yourself, with a copy in a safe place.`);
  console.log(`Public key   ${path}.pub  "pack" puts it into the plugin file.`);
}

function pack(args) {
  const named = { key: null, out: null };
  const plain = [];
  for (let i = 0; i < args.length; i += 1) {
    if (args[i] === '--key' || args[i] === '--out') named[args[i].slice(2)] = args[(i += 1)] ?? stop(USAGE);
    else plain.push(args[i]);
  }
  if (plain.length !== 1 || !named.key) stop(USAGE);
  const folder = resolve(plain[0]);
  const keyFile = resolve(named.key);
  if (!existsSync(join(folder, 'plugin.toml'))) stop(`${folder} has no plugin.toml.`);
  if (!existsSync(keyFile)) stop(`${keyFile} is not there.`);
  if (!existsSync(`${keyFile}.pub`)) stop(`${keyFile}.pub is not there. It goes into the plugin file.`);
  if (process.platform !== 'win32' && statSync(keyFile).mode & 0o077) console.error(`Note: other users of this PC may read ${keyFile}. "chmod 600" stops that.`);
  const out = resolve(named.out ?? '.');
  mkdirSync(out, { recursive: true });
  const work = mkdtempSync(join(tmpdir(), 'private-plugin-'));
  try {
    const [version, file] = tool(['pack', folder, work], true).trim().split(/\r?\n/);
    // The version is signed too: the app refuses a signature made for another one.
    sign(['sign', '--private-key-path', keyFile, '--app-version', version, file]);
    const made = join(work, 'plugin.starorg');
    tool(['bundle', file, `${keyFile}.pub`, made]);
    // Only a file the app takes is handed over.
    const written = join(out, `${file.slice(work.length + 1).replace(/\.scplugin$/, '')}.starorg`);
    tool(['check', made, `${keyFile}.pub`]);
    copyFileSync(made, written);
    console.log(`Written  ${written}`);
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

function check([file, pub, ...rest]) {
  if (!file || rest.length) stop(USAGE);
  tool(['check', resolve(file), ...(pub ? [resolve(pub)] : [])]);
}

const [what, ...args] = process.argv.slice(2);
try {
  if (what === 'key') key(args);
  else if (what === 'pack') pack(args);
  else if (what === 'check') check(args);
  else stop(USAGE);
} catch (e) {
  if (!(e instanceof Stop)) throw e;
  if (e.message) console.error(e.message);
  process.exitCode = 1;
}
