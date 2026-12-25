/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * Several wasm modules made one (in place of binaryen's wasm-merge): modules given
 * as [name, bytes]; each one's imports from another of them resolved against that one's exports; one module out, without
 * imports - but the first module's shared memory and WASI, when it is the threaded adapter. The case is narrow: one memory and one table (the first module's — the others import the memory), functions,
 * globals, types, data and element segments renumbered, custom sections dropped. No dependencies: it runs in a browser as
 * in Node.
 */

import { Reader } from './leb.js';

const enc = new TextEncoder();

/** Bytes written one after another (no spreading of long arrays into a call). */
class Out {
  private buf: Uint8Array<ArrayBuffer> = new Uint8Array(1 << 16);
  length = 0;
  private room(n: number): void {
    if (this.length + n <= this.buf.length) return;
    let size = this.buf.length * 2;
    while (size < this.length + n) size *= 2;
    const next = new Uint8Array(size);
    next.set(this.buf.subarray(0, this.length));
    this.buf = next;
  }
  byte(x: number): this {
    this.room(1);
    this.buf[this.length++] = x;
    return this;
  }
  u32(v: number): this {
    do {
      let x = v & 0x7f;
      v >>>= 7;
      if (v) x |= 0x80;
      this.byte(x);
    } while (v);
    return this;
  }
  bytes(b: ArrayLike<number>): this {
    this.room(b.length);
    this.buf.set(b, this.length);
    this.length += b.length;
    return this;
  }
  str(s: string): this {
    const b = enc.encode(s);
    return this.u32(b.length).bytes(b);
  }
  done(): Uint8Array<ArrayBuffer> {
    return this.buf.slice(0, this.length);
  }
}

interface Import {
  module: string;
  name: string;
  kind: number;
  /** What follows the kind: a function's type index, a memory's limits. */
  desc: Uint8Array;
}
interface Global {
  type: [number, number];
  init: [number, number];
}
interface Module {
  bytes: Uint8Array;
  types: Uint8Array[];
  imports: Import[];
  funcs: number[];
  tables: Uint8Array[];
  memories: Uint8Array[];
  globals: Global[];
  exports: { name: string; kind: number; index: number }[];
  start: number | null;
  elems: Uint8Array | null;
  codes: Uint8Array[];
  datas: Uint8Array | null;
  dataCount: number | null;
}
interface IndexMap {
  func(i: number): number;
  global(i: number): number;
  type(i: number): number;
  data(i: number): number;
}

/** A table's or a memory's limits, read past. */
function limits(r: Reader): void {
  const flag = r.byte();
  r.u32();
  if (flag & 1) r.u32();
}

/** A constant expression (a global's init, a segment's offset): its instructions up to end, renumbered into `out`. */
function constExpr(r: Reader, out: Out, map: Pick<IndexMap, 'func' | 'global'>): void {
  for (;;) {
    const op = r.byte();
    out.byte(op);
    if (op === 0x0b) return;
    if (op === 0x41 || op === 0x42) out.bytes(r.sleb());
    else if (op === 0x43) out.bytes(r.bytes(4));
    else if (op === 0x44) out.bytes(r.bytes(8));
    else if (op === 0x23) out.u32(map.global(r.u32()));
    else if (op === 0xd2) out.u32(map.func(r.u32()));
    else if (op === 0xd0) out.byte(r.byte());
    else if (op === 0x6a || op === 0x6b || op === 0x6c || op === 0x7c || op === 0x7d || op === 0x7e) {
      // (numeric: no immediates)
    } else throw new Error(`constant expression: opcode 0x${op.toString(16)}`);
  }
}
const same = { func: (i: number) => i, global: (i: number) => i };

/** A module's export names (its export section read). */
export function exportNames(bytes: Uint8Array): string[] {
  return parse(bytes).exports.map((e) => e.name);
}
function parse(bytes: Uint8Array): Module {
  if (bytes[0] !== 0 || bytes[1] !== 0x61 || bytes[2] !== 0x73 || bytes[3] !== 0x6d) throw new Error('not a wasm module');
  const r = new Reader(bytes, 8);
  const m: Module = {
    bytes,
    types: [],
    imports: [],
    funcs: [],
    tables: [],
    memories: [],
    globals: [],
    exports: [],
    start: null,
    elems: null,
    codes: [],
    datas: null,
    dataCount: null,
  };
  while (!r.done()) {
    const id = r.byte();
    const size = r.u32();
    const s = new Reader(bytes, r.at, r.at + size);
    r.at += size;
    const whole = (from: number) => bytes.subarray(from, s.at);
    if (id === 0) continue;
    if (id === 1)
      for (let n = s.u32(); n--;) {
        const from = s.at;
        s.byte();
        s.bytes(s.u32());
        s.bytes(s.u32());
        m.types.push(whole(from));
      }
    else if (id === 2)
      for (let n = s.u32(); n--;) {
        const module = s.name();
        const name = s.name();
        const kind = s.byte();
        const from = s.at;
        if (kind === 0) s.u32();
        else if (kind === 1) (s.byte(), limits(s));
        else if (kind === 2) limits(s);
        else (s.byte(), s.byte());
        m.imports.push({ module, name, kind, desc: whole(from) });
      }
    else if (id === 3) for (let n = s.u32(); n--;) m.funcs.push(s.u32());
    else if (id === 4)
      for (let n = s.u32(); n--;) {
        const from = s.at;
        s.byte();
        limits(s);
        m.tables.push(whole(from));
      }
    else if (id === 5)
      for (let n = s.u32(); n--;) {
        const from = s.at;
        limits(s);
        m.memories.push(whole(from));
      }
    else if (id === 6)
      for (let n = s.u32(); n--;) {
        const type: [number, number] = [s.byte(), s.byte()];
        const from = s.at;
        constExpr(s, new Out(), same);
        m.globals.push({ type, init: [from, s.at] });
      }
    else if (id === 7)
      for (let n = s.u32(); n--;) {
        const name = s.name();
        m.exports.push({ name, kind: s.byte(), index: s.u32() });
      }
    else if (id === 8) m.start = s.u32();
    else if (id === 9) m.elems = bytes.subarray(s.at, s.end);
    else if (id === 10) for (let n = s.u32(); n--;) m.codes.push(s.bytes(s.u32()));
    else if (id === 11) m.datas = bytes.subarray(s.at, s.end);
    else if (id === 12) m.dataCount = s.u32();
    else throw new Error(`section ${id} not read`);
  }
  return m;
}

// ---- instructions: one body walked, its indices renumbered -----------------------------------------------------------
function body(code: Uint8Array, map: IndexMap, into: Out): void {
  const r = new Reader(code);
  const out = new Out();
  // (its locals as they are)
  const groups = r.u32();
  out.u32(groups);
  for (let g = 0; g < groups; g++) out.u32(r.u32()).byte(r.byte());
  while (!r.done()) {
    const op = r.byte();
    out.byte(op);
    if (op === 0x02 || op === 0x03 || op === 0x04) {
      // (a block type: empty, a value type, or a type index — a positive s33)
      const t = r.b[r.at];
      if (t === 0x40 || (t >= 0x6f && t <= 0x7f)) out.byte(r.byte());
      else out.u32(map.type(r.u32()));
    } else if (op === 0x0c || op === 0x0d) out.u32(r.u32());
    else if (op === 0x0e) {
      const n = r.u32();
      out.u32(n);
      for (let k = 0; k <= n; k++) out.u32(r.u32());
    } else if (op === 0x10 || op === 0x12) out.u32(map.func(r.u32()));
    else if (op === 0x11 || op === 0x13) out.u32(map.type(r.u32())).u32(r.u32());
    else if (op === 0x1c) {
      const n = r.u32();
      out.u32(n).bytes(r.bytes(n));
    } else if (op >= 0x20 && op <= 0x22) out.u32(r.u32());
    else if (op === 0x23 || op === 0x24) out.u32(map.global(r.u32()));
    else if (op === 0x25 || op === 0x26) out.u32(r.u32());
    else if (op >= 0x28 && op <= 0x3e) out.u32(r.u32()).u32(r.u32());
    else if (op === 0x3f || op === 0x40) out.byte(r.byte());
    else if (op === 0x41 || op === 0x42) out.bytes(r.sleb());
    else if (op === 0x43) out.bytes(r.bytes(4));
    else if (op === 0x44) out.bytes(r.bytes(8));
    else if (op === 0xd0) out.byte(r.byte());
    else if (op === 0xd2) out.u32(map.func(r.u32()));
    else if (op === 0xfc) {
      const sub = r.u32();
      out.u32(sub);
      if (sub <= 7) {
        // (saturating truncations: no immediates)
      } else if (sub === 8) out.u32(map.data(r.u32())).byte(r.byte());
      else if (sub === 9) out.u32(map.data(r.u32()));
      else if (sub === 10) out.byte(r.byte()).byte(r.byte());
      else if (sub === 11) out.byte(r.byte());
      else if (sub === 12 || sub === 14) out.u32(r.u32()).u32(r.u32());
      else if (sub === 13 || (sub >= 15 && sub <= 17)) out.u32(r.u32());
      else throw new Error(`0xfc ${sub} not read`);
    } else if (op === 0xfe) {
      // (atomics: the fence's one byte, else an alignment and an offset)
      const sub = r.u32();
      out.u32(sub);
      if (sub === 0x03) out.byte(r.byte());
      else if (sub <= 0x02 || (sub >= 0x10 && sub <= 0x4e)) out.u32(r.u32()).u32(r.u32());
      else throw new Error(`0xfe ${sub} not read`);
    } else if (op >= 0x45 && op <= 0xc4) {
      // (numeric: no immediates)
    } else if (op === 0x00 || op === 0x01 || op === 0x05 || op === 0x0b || op === 0x0f || op === 0x1a || op === 0x1b || op === 0xd1) {
      // (control and parametric: no immediates)
    } else throw new Error(`opcode 0x${op.toString(16)} not read`);
  }
  const b = out.done();
  into.u32(b.length).bytes(b);
}

/** Element segments (flags 0: an offset, function indices — what Rust's linker writes), renumbered. */
function elements(bytes: Uint8Array, map: IndexMap, out: Out): void {
  const r = new Reader(bytes);
  const n = r.u32();
  out.u32(n);
  for (let k = 0; k < n; k++) {
    const flags = r.u32();
    if (flags !== 0) throw new Error(`element segment flags ${flags} not read`);
    out.byte(0);
    constExpr(r, out, map);
    const count = r.u32();
    out.u32(count);
    for (let i = 0; i < count; i++) out.u32(map.func(r.u32()));
  }
}

/** Data segments, each as an entry (active ones' offsets renumbered); their count. */
function dataSegments(bytes: Uint8Array, map: IndexMap, out: Out): number {
  const r = new Reader(bytes);
  const count = r.u32();
  for (let n = count; n--;) {
    const flags = r.u32();
    out.u32(flags);
    if (flags === 2) out.u32(r.u32());
    if (flags === 0 || flags === 2) constExpr(r, out, map);
    const len = r.u32();
    out.u32(len).bytes(r.bytes(len));
  }
  return count;
}

/**
 * One module of several: [[name, bytes], …] — the first is the host of the memory and the table, and its exports are the
 * merged module's; an import "<name>.x" is the export x of the module given that name. Returns a module without imports,
 * or with what the first one imports of its host: a memory, WASI's functions.
 * A part given `{ data: false }` leaves its data segments behind (libfaust's JSON at address 0, which nothing reads —
 * a body that does read its data is refused).
 */
export function mergeWasm(parts: ([string, Uint8Array] | [string, Uint8Array, { data: false }])[]): Uint8Array<ArrayBuffer> {
  const mods = parts.map(([name, bytes, opts]) => {
    const m = parse(bytes);
    if (opts?.data === false) [m.datas, m.dataCount] = [null, null];
    return {
      name,
      m,
      importedFuncs: m.imports.filter((i) => i.kind === 0),
      importedGlobals: m.imports.filter((i) => i.kind === 3),
      funcBase: 0,
      globalBase: 0,
      dataBase: 0,
      typeMap: [] as number[],
      map: null as unknown as IndexMap,
    };
  });
  type Mod = (typeof mods)[number];
  const byName = new Map(mods.map((x) => [x.name, x]));
  // types: all of them, each once
  const types: Uint8Array[] = [];
  const typeKey = new Map<string, number>();
  for (const x of mods)
    x.typeMap = x.m.types.map((t) => {
      const k = t.join(',');
      if (!typeKey.has(k)) (typeKey.set(k, types.length), types.push(t));
      return typeKey.get(k)!;
    });
  // what the first one's host gives it stays imported: a shared memory, WASI (its thread-spawn too)
  const kept = mods[0].m.imports.filter((i) => i.kind === 2 || (i.kind === 0 && !byName.has(i.module) && /^wasi(_snapshot_preview1)?$/.test(i.module)));
  const keptFuncs = kept.filter((i) => i.kind === 0);
  // (a global is each instance's own: a Faust module that kept something in one would lose it between two threads)
  if (kept.some((i) => i.kind === 2) && mods.slice(1).some((x) => x.m.globals.some((g) => g.type[1] === 1))) throw new Error('a module that changes a global of its own - not for two threads');
  // defined functions, globals and data in the merged numbering: module by module, the functions after the imported ones
  let funcs = keptFuncs.length;
  let globals = 0;
  let datas = 0;
  for (const x of mods) {
    x.funcBase = funcs;
    x.globalBase = globals;
    x.dataBase = datas;
    funcs += x.m.funcs.length;
    globals += x.m.globals.length;
    datas += x.m.dataCount ?? (x.m.datas ? new Reader(x.m.datas).u32() : 0);
  }
  const provider = (x: Mod, imp: Import): Mod => {
    const from = byName.get(imp.module);
    if (!from) throw new Error(`${x.name} imports ${imp.module}.${imp.name}: no such module`);
    return from;
  };
  const exported = (x: Mod, name: string, kind: number): number => {
    const e = x.m.exports.find((e) => e.name === name && e.kind === kind);
    if (!e) throw new Error(`${x.name} exports no ${name}`);
    return e.index;
  };
  // an index of a module in the merged numbering (an import: its provider's)
  const funcOf = (x: Mod, i: number): number => {
    if (i >= x.importedFuncs.length) return x.funcBase + i - x.importedFuncs.length;
    const imp = x.importedFuncs[i];
    if (keptFuncs.includes(imp)) return keptFuncs.indexOf(imp);
    const from = provider(x, imp);
    return funcOf(from, exported(from, imp.name, 0));
  };
  const globalOf = (x: Mod, i: number): number => {
    if (i >= x.importedGlobals.length) return x.globalBase + i - x.importedGlobals.length;
    const imp = x.importedGlobals[i];
    const from = provider(x, imp);
    return globalOf(from, exported(from, imp.name, 3));
  };
  for (const x of mods)
    x.map = {
      func: (i) => funcOf(x, i),
      global: (i) => globalOf(x, i),
      type: (i) => x.typeMap[i],
      data: (i) => {
        if (!x.m.datas) throw new Error(`${x.name} reads a data segment it was merged without`);
        return x.dataBase + i;
      },
    };

  const [host] = mods;
  const out = new Out().bytes([0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00]);
  const section = (id: number, fill: (s: Out) => void) => {
    const s = new Out();
    fill(s);
    const b = s.done();
    out.byte(id).u32(b.length).bytes(b);
  };
  section(1, (s) => {
    s.u32(types.length);
    for (const t of types) s.bytes(t);
  });
  if (kept.length)
    section(2, (s) => {
      s.u32(kept.length);
      for (const i of kept) {
        s.str(i.module).str(i.name).byte(i.kind);
        if (i.kind === 0) s.u32(host.typeMap[new Reader(i.desc).u32()]);
        else s.bytes(i.desc);
      }
    });
  section(3, (s) => {
    s.u32(funcs - keptFuncs.length);
    for (const x of mods) for (const t of x.m.funcs) s.u32(x.typeMap[t]);
  });
  if (host.m.tables.length)
    section(4, (s) => {
      s.u32(host.m.tables.length);
      for (const t of host.m.tables) s.bytes(t);
    });
  if (host.m.memories.length)
    section(5, (s) => {
      s.u32(host.m.memories.length);
      for (const t of host.m.memories) s.bytes(t);
    });
  section(6, (s) => {
    s.u32(globals);
    for (const x of mods)
      for (const g of x.m.globals) {
        s.byte(g.type[0]).byte(g.type[1]);
        constExpr(new Reader(x.m.bytes, g.init[0], g.init[1]), s, x.map);
      }
  });
  // exports: the host's (the plugin's entry, its memory, malloc, its table)
  section(7, (s) => {
    s.u32(host.m.exports.length);
    for (const e of host.m.exports)
      s.str(e.name)
        .byte(e.kind)
        .u32(e.kind === 0 ? host.map.func(e.index) : e.kind === 3 ? host.map.global(e.index) : e.index);
  });
  const starts = mods.filter((x) => x.m.start !== null);
  if (starts.length > 1) throw new Error('more than one start');
  if (starts.length) section(8, (s) => s.u32(starts[0].map.func(starts[0].m.start!)));
  // element segments: the host's only (the others have no table), their functions renumbered
  if (host.m.elems) section(9, (s) => elements(host.m.elems!, host.map, s));
  if (datas && mods.some((x) => x.m.dataCount !== null)) section(12, (s) => s.u32(datas));
  section(10, (s) => {
    s.u32(funcs - keptFuncs.length);
    for (const x of mods) for (const c of x.m.codes) body(c, x.map, s);
  });
  if (datas)
    section(11, (s) => {
      s.u32(datas);
      for (const x of mods) if (x.m.datas) dataSegments(x.m.datas, x.map, s);
    });
  return out.done();
}
