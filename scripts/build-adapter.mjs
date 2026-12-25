/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * The adapter built (Rust, the wasm32-unknown-unknown target; the threaded ones wasm32-wasip1-threads) and staged as the package ships it: `dist/faustwasm-webclap.wasm`
 * and `dist/THIRD-PARTY-NOTICES.md` — the crates compiled into it (and so into every plugin made with it), each with its
 * own licence files.
 */
import { execFileSync } from 'node:child_process';
import { mkdirSync, readFileSync, renameSync, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { cargoNotices } from './cargo-notices.mjs';

const root = path.join(path.dirname(fileURLToPath(import.meta.url)), '..');
const crate = path.join(root, 'adapter');
const target = 'wasm32-unknown-unknown';
const out = path.join(root, 'dist');

execFileSync('cargo', ['build', '--release'], { cwd: crate, stdio: 'inherit' });
// the single-precision build (Faust's default; the cargo feature "single"), beside the double one
execFileSync('cargo', ['build', '--release', '--features', 'single', '--target-dir', path.join('target', 'single')], { cwd: crate, stdio: 'inherit' });
// the threaded ones (the cargo feature "threads"), of a target whose core and libc know atomics: wasi-libc is in the
// toolchain (rustup target add wasm32-wasip1-threads). The crate may use one unstable feature of Rust, assembly for wasm:
// the two instructions that set an instance's stack and thread-local storage are written in nothing else.
const threaded = 'wasm32-wasip1-threads';
const env = { ...process.env, RUSTC_BOOTSTRAP: 'faustwasm_webclap' };
for (const [dir, features] of [['threads', 'threads'], ['threads-single', 'threads,single']])
  execFileSync('cargo', ['build', '--release', '--target', threaded, '--features', features, '--target-dir', path.join('target', dir)], { cwd: crate, stdio: 'inherit', env });
mkdirSync(out, { recursive: true });

/** A file staged whole, at once: written beside and renamed over — a host reading it meanwhile (an IDE starting) reads the
 *  old one or the new one, never half; and dated now, as a build is (a copy keeps the crate's date on Windows, and the
 *  IDE's freshness check, the adapter's sources against this file, then built it again on every start). */
const stage = (name, data) => {
  const to = path.join(out, name);
  writeFileSync(`${to}.part`, data);
  renameSync(`${to}.part`, to);
};

const { text, count } = cargoNotices({
  manifest: path.join(crate, 'Cargo.toml'),
  target,
  self: 'faustwasm-webclap',
  title: 'The plugin adapter — third-party notices',
  intro: ['The part of a plugin that speaks CLAP (faustwasm-webclap) is built from these Rust crates. Each keeps its licence; their own', 'licence files follow below.'],
});
stage('THIRD-PARTY-NOTICES.md', text);
// the threaded adapters have wasi-libc in them too (its malloc and its threads; musl's)
const libc = ['wasi-libc', 'musl'].map((n) => `## ${n}\n\n\`\`\`\n${readFileSync(path.join(crate, 'notices', `${n}.txt`), 'utf8').trim()}\n\`\`\`\n`);
const threadsText = [text, ...libc].join('\n');
stage('THIRD-PARTY-NOTICES-threads.md', threadsText);
// the same texts as a module (the package's "./notices"): what a plugin carries beside its module
const [says, threadsSays] = ['/** The notices of the crates the adapter is built from — every plugin carries them. */', '/** The same of the threaded adapters, and of the libc in them — a plugin made with one carries these instead. */'];
stage('notices.js', `${says}\nexport const notices = ${JSON.stringify(text)};\n${threadsSays}\nexport const threadsNotices = ${JSON.stringify(threadsText)};\n`);
stage('notices.d.ts', `${says}\nexport declare const notices: string;\n${threadsSays}\nexport declare const threadsNotices: string;\n`);
stage('faustwasm-webclap-double.wasm', readFileSync(path.join(crate, 'target', target, 'release', 'faustwasm_webclap.wasm')));
stage('faustwasm-webclap-threads.wasm', readFileSync(path.join(crate, 'target', 'threads-single', threaded, 'release', 'faustwasm_webclap.wasm')));
stage('faustwasm-webclap-threads-double.wasm', readFileSync(path.join(crate, 'target', 'threads', threaded, 'release', 'faustwasm_webclap.wasm')));
// the (single) adapter last: it is the mark the IDE dates a build by
stage('faustwasm-webclap.wasm', readFileSync(path.join(crate, 'target', 'single', target, 'release', 'faustwasm_webclap.wasm')));
console.log(`staged ${out}: the adapter and the notices of ${count} crates`);
