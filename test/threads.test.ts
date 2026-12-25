// The threaded build: what the module asks of a host and exports, and - its process on a second instance of the module,
// over the same memory - the same sound and the same values as the single-threaded one, the module's data copied once.
// (webclap-host plays a module on one instance only and starts no thread: the small host here is the test's own.)

import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { beforeAll, describe, expect, it } from 'vitest';
import { compilePlugin, type Sounds } from '../src/compile.js';
import { faustTools } from './faust.js';

const FRAMES = 128;
// (a gate and nothing else: what still sounds is a note not let go)
const GATE = `declare options "[nvoices:32]"; freq = hslider("freq", 440, 20, 8000, 0.01); gate = button("gate"); gain = hslider("gain", 0.5, 0, 1, 0.01); process = 0.01 * gate * (freq > 0) * (gain > 0) <: _, _;`;
const SYNTH = `declare name "Threads"; declare options "[nvoices:4]"; import("stdfaust.lib");
freq = hslider("freq", 440, 20, 8000, 0.01); gate = button("gate"); gain = hslider("gain", 0.5, 0, 1, 0.01);
sound = soundfile("s[url:{'a.wav'}]", 1);
process = (0, ((+(1) ~ *(gate)) : int : %(48000)) : sound : !, !, _), os.osc(freq) :> *(gain * hslider("Level", 0.5, 0, 1, 0.01) * en.adsr(0.01, 0.1, 0.8, 0.1, gate)) <: _, _;`;
const SOUNDS: Sounds = { 'a.wav': { sampleRate: 48000, channels: [Float32Array.from({ length: 70000 }, (_, i) => Math.sin(i * 0.03) / 2)] } };

type Fn = (...a: any[]) => any;
/** `fn` as a wasm function: a table takes no other. */
function wasmFn(params: ('i32' | 'i64')[], result: 'i32' | 'i64' | null, fn: Fn): Fn {
  const t = { i32: 0x7f, i64: 0x7e };
  const type = [1, 0x60, params.length, ...params.map((p) => t[p]), ...(result ? [1, t[result]] : [0])];
  const bytes = [0, 0x61, 0x73, 0x6d, 1, 0, 0, 0, 1, type.length, ...type, 2, 7, 1, 1, 0x65, 1, 0x66, 0, 0, 7, 5, 1, 1, 0x66, 0, 0];
  return new WebAssembly.Instance(new WebAssembly.Module(new Uint8Array(bytes)), { e: { f: fn } }).exports.f as Fn;
}

/** A plugin of `bytes`: every main-thread call on one instance; activate, process on `audio` - a second one, attached, if
 *  the module is threaded, else the same. */
function open(bytes: Uint8Array<ArrayBuffer>) {
  const module = new WebAssembly.Module(bytes);
  const threaded = WebAssembly.Module.imports(module).length > 0;
  const shared = threaded ? new WebAssembly.Memory({ initial: 64, maximum: 16384, shared: true }) : null;
  let arg = 0;
  const instance = () =>
    new WebAssembly.Instance(module, {
      ...(shared ? { env: { memory: shared } } : {}),
      wasi: { 'thread-spawn': (a: number) => ((arg = a), 1) },
      wasi_snapshot_preview1: { clock_time_get: () => 0, sched_yield: () => 0, proc_exit: () => 0 },
    }).exports as Record<string, any>;
  const main = instance();
  const memory: WebAssembly.Memory = shared ?? main.memory;
  let audio = main;
  if (threaded) {
    main._initialize();
    audio = instance();
    expect(main.wclap_thread_prepare(1 << 20)).toBeGreaterThan(0);
    audio.wclap_thread_attach(arg);
  }
  const view = () => new DataView(memory.buffer);
  const u32 = (p: number) => view().getUint32(p, true);
  const fn = (x: Record<string, any>, p: number): Fn => x.__indirect_function_table.get(u32(p));
  const struct = (...f: number[]) => f.reduce((p, v, i) => (view().setUint32(p + 4 * i, v, true), p), main.malloc(4 * f.length) as number);
  const text = (s: string) => {
    const p = main.malloc(s.length + 1);
    new Uint8Array(memory.buffer).set([...s].map((c) => c.charCodeAt(0)).concat(0), p);
    return p as number;
  };
  let events: number[] = [];
  let stream = new Uint8Array();
  let saved: number[] = [];
  const at = [
    wasmFn(['i32', 'i32'], 'i32', () => 0), // get_extension
    wasmFn(['i32'], null, () => {}), // request_*
    wasmFn(['i32'], 'i32', () => events.length),
    wasmFn(['i32', 'i32'], 'i32', (_l, i) => events[i]),
    wasmFn(['i32', 'i32'], 'i32', () => 1), // try_push
    wasmFn(['i32', 'i32', 'i64'], 'i64', (_s, p, n) => {
      const part = stream.subarray(0, Number(n));
      new Uint8Array(memory.buffer).set(part, p);
      stream = stream.subarray(part.length);
      return BigInt(part.length);
    }),
    wasmFn(['i32', 'i32', 'i64'], 'i64', (_s, p, n) => (saved.push(...new Uint8Array(memory.buffer).slice(p, p + Number(n))), n)),
  ].map((f) => {
    let k = 0;
    for (const x of new Set([main, audio])) x.__indirect_function_table.set((k = x.__indirect_function_table.grow(1)), f);
    return k;
  });
  const entry = main.clap_entry.value;
  fn(main, entry + 12)(0);
  const factory = fn(main, entry + 20)(text('clap.plugin-factory'));
  const id = u32(fn(main, factory + 4)(factory, 0) + 12);
  const name = text('test');
  const p = fn(main, factory + 8)(factory, struct(1, 2, 0, 0, name, name, name, name, at[0], at[1], at[1], at[1]), id);
  expect(fn(main, p + 8)(p)).toBe(1); // init
  const extension = (n: string) => fn(main, p + 40)(p, text(n)) as number;
  const [params, state] = [extension('clap.params'), extension('clap.state')];
  const webview = extension('clap.webview/3');
  const message = main.malloc(16) as number;
  expect(fn(audio, p + 16)(p, 48000, 1, FRAMES)).toBe(1); // activate
  fn(audio, p + 24)(p);
  const channels = [0, 0].map(() => main.malloc(4 * FRAMES) as number);
  const block = struct(0, 0, FRAMES, 0, 0, struct(struct(...channels), 0, 2, 0, 0, 0), 0, 1, struct(0, at[2], at[3]), struct(0, at[4]), 0, 0);
  const note = main.malloc(40) as number;
  const out = main.malloc(8) as number;
  const info = main.malloc(1320) as number;
  fn(main, params + 4)(p, 0, info);
  const param = u32(info);
  return {
    threaded,
    memory,
    instance,
    /** One block; `key`: struck (or let go) in it. */
    process(key?: number, on = true) {
      const v = view();
      if (key !== undefined) {
        [40, 3, (on ? 0 : 1) << 16, 0, -1, 0, key].forEach((x, i) => v.setInt32(note + 4 * i, x, true));
        v.setFloat64(note + 32, 0.8, true);
      }
      events = key === undefined ? [] : [note];
      fn(audio, p + 36)(p, block);
      return channels.map((c) => new Float32Array(memory.buffer.slice(c, c + 4 * FRAMES)));
    },
    value: () => (fn(main, params + 8)(p, param, out), view().getFloat64(out, true)),
    /** A key struck or let go on its page. */
    page(key: number, on: boolean): number {
      new Uint8Array(memory.buffer)[message] = on ? 10 : 11;
      view().setUint32(message + 1, key, true);
      view().setFloat64(message + 5, 0.7, true);
      return fn(main, webview + 8)(p, message, on ? 13 : 5);
    },
    save: () => ((saved = []), expect(fn(main, state)(p, struct(0, at[6]))).toBe(1), Uint8Array.from(saved)),
    load: (value: number) => {
      stream = new Uint8Array(20);
      const d = new DataView(stream.buffer);
      stream.set([70, 67, 83, 49, 1]);
      d.setUint32(8, param, true);
      d.setFloat64(12, value, true);
      return fn(main, state + 4)(p, struct(0, at[5]));
    },
  };
}

describe('the threaded build', () => {
  let gate: Uint8Array<ArrayBuffer>;
  const made: Record<string, { single: Uint8Array<ArrayBuffer>; threads: Uint8Array<ArrayBuffer> }> = {};
  beforeAll(async () => {
    const { fw, compiler, adapter, adapterSingle } = await faustTools();
    const crate = path.join(import.meta.dirname, '..', 'adapter');
    const threaded = (dir: string, features: string) => {
      execFileSync('cargo', ['build', '--release', '--target', 'wasm32-wasip1-threads', '--features', features, '--target-dir', path.join('target', dir)], { cwd: crate, stdio: 'pipe', env: { ...process.env, RUSTC_BOOTSTRAP: 'faustwasm_webclap' } });
      return new Uint8Array(readFileSync(path.join(crate, 'target', dir, 'wasm32-wasip1-threads', 'release', 'deps', 'faustwasm_webclap.wasm')));
    };
    const plain = { single: adapterSingle, double: adapter };
    const threads = { single: threaded('threads-single', 'threads,single'), double: threaded('threads', 'threads') };
    for (const [precision, args] of [['single', '-ftz 2'], ['double', '-ftz 2 -double']]) {
      const build = async (a: any) => compilePlugin(fw, compiler, a, SYNTH, { id: 'com.example.threads' }, { args, sounds: SOUNDS });
      const [one, two] = [await build(plain), await build({ ...plain, threads })];
      expect(two.tail).toBe(one.tail);
      made[precision] = { single: one.module, threads: two.module };
    }
    gate = (await compilePlugin(fw, compiler, { ...plain, threads }, GATE, { id: 'com.example.gate', gui: { width: 200, height: 100 } }, { args: '-ftz 2' })).module;
  }, 300_000);

  for (const precision of ['single', 'double']) {
    it(`${precision}: imports its shared memory and WASI, exports what a second instance needs`, () => {
      const module = new WebAssembly.Module(made[precision].threads);
      const imports = WebAssembly.Module.imports(module);
      expect(imports.filter((i) => i.kind === 'memory').map((i) => `${i.module}.${i.name}`)).toEqual(['env.memory']);
      expect([...new Set(imports.filter((i) => i.kind !== 'memory').map((i) => i.module))].sort()).toEqual(['wasi', 'wasi_snapshot_preview1']);
      const names = WebAssembly.Module.exports(module).map((e) => e.name);
      for (const n of ['clap_entry', 'malloc', 'free', 'memory', '_initialize', '__indirect_function_table', 'wasi_thread_start', 'wclap_thread_abi_version', 'wclap_thread_prepare', 'wclap_thread_attach', 'wclap_thread_join']) expect(names).toContain(n);
      // (the plain one as ever: a module without imports)
      expect(WebAssembly.Module.imports(new WebAssembly.Module(made[precision].single))).toEqual([]);
    });
    it(`${precision}: process on a second instance sounds as on one, a state loaded meanwhile too`, () => {
      const [one, two] = [open(made[precision].single), open(made[precision].threads)];
      expect(two.threaded).toBe(true);
      let peak = 0;
      for (let b = 0; b < 400; b++) {
        if (b === 100) {
          for (const h of [one, two]) {
            expect(h.load(0.25)).toBe(1);
            // (read and saved as loaded, before the next block has taken it)
            expect(h.value()).toBe(0.25);
          }
          expect(two.save()).toEqual(one.save());
        }
        // (a third instance starts meanwhile: the module's data is not copied again)
        if (b === 150) two.instance();
        const [x, y] = [one, two].map((h) => h.process(b === 5 || b === 200 ? 60 : undefined, b === 5));
        expect(y).toEqual(x);
        for (const v of x[0]) peak = Math.max(peak, Math.abs(v));
      }
      expect(peak).toBeGreaterThan(0.05);
    });
  }
  it('a key struck twice, both releases with the queue of the page full: neither note hangs', () => {
    const h = open(gate);
    const page = (key: number, on: boolean) => expect(h.page(key, on)).toBe(1);
    page(1, true);
    page(60, true);
    page(1, false);
    for (let k = 0; k < 29; k++) page(70 + k, true); // (32: full)
    page(60, false);
    h.process(); // (up to the release of key 1, struck in this block: the queue has room again)
    page(60, true);
    page(2, true);
    page(60, false);
    for (let b = 0; b < 20; b++) h.process();
    page(2, false);
    for (let k = 0; k < 29; k++) page(70 + k, false);
    for (let b = 0; b < 20; b++) h.process();
    expect(Math.max(...h.process()[0])).toBe(0);
  });
  it('a plain adapter given for threads is refused', async () => {
    const { fw, compiler, adapter, adapterSingle } = await faustTools();
    const plain = { single: adapterSingle, double: adapter };
    await expect(compilePlugin(fw, compiler, { ...plain, threads: plain }, SYNTH, { id: 'com.example.threads' }, { sounds: SOUNDS })).rejects.toThrow('not a threaded one');
  });
});
