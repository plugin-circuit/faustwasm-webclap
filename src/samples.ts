/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * A patch's samples carried in its plugin: a host need have no file system (a web host
 * has none), so the decoded samples lie in the module itself — one data segment above the memory the module had, its
 * place written into the config block (308 at, 312 length). The adapter makes faustwasm's soundfile structures from it
 * as it starts (adapter/src/samples.rs) and gives each the pointer after its `init`, as faustwasm does: a soundfile of
 * the "faust" module to every voice, one of an instrument's effect to its effect (faustwasm gives the voices alone).
 *
 * The segment's layout (little endian; the adapter reads it):
 *   0 count u32 | count × { 0 index u32 (the soundfile's zone in its module's DSP), 4 parts u32, 8 channels u32
 *                           (the most of its parts, at least 1), 12 table u32 (where its parts' entries are, from 0),
 *                           16 module u32 (0 the "faust" module's - the voices' -, 1 the effect's) }
 *   each part's entry { 0 length u32 (frames), 4 sample rate u32, 8 channels u32, 12 data u32 (from 0: its channels'
 *   samples one after another, f32) }
 */

import { Reader, sleb32, uleb } from './leb.js';

/** One soundfile of the patch: its zone in its module's DSP — the "faust" module's, or the effect's (`effect`) — and its parts (`soundfile("x[url:{'a';'b'}]", n)`
 *  names two), each decoded — what faustwasm's AudioData holds. */
export interface PluginSample {
  index: number;
  effect?: boolean;
  parts: { sampleRate: number; channels: Float32Array[] }[];
}

/** faustwasm's Soundfile.MAX_SOUNDFILE_PARTS. */
export const MAX_SOUNDFILE_PARTS = 256;
/** The soundfiles a plugin carries (adapter/src/samples.rs MAX_SOUNDFILES). */
export const MAX_SOUNDFILES = 16;

/** A soundfile's entry in the segment, in bytes. */
const ENTRY = 20;

/** The samples as the segment the adapter reads. */
export function samplesBlob(samples: PluginSample[]): Uint8Array<ArrayBuffer> {
  // (the adapter holds MAX_SOUNDFILES; a 17th soundfile's zone stayed unset in every voice — the DSP read whatever the
  // memory held; review 2026-11-20, R1)
  if (samples.length > MAX_SOUNDFILES) throw new Error(`${samples.length} soundfiles — a plugin carries at most ${MAX_SOUNDFILES}`);
  for (const s of samples) {
    if (!s.parts.length) throw new Error('a soundfile without parts');
    if (s.parts.length > MAX_SOUNDFILE_PARTS) throw new Error(`a soundfile of ${s.parts.length} parts — faustwasm holds ${MAX_SOUNDFILE_PARTS}`);
  }
  const head = 4 + samples.length * ENTRY;
  const tables = samples.reduce((n, s) => n + s.parts.length * 16, 0);
  const data = samples.reduce((n, s) => n + s.parts.reduce((m, p) => m + p.channels.reduce((k, c) => k + c.length * 4, 0), 0), 0);
  const out = new Uint8Array(head + tables + data);
  const d = new DataView(out.buffer);
  d.setUint32(0, samples.length, true);
  let table = head;
  let at = head + tables;
  samples.forEach((s, k) => {
    const e = 4 + k * ENTRY;
    d.setUint32(e, s.index, true);
    d.setUint32(e + 4, s.parts.length, true);
    d.setUint32(e + 8, Math.max(1, ...s.parts.map((p) => p.channels.length)), true);
    d.setUint32(e + 12, table, true);
    d.setUint32(e + 16, s.effect ? 1 : 0, true);
    for (const p of s.parts) {
      const frames = p.channels[0]?.length ?? 0;
      d.setUint32(table, frames, true);
      d.setUint32(table + 4, p.sampleRate, true);
      d.setUint32(table + 8, p.channels.length, true);
      d.setUint32(table + 12, at, true);
      table += 16;
      for (const c of p.channels) {
        if (c.length !== frames) throw new Error('a part whose channels differ in length');
        new Float32Array(out.buffer, at, c.length).set(c);
        at += c.length * 4;
      }
    }
  });
  return out;
}


/**
 * The module with `blob` as one more data segment (the samples, the config's tables), at the end of the memory it had (its minimum grown to hold it), and
 * its place written into the config block found by `magic` — a copy.
 *
 * In a threaded module (its memory imported, shared) every instance would write an active segment again, over what the
 * plugin made of it since: the segment is passive there, and a start function before the module's own copies it once
 * (once: startWithData).
 */
export function withData(module: Uint8Array, blob: Uint8Array, magic: Uint8Array, atField: number): Uint8Array<ArrayBuffer> {
  const u8 = (a: ArrayLike<number>) => Uint8Array.from(a);
  const parts: Uint8Array[] = [module.subarray(0, 8)];
  const sections: [number, Uint8Array][] = [];
  let place = -1;
  let sawData = false;
  // a threaded module's: its new function's type and index, its data segment's
  let shared = false;
  let type = 0;
  let func = 0;
  let segment = 0;
  let start = -1;
  const grow = (min: number, max: number | null, bytes: number) => {
    place = min * 65536;
    const grown = min + Math.ceil(bytes / 65536);
    if (max !== null && max < grown) throw new Error(`its data needs ${grown} pages; the module allows ${max}`);
    return grown;
  };
  // (a list section with one more entry at its end)
  const longer = (body: Uint8Array, entry: ArrayLike<number>) => {
    const s = new Reader(body);
    const n = s.u32();
    return { n, body: concat([u8(uleb(n + 1)), body.subarray(s.at), u8(entry)]) };
  };
  const r = new Reader(module, 8);
  while (r.at < module.length) {
    const id = module[r.at++];
    const size = r.u32();
    const body = module.subarray(r.at, r.at + size);
    r.at += size;
    let out: Uint8Array = body;
    if (id === 2) {
      const s = new Reader(body);
      for (let n = s.u32(); n--;) {
        s.name();
        s.name();
        const kind = s.byte();
        if (kind === 0) (s.u32(), func++);
        else if (kind === 2 && body[s.at] === 3) {
          const at = ++s.at;
          const min = s.u32();
          const max = s.u32();
          shared = true;
          // (a flag of 16 bytes before the blob: 0 not copied yet, 1 being copied, 2 there)
          out = concat([body.subarray(0, at), u8([...uleb(grow(min, max, FLAG + blob.length)), ...uleb(max)]), body.subarray(s.at)]);
        } else throw new Error(`an import of kind ${kind} not read`);
      }
    } else if (id === 5) {
      // the memory: one, its minimum grown by the pages the blob needs
      const s = new Reader(body);
      if (s.u32() !== 1) throw new Error('a plugin module of more than one memory');
      const flag = body[s.at++];
      const min = s.u32();
      const max = flag & 1 ? s.u32() : null;
      const grown = grow(min, max, blob.length);
      out = concat([u8([1, flag, ...uleb(grown), ...(max !== null ? uleb(max) : [])]), body.subarray(s.at)]);
    } else if (id === 11) {
      // the data: one segment more — active, memory 0, at the place
      if (place < 0) throw new Error('the data section before the memory');
      const s = new Reader(body);
      const n = s.u32();
      out = concat([u8(uleb(n + 1)), body.subarray(s.at), u8([...(shared ? [1] : [0, 0x41, ...sleb32(place), 0x0b]), ...uleb(blob.length)])]);
      sawData = true;
    } else if (id === 12) {
      segment = new Reader(body).u32();
      out = u8(uleb(segment + 1));
    } else if (id === 8) {
      start = new Reader(body).u32();
    }
    sections.push([id, out]);
  }
  if (shared) {
    if (start < 0) throw new Error('a threaded module without a start function (its own data)');
    // one function more, of a type of its own (the types and the functions come before the imports' count is known)
    for (const s of sections) {
      if (s[0] === 1) ({ n: type, body: s[1] } = longer(s[1], [0x60, 0, 0]));
      else if (s[0] === 3) {
        const l = longer(s[1], uleb(type));
        func += l.n;
        s[1] = l.body;
      } else if (s[0] === 8) s[1] = u8(uleb(func));
      else if (s[0] === 10) s[1] = longer(s[1], startWithData(place, blob.length, segment, start)).body;
    }
    place += FLAG;
  }
  for (const [id, body] of sections) {
    parts.push(u8([id, ...uleb(body.length + (id === 11 ? blob.length : 0))]), body);
    if (id === 11) parts.push(blob);
  }
  if (!sawData) throw new Error('a plugin module without data (its config block)');
  const bytes = concat(parts);
  const at = indexOf(bytes, magic);
  if (at < 0) throw new Error('the plugin has no config block');
  const d = new DataView(bytes.buffer);
  d.setUint32(at + atField, place, true);
  d.setUint32(at + atField + 4, blob.length, true);
  return bytes;
}

/** The room of the flag before a threaded module's blob (the blob as aligned as without). */
const FLAG = 16;
/** A function's code, its size before it: the first instance copies segment `segment` behind the flag at `flag`, one that
 *  starts meanwhile waits for it, a later one finds it there (as wasm-ld's own start function does with the module's
 *  data); then `next`, the start function there was. */
function startWithData(flag: number, length: number, segment: number, next: number): number[] {
  const [at, to] = [[0x41, ...sleb32(flag)], [0x41, ...sleb32(flag + FLAG)]];
  // prettier-ignore
  const code = [
    0, // no locals
    0x02, 0x40, 0x02, 0x40, 0x02, 0x40, // three blocks: there, being copied, not yet
    ...at, 0x41, 0, 0x41, 1, 0xfe, 0x48, 2, 0, // i32.atomic.rmw.cmpxchg flag 0 -> 1
    0x0e, 2, 0, 1, 2, // br_table
    0x0b,
    ...to, 0x41, 0, 0x41, ...sleb32(length), 0xfc, 8, ...uleb(segment), 0, // memory.init
    ...at, 0x41, 2, 0xfe, 0x17, 2, 0, // i32.atomic.store flag 2
    ...at, 0x41, 0x7f, 0xfe, 0, 2, 0, 0x1a, // memory.atomic.notify all
    0x0c, 1, // br: there
    0x0b,
    ...at, 0x41, 1, 0x42, 0x7f, 0xfe, 1, 2, 0, 0x1a, // memory.atomic.wait32 while 1
    0x0b,
    0xfc, 9, ...uleb(segment), // data.drop
    0x10, ...uleb(next), // call
    0x0b,
  ];
  return [...uleb(code.length), ...code];
}

function concat(parts: Uint8Array[]): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
}

function indexOf(hay: Uint8Array, needle: Uint8Array): number {
  outer: for (let i = 0; i + needle.length <= hay.length; i++) {
    for (let k = 0; k < needle.length; k++) if (hay[i + k] !== needle[k]) continue outer;
    return i;
  }
  return -1;
}
