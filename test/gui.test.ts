/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

// A plugin's page and the plugin understand each other: the page's messages (src/gui.ts) given to the built plugin as a
// host hands them over, the plugin's answer read by the page's own reader — and plugin.json names what the plugin has.

import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { faustParts } from '../src/compile.js';
import { ClapHost } from '@faustwave/webclap-host';
import { faustTools } from './faust.js';
import { pluginDescription, pluginModule, type PluginInfo } from '../src/plugin.js';
import { PluginGui, askMessage, gestureMessage, hostMessage, noteMessage, readHost, readState, releaseMessage, resizeMessage, valueMessage, type PluginDescription } from '../src/gui.js';

const SOURCE = `declare options "[nvoices:2]";
import("stdfaust.lib");
freq = hslider("freq", 440, 20, 8000, 0.01);
gain = hslider("gain", 0.5, 0, 1, 0.01);
gate = button("gate");
cut = hslider("h:filter/cut[unit:Hz][scale:log]", 2400, 200, 9000, 1);
hard = checkbox("hard");
wave = nentry("v:osc/wave[style:menu{'Saw':0;'Soft saw':1}]", 0, 0, 1, 1);
lfo = os.osc(3) : hbargraph("lfo", -1, 1);
process = os.sawtooth(freq) * (1 - wave * 0.5) : fi.lowpass(2, cut * (1 + lfo * 0.01)) : *(gate * gain * (1 + hard)) <: _, _;
effect = _, _ : attach(_, 0.75 : vbargraph("level", 0, 1)), _;`;

const INFO: PluginInfo = { id: 'com.example.ui', name: 'Ui', vendor: 'Example', version: '1.0.0', voices: 2, gui: { width: 640, height: 400 } };
let host: ClapHost;
let description: PluginDescription;
/** Two more of the same plugin, side by side: one struck by its page, one by the host. */
let byPage: ClapHost;
let byHost: ClapHost;
/** An effect: it takes no notes. */
let effectOnly: ClapHost;
/** Two more for the page's taps: the plain one, and one whose patch hears MIDI channel 3 only. */
let tapper: ClapHost;
let onThree: ClapHost;
/** Two more: a control written and a key struck in one go — by the page, and by the host. */
let ordered: ClapHost;
let orderedByHost: ClapHost;

beforeAll(async () => {
  const { fw, compiler, adapter } = await faustTools();
  const { faust, effect } = await faustParts(fw, compiler, SOURCE, { voices: 2, args: '-ftz 2 -double' });
  description = pluginDescription(faust.json, effect.json, INFO);
  host = await ClapHost.load(pluginModule(adapter, faust, effect, INFO));
  host.activate(48000, 128, 96);
  byPage = await ClapHost.load(pluginModule(adapter, faust, effect, INFO));
  byHost = await ClapHost.load(pluginModule(adapter, faust, effect, INFO));
  for (const h of [byPage, byHost]) h.activate(48000, 128, 96);
  const fx = await faustParts(fw, compiler, 'import("stdfaust.lib");\ng = hslider("g", 0.5, 0, 1, 0.01);\nprocess = *(g), *(g);', { args: '-ftz 2 -double' });
  effectOnly = await ClapHost.load(pluginModule(adapter, fx.faust, fx.effect, { id: 'com.example.fx', name: 'Fx', vendor: 'Example', version: '1.0.0', gui: { width: 320, height: 200 } }));
  effectOnly.activate(48000, 128, 96);
  tapper = await ClapHost.load(pluginModule(adapter, faust, effect, INFO));
  tapper.activate(48000, 128, 96);
  ordered = await ClapHost.load(pluginModule(adapter, faust, effect, INFO));
  orderedByHost = await ClapHost.load(pluginModule(adapter, faust, effect, INFO));
  for (const h of [ordered, orderedByHost]) h.activate(48000, 128, 96);
  const three = await faustParts(fw, compiler, SOURCE.replace('[nvoices:2]', '[nvoices:2][midichannel:3]'), { voices: 2, args: '-ftz 2 -double' });
  onThree = await ClapHost.load(pluginModule(adapter, three.faust, three.effect, INFO));
  onThree.activate(48000, 128, 96);
}, 180_000);

/** The page asks; what the plugin sent it, read as the page reads it. */
const ask = () => {
  expect(host.fromPage(askMessage())).toBe(true);
  return readState(host.toPage.at(-1)!, description)!;
};

describe("a plugin's page", () => {
  it('plugin.json names what the plugin has: its controls with the ids the host knows, and its bargraphs (no params)', () => {
    expect(description).toMatchObject({ id: 'com.example.ui', name: 'Ui', vendor: 'Example', version: '1.0.0', instrument: true, voices: 2 });
    // its features: what the plugin itself tells a host (its descriptor)
    expect(description.features).toEqual(host.descriptor.features);
    expect(description.features).toEqual(['instrument', 'synthesizer']);
    expect(description.params.map((p) => [p.path, p.group, p.label, p.type, p.min, p.max, p.init, p.step, p.unit, p.scale, p.style])).toEqual([
      ['filter/cut', 'filter', 'cut', 'hslider', 200, 9000, 2400, 1, 'Hz', 'log', ''],
      ['hard', '', 'hard', 'checkbox', 0, 1, 0, 1, '', 'linear', ''],
      ['osc/wave', 'osc', 'wave', 'nentry', 0, 1, 0, 1, '', 'linear', 'menu'],
    ]);
    expect(description.params.map((p) => p.values)).toEqual([[], [], [{ label: 'Saw', value: 0 }, { label: 'Soft saw', value: 1 }]]);
    // the effect's bargraph, then the voice's: told the page, no CLAP params (params.h: the host controls its params)
    expect(description.bargraphs.map((b) => [b.path, b.group, b.label, b.type, b.min, b.max, b.unit, b.hidden])).toEqual([
      ['level', '', 'level', 'vbargraph', 0, 1, '', false],
      ['lfo', '', 'lfo', 'hbargraph', -1, 1, '', false],
    ]);
    // the same ids, in the same order, as the plugin offers a host
    expect(description.params.map(({ id, min, max }) => ({ id, min, max }))).toEqual(host.params.map(({ id, min, max }) => ({ id, min, max })));
    // a host is told the same: the groups as the param's module, the named values as its text
    expect(host.params.map((p) => [p.name, p.module, p.named, p.stepped, p.readonly])).toEqual([
      ['cut', 'filter', false, true, false],
      ['hard', '', false, true, false],
      ['wave', 'osc', true, true, false],
    ]);
    const wave = description.params[2].id;
    expect([host.valueToText(wave, 0), host.valueToText(wave, 1), host.valueToText(wave, 0.8)]).toEqual(['Saw', 'Soft saw', 'Soft saw']);
    expect([host.textToValue(wave, 'Soft saw'), host.textToValue(wave, 'Saw'), host.textToValue(wave, '1'), host.textToValue(wave, 'Square')]).toEqual([1, 0, 1, null]);
  });

  it('is told which host it is in — by the name the host gives itself, to look at home there', () => {
    expect(host.fromPage(hostMessage())).toBe(true);
    expect(readHost(host.toPage.at(-1)!)).toBe(ClapHost.NAME);
    expect(readHost(askMessage())).toBeNull();
    expect(readState(host.toPage.at(-1)!)).toBeNull();
  });

  it('is told how things stand: the transport, every control by its id, the bargraphs', () => {
    host.process([{ time: 0, type: 'on', key: 69, velocity: 1 }]);
    const state = ask();
    expect([state.playing, state.tempo]).toEqual([false, 96]);
    expect([...state.values]).toEqual(description.params.map((p) => [p.id, p.init]));
    expect(state.bargraphs[0]).toBe(0.75);
    host.play(true);
    for (let k = 0; k < 20; k++) host.process();
    const later = ask();
    expect(later.playing).toBe(true);
    expect(later.bargraphs[1]).not.toBe(state.bargraphs[1]);
    // (what is no answer of the plugin is not read as one)
    expect(readState(new Uint8Array([1, 0, 0]))).toBeNull();
    expect(readState(valueMessage(1, 2))).toBeNull();
  });

  it("the host's modulation of a control (CLAP_EVENT_PARAM_MOD): played beside its value, told the page, the value itself untouched", () => {
    const [cut, , wave] = description.params;
    /** clap_event_param_mod for every note: header (size 48, time, space 0, type 6), param id, cookie, note -1, port -1,
     *  channel -1, key -1, amount. */
    const mod = (id: number, amount: number) => {
      const bytes = new Uint8Array(48);
      const d = new DataView(bytes.buffer);
      d.setUint32(0, 48, true);
      d.setUint16(10, 6, true);
      d.setUint32(16, id, true);
      d.setInt32(24, -1, true);
      d.setInt16(28, -1, true);
      d.setInt16(30, -1, true);
      d.setInt16(32, -1, true);
      d.setFloat64(40, amount, true);
      return { time: 0, type: 'raw' as const, bytes };
    };
    const level = (blocks: Float32Array[][]) => Math.hypot(...blocks.flatMap((b) => [...b[0]]));
    const play = () => Array.from({ length: 30 }, () => host.process());
    host.process([{ time: 0, type: 'on', key: 45, velocity: 1 }]);
    play();
    const open = level(play());
    // the filter closed by the host's modulation: quieter, the value the host and a state know unchanged
    host.process([mod(cut.id, -2150)]);
    play();
    expect(level(play())).toBeLessThan(open * 0.8);
    expect(host.value(cut.id)).toBe(cut.init);
    const state = ask();
    expect(state.values.get(cut.id)).toBe(cut.init);
    expect([...state.modulation]).toEqual([[cut.id, -2150]]);
    // the modulation ended: its value plays again, the page is told of none; a control whose values have names takes
    // none (the host is told so: no CLAP_PARAM_IS_MODULATABLE)
    host.process([mod(cut.id, 0), mod(wave.id, 1)]);
    play();
    expect(level(play())).toBeGreaterThan(open * 0.95);
    expect(ask().modulation.size).toBe(0);
    host.process([{ time: 0, type: 'off', key: 45 }]);
  });

  it("a hand on a control: its gesture and its value reach the plugin and the host, the value held to the control's range", () => {
    const [cut, hard, wave] = description.params;
    host.process();
    host.told();
    for (const m of [gestureMessage(cut.id, true), valueMessage(cut.id, 5000), gestureMessage(cut.id, false), valueMessage(hard.id, 7)]) expect(host.fromPage(m)).toBe(true);
    host.process();
    const controls = new Set([cut.id, hard.id, wave.id]);
    expect(host.told().filter((e) => controls.has(e.id))).toEqual([
      { type: 'begin', id: cut.id },
      { type: 'value', id: cut.id, value: 5000 },
      { type: 'end', id: cut.id },
      { type: 'value', id: hard.id, value: 1 },
    ]);
    expect(Object.fromEntries([...ask().values].filter(([id]) => controls.has(id)))).toEqual({ [cut.id]: 5000, [hard.id]: 1, [wave.id]: 0 });
  });

  it('its size: built with one, resizable both ways (clap.gui) — the page asks for its own, the host that takes it makes it the size', () => {
    expect(host.pageSize()).toEqual({ width: 640, height: 400 });
    // a host without a window refuses — the size stays
    host.onResize = null;
    expect(host.fromPage(resizeMessage(300, 180))).toBe(false);
    expect(host.toldHost.resizeAsked).toEqual({ width: 300, height: 180 });
    expect(host.pageSize()).toEqual({ width: 640, height: 400 });
    // one with a window takes it; smaller than the smallest is held to it (240 × 120)
    const asked: [number, number][] = [];
    host.onResize = (w, h) => (asked.push([w, h]), true);
    expect(host.fromPage(resizeMessage(520, 260))).toBe(true);
    expect(host.pageSize()).toEqual({ width: 520, height: 260 });
    expect(host.fromPage(resizeMessage(10, 10))).toBe(true);
    expect(asked).toEqual([[520, 260], [240, 120]]);
    expect(host.pageSize()).toEqual({ width: 240, height: 120 });
    host.onResize = null;
  });

  it('a key the page strikes: played as the host plays a note at the next block\'s first sample, through the same voices, and let go', () => {
    const blocks = 40;
    let peak = 0;
    for (let b = 0; b < blocks; b++) {
      const events: Parameters<ClapHost['process']>[0] = [];
      if (b === 2) {
        expect(byPage.fromPage(noteMessage(57, 0.8))).toBe(true);
        expect(byPage.fromPage(noteMessage(64, 0.6))).toBe(true);
        events.push({ time: 0, type: 'on', key: 57, velocity: 0.8 }, { time: 0, type: 'on', key: 64, velocity: 0.6 });
      }
      if (b === 20) {
        expect(byPage.fromPage(releaseMessage(57))).toBe(true);
        events.push({ time: 0, type: 'off', key: 57 });
      }
      const a = byPage.process();
      const h = byHost.process(events);
      for (let c = 0; c < a.length; c++) {
        expect(Array.from(a[c])).toEqual(Array.from(h[c]));
        for (const x of a[c]) peak = Math.max(peak, Math.abs(x));
      }
      if (b < 2) expect(a.every((ch) => ch.every((x) => x === 0))).toBe(true);
    }
    expect(peak).toBeGreaterThan(0.05);
  });

  it("the page's own order: a control written, then a key struck — the key sounds with the control as written, as the host's events in their order", () => {
    const hard = description.params[1].id;
    for (let b = 0; b < 6; b++) {
      const events: Parameters<ClapHost['process']>[0] = [];
      if (b === 2) {
        expect(ordered.fromPage(valueMessage(hard, 1))).toBe(true);
        expect(ordered.fromPage(noteMessage(57, 0.8))).toBe(true);
        events.push({ time: 0, type: 'param', id: hard, value: 1 }, { time: 0, type: 'on', key: 57, velocity: 0.8 });
      }
      const a = ordered.process();
      const h = orderedByHost.process(events);
      for (let c = 0; c < a.length; c++) expect(Array.from(a[c]), `block ${b}`).toEqual(Array.from(h[c]));
    }
  });

  it('a note the plugin cannot take is dropped, said why: from a plugin without notes, a key outside 0..127, too many before a process', () => {
    expect(effectOnly.fromPage(noteMessage(60, 1))).toBe(false);
    expect(effectOnly.logs.at(-1)?.message).toMatch(/takes none/);
    expect(host.fromPage(noteMessage(128, 1))).toBe(false);
    expect(host.logs.at(-1)?.message).toMatch(/outside 0\.\.127/);
    for (let i = 0; i < 32; i++) expect(host.fromPage(noteMessage(60, 0.5))).toBe(true);
    expect(host.fromPage(noteMessage(60, 0.5))).toBe(false);
    expect(host.logs.at(-1)?.message).toMatch(/too many notes/);
    host.process();
    expect(host.fromPage(releaseMessage(60))).toBe(true);
    host.process();
  });

  /** The loudest sample of `blocks` blocks. */
  const loudest = (h: ClapHost, blocks: number) => {
    let peak = 0;
    for (let b = 0; b < blocks; b++) for (const ch of h.process()) for (const x of ch) peak = Math.max(peak, Math.abs(x));
    return peak;
  };

  it('a tap shorter than a block still sounds: its release waits a block', () => {
    expect(tapper.fromPage(noteMessage(60, 0.8))).toBe(true);
    expect(tapper.fromPage(releaseMessage(60))).toBe(true);
    expect(loudest(tapper, 1)).toBeGreaterThan(0.05);
    expect(loudest(tapper, 4)).toBe(0);
  });

  it("a release is never lost: one that comes with the queue full is played after it — no note hangs", () => {
    for (let k = 0; k < 32; k++) expect(tapper.fromPage(noteMessage(60 + k, 0.5))).toBe(true);
    for (let k = 0; k < 32; k++) expect(tapper.fromPage(releaseMessage(60 + k))).toBe(true);
    expect(loudest(tapper, 1)).toBeGreaterThan(0.05);
    expect(loudest(tapper, 1)).toBe(0);
  });

  it('the page goes (clap.gui destroy) holding a key: the key is let go', () => {
    tapper.pageSize();
    expect(tapper.fromPage(noteMessage(62, 0.8))).toBe(true);
    expect(loudest(tapper, 3)).toBeGreaterThan(0.05);
    // (the host's gui destroy, called as a host closes the window — the test host makes it only with the plugin's)
    const h = tapper as unknown as { fn(p: number): (...a: unknown[]) => unknown; u32(p: number): number; need(e: number, n: string): number; extension(n: string): number; plugin: number };
    h.fn(h.u32(h.need(h.extension('clap.gui'), 'clap.gui') + 12))(h.plugin);
    expect(loudest(tapper, 3)).toBe(0);
  });

  it("a patch that hears one MIDI channel: the page's notes are played on it", () => {
    expect(onThree.fromPage(noteMessage(57, 0.8))).toBe(true);
    expect(loudest(onThree, 2)).toBeGreaterThan(0.05);
  });
});

describe('a page that listens to the sound', () => {
  afterEach(() => vi.unstubAllGlobals());
  /** The page's side in a window of its own; `answers`: what the plugin says to each kind of message. */
  function page(answers: Record<number, Uint8Array<ArrayBuffer> | undefined>) {
    const window = new EventTarget();
    let next: (() => void) | null = null;
    vi.stubGlobal('window', window);
    vi.stubGlobal('requestAnimationFrame', (fn: () => void) => ((next = fn), 1));
    vi.stubGlobal('cancelAnimationFrame', () => (next = null));
    const asked: number[] = [];
    const queue: Uint8Array<ArrayBuffer>[] = [];
    const gui = new PluginGui(description, (m) => (asked.push(m[0]), queue.push(m)));
    return {
      gui,
      sounds: () => asked.filter((k) => k === 12).length,
      pictures(n: number, answer = true) {
        for (; n--; next?.())
          for (const m of answer ? queue.splice(0) : []) if (answers[m[0]]) window.dispatchEvent(new MessageEvent('message', { data: answers[m[0]]!.buffer }));
      },
    };
  }
  const state = new Uint8Array(24);
  state[0] = 1;
  const sound = new Uint8Array(24 + 8);
  sound[0] = 12;
  const d = new DataView(sound.buffer);
  d.setUint32(4, 2, true);
  d.setFloat64(8, 44100, true);
  [0.5, 0.25, -1, 0.75].forEach((x, i) => d.setFloat32(16 + 4 * i, x, true));

  it('asks with every picture while someone listens, and only then', () => {
    const p = page({ 0: state, 12: sound });
    p.pictures(50);
    expect(p.sounds()).toBe(0);
    const heard: unknown[] = [];
    const end = p.gui.onSound((s) => heard.push(s));
    p.pictures(101);
    expect(p.sounds()).toBe(101);
    expect(heard).toHaveLength(100);
    expect(heard[0]).toEqual({ sampleRate: 44100, levels: [0.5, 0.25], wave: new Float32Array([-1, 0.75]) });
    end();
    p.pictures(20);
    expect(p.sounds()).toBe(101);
    p.gui.close();
  });
  it('gives up on a plugin that answers everything else - not on a host that is slow to begin', () => {
    const p = page({ 0: state });
    const never = vi.fn();
    p.gui.onSound(never)();
    p.gui.onSound(never);
    p.pictures(500);
    expect(p.sounds()).toBeLessThanOrEqual(32);
    p.gui.onSound(never);
    p.pictures(500);
    expect(p.sounds()).toBeLessThanOrEqual(32);
    expect(never).not.toHaveBeenCalled();
    p.gui.close();
    const slow = page({ 0: state, 12: sound });
    const heard = vi.fn();
    slow.gui.onSound(heard);
    slow.pictures(200, false);
    slow.pictures(10);
    expect(heard.mock.calls.length).toBeGreaterThan(200);
    slow.gui.close();
  });
});
