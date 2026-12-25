/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * The page's side of a plugin: what a page (the plugin's `index.html`, in the host's webview) needs to show the plugin
 * and to play its controls. One module without imports — the command puts it into the bundle as
 * `@faustwave/faustwasm-webclap/gui` bundled into it, beside `plugin.json` (the plugin's description):
 *
 *   import { connect } from '@faustwave/faustwasm-webclap/gui';
 *   const plugin = await connect();
 *   plugin.host;                           // the host's own name: a page may look at home in it
 *   plugin.onState((state) => …);          // every picture: the params' values (the bargraphs' too), the transport
 *   plugin.onSound((sound) => …);          // every picture: the output's levels and waveform (a threaded plugin's)
 *   plugin.begin('filter/cutoff'); plugin.set('filter/cutoff', 1200); plugin.end('filter/cutoff');   // a hand on a control
 *   plugin.note(60, 0.8); plugin.release(60);   // a key on screen: played by the plugin as a host's note is
 *
 * The messages are the adapter's (adapter/src/page.rs, webview_receive and tell_page; scope.rs, tell_sound); they travel as clap.webview/3 has
 * them — to the plugin by `window.parent.postMessage`, from it as a `message` event, each an ArrayBuffer.
 */

/** A control of the plugin — a CLAP param — as its page shows it. */
export interface ParamDescription {
  /** Its CLAP id — the same in the host's automation. */
  id: number;
  /** Its place in the patch (`filter/cutoff`: its groups, its label as Faust writes it), the groups alone, its label. */
  path: string;
  group: string;
  label: string;
  /** Its Faust address (`/Patch/filter/cutoff`, an effect's in the effect's own) — a host that knows the patch's JSON
   *  finds it there. */
  address: string;
  /** Faust's widget: hslider, vslider, nentry, button, checkbox. */
  type: string;
  min: number;
  max: number;
  init: number;
  /** 0: any value between. */
  step: number;
  unit: string;
  /** How a control should lie along its range: `[scale:log]`, `[scale:exp]` — a frequency's knob is log. */
  scale: 'linear' | 'log' | 'exp';
  /** Faust's `[style:…]`: knob, menu, radio, led, numerical … — '' without. */
  style: string;
  /** A menu's or a radio's named values (`[style:menu{'Sine':0;'Saw':1}]`); none for any other. */
  values: { label: string; value: number }[];
  /** Faust's `[hidden:1]` — CLAP_PARAM_IS_HIDDEN: a host shows it to no one. */
  hidden: boolean;
}
/** A bargraph: an output of the patch beside its sound. No CLAP param (the host is the controller of the params,
 *  params.h; CLAP has no meters): only the page is told its value, by its id in the plugin's answer. */
export interface BargraphDescription {
  id: number;
  path: string;
  group: string;
  label: string;
  address: string;
  /** hbargraph or vbargraph. */
  type: string;
  min: number;
  max: number;
  unit: string;
  /** Faust's `[hidden:1]`. */
  hidden: boolean;
}
/** `plugin.json`: what the plugin is, its params (its controls) and its bargraphs. */
export interface PluginDescription {
  id: string;
  name: string;
  vendor: string;
  version: string;
  /** Its CLAP features (clap_plugin_descriptor.features, the names of plugin-features.h), as the adapter gives them
   *  to a host: `note-effect` | `instrument`, `synthesizer` | `instrument` | `audio-effect`. A plugin.json built before 2.9.0
   *  says none. */
  features?: string[];
  /** An instrument (it has voices, or takes no sound in) — else an effect; a note effect is neither. */
  instrument: boolean;
  /** A note effect: it sends notes (a bargraph tagged `[midi:keyon N]`, …) and sounds nothing — CLAP's `note-effect`. */
  noteEffect?: true;
  /** The instrument a note effect names to play its notes (`declare instrument "<slug>"`): its name in faustwave.io's
   *  plugin catalog. */
  instrumentAfter?: string;
  /** The instruments a note effect of several parts names, a channel each (`declare instrument "1: …; 2: …"`): each on
   *  the note output port of its channel — a host plays each port's notes on its own (webclap-host: branches). */
  instruments?: { channel: number; port: number; slug: string }[];
  /** A polyphonic instrument's voices. */
  voices?: number;
  params: ParamDescription[];
  bargraphs: BargraphDescription[];
}
/** How things stand in the plugin. */
export interface PluginState {
  /** The host's transport. */
  playing: boolean;
  tempo: number;
  beat: number;
  /** Each control's value, by its id. */
  values: Map<number, number>;
  /** The host's modulation of a control, by its id: an offset to its value (CLAP_EVENT_PARAM_MOD) — only those the
   *  host modulates now. */
  modulation: Map<number, number>;
  /** Each bargraph's value as the last block left it, in the description's order (none without a description). */
  bargraphs: number[];
}
/** What the plugin gives the host, as its page draws it. */
export interface PluginSound {
  sampleRate: number;
  /** The peaks left and right (1: full scale) since the last answer; a mono plugin's both the same. */
  levels: [number, number];
  /** The newest samples, the oldest of them first: the mean of the output's channels. Empty: a plugin without an audio output. */
  wave: Float32Array<ArrayBuffer>;
}

const VALUE = 5;
const GESTURE_BEGIN = 7;
const GESTURE_END = 8;

/** The message that asks how things stand. */
export function askMessage(): Uint8Array<ArrayBuffer> {
  return new Uint8Array([0]);
}
/** The message that sets a param. */
export function valueMessage(id: number, value: number): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(13);
  const d = new DataView(b.buffer);
  d.setUint8(0, VALUE);
  d.setUint32(1, id, true);
  d.setFloat64(5, value, true);
  return b;
}
/** The message that begins (or ends) a hand's gesture on a param — the host records automation between the two. */
export function gestureMessage(id: number, begin: boolean): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(5);
  const d = new DataView(b.buffer);
  d.setUint8(0, begin ? GESTURE_BEGIN : GESTURE_END);
  d.setUint32(1, id, true);
  return b;
}
/** The message that asks the host for a size of the page (clap.gui request_resize, through the plugin): its width and
 *  height in pixels — the plugin keeps it at least its smallest; a host without a window, or that will not, refuses. */
export function resizeMessage(width: number, height: number): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(9);
  const d = new DataView(b.buffer);
  d.setUint8(0, 3);
  d.setUint32(1, Math.max(0, Math.round(width)), true);
  d.setUint32(5, Math.max(0, Math.round(height)), true);
  return b;
}
/** The message that loads one of the plugin's own presets, by its number (its presets file's order) — as the host's
 *  CLAP preset-load loads it: every value at once, the host told they changed. */
export function presetMessage(preset: number): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(5);
  const d = new DataView(b.buffer);
  d.setUint8(0, 9);
  d.setUint32(1, preset, true);
  return b;
}
/** The message that plays a note (a key on the page, struck): its key 0..127, its velocity 0..1. The plugin plays it at
 *  its next process through the voices the host's notes take — CLAP leaves a GUI's notes to the plugin. */
export function noteMessage(key: number, velocity: number): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(13);
  const d = new DataView(b.buffer);
  d.setUint8(0, 10);
  d.setUint32(1, key, true);
  d.setFloat64(5, velocity, true);
  return b;
}
/** The message that lets a note go. */
export function releaseMessage(key: number): Uint8Array<ArrayBuffer> {
  const b = new Uint8Array(5);
  const d = new DataView(b.buffer);
  d.setUint8(0, 11);
  d.setUint32(1, key, true);
  return b;
}
/** The message that asks which host the plugin is in. */
export function hostMessage(): Uint8Array<ArrayBuffer> {
  return new Uint8Array([2]);
}
/** The message that asks how the plugin sounds. Only a threaded one answers (the others drop it, with a warning in the
 *  host's log): `PluginGui.onSound` stops asking them. */
export function soundMessage(): Uint8Array<ArrayBuffer> {
  return new Uint8Array([12]);
}
/** The host's name read from the plugin's answer; null when the bytes are no such answer. */
export function readHost(bytes: ArrayBuffer | ArrayBufferView): string | null {
  const b = ArrayBuffer.isView(bytes) ? new Uint8Array(bytes.buffer, bytes.byteOffset, bytes.byteLength) : new Uint8Array(bytes);
  return b.length >= 1 && b[0] === 2 ? new TextDecoder().decode(b.subarray(1)) : null;
}
/** The plugin's answer read — the bargraphs by the description's; null when the bytes are no such answer. */
export function readState(bytes: ArrayBuffer | ArrayBufferView, description?: Pick<PluginDescription, 'bargraphs'>): PluginState | null {
  const d = ArrayBuffer.isView(bytes) ? new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength) : new DataView(bytes);
  if (d.byteLength < 24 || d.getUint8(0) !== 1) return null;
  const params = d.getUint16(2, true);
  if (d.byteLength < 24 + params * 20) return null;
  const values = new Map<number, number>();
  const modulation = new Map<number, number>();
  for (let i = 0; i < params; i++) {
    const id = d.getUint32(24 + i * 20, true);
    values.set(id, d.getFloat64(28 + i * 20, true));
    const amount = d.getFloat64(36 + i * 20, true);
    if (amount !== 0) modulation.set(id, amount);
  }
  const bargraphs = (description?.bargraphs ?? []).map((b) => values.get(b.id) ?? b.min);
  for (const b of description?.bargraphs ?? []) values.delete(b.id);
  return {
    playing: d.getUint8(1) === 1,
    tempo: d.getFloat64(8, true),
    beat: d.getFloat64(16, true),
    values,
    modulation,
    bargraphs,
  };
}

/** The plugin's sound read from its answer; null when the bytes are no such answer. */
export function readSound(bytes: ArrayBuffer | ArrayBufferView): PluginSound | null {
  const d = ArrayBuffer.isView(bytes) ? new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength) : new DataView(bytes);
  if (d.byteLength < 24 || d.getUint8(0) !== 12) return null;
  const samples = d.getUint32(4, true);
  if (d.byteLength < 24 + samples * 4) return null;
  const wave = new Float32Array(samples);
  for (let i = 0; i < samples; i++) wave[i] = d.getFloat32(24 + i * 4, true);
  return { sampleRate: d.getFloat64(8, true), levels: [d.getFloat32(16, true), d.getFloat32(20, true)], wave };
}

/** The questions for its sound a plugin may leave unanswered before it is asked no more. */
const UNHEARD = 30;

/** A param named by its description, its id or its Faust path. */
export type ParamRef = ParamDescription | number | string;

/** The plugin, from its page. */
export class PluginGui {
  /** The host the plugin is in, by the name the host gives itself ("openDAW", "Bitwig Studio" …) — '' when it was not
   *  told. A page may look at home by it. */
  host = '';
  /** How things stood at the last answer; null before the first. */
  state: PluginState | null = null;
  private toldHost: (() => void) | null = null;
  private readonly listeners = new Set<(state: PluginState) => void>();
  private readonly soundListeners = new Set<(sound: PluginSound) => void>();
  /** The answers to askMessage since it was first asked for its sound without an answer to that; -1: it answers. */
  private unheard = 0;
  /** The keys this page holds: let go when it closes or leaves (pagehide), so none hangs. */
  private readonly held = new Set<number>();
  private readonly onLeave = () => this.releaseAll();
  private frame = 0;
  private readonly onMessage = (e: MessageEvent) => {
    const data = e.data as unknown;
    if (!(data instanceof ArrayBuffer) && !ArrayBuffer.isView(data)) return;
    const host = readHost(data);
    if (host !== null) {
      this.host = host;
      this.toldHost?.();
      return;
    }
    const sound = readSound(data);
    if (sound) {
      this.unheard = -1;
      for (const fn of this.soundListeners) fn(sound);
      return;
    }
    const state = readState(data, this.description);
    if (!state) return;
    // (counted by its other answers, not by time: a host that is slow to begin has the page wait, not give up)
    if (this.unheard >= 0 && this.soundListeners.size > 0) this.unheard++;
    this.state = state;
    for (const fn of this.listeners) fn(state);
  };

  constructor(
    readonly description: PluginDescription,
    private readonly post: (message: Uint8Array<ArrayBuffer>) => void,
  ) {
    window.addEventListener('message', this.onMessage);
    window.addEventListener('pagehide', this.onLeave);
    const ask = () => {
      this.post(askMessage());
      if (this.soundListeners.size > 0 && this.unheard < UNHEARD) this.post(soundMessage());
      this.frame = requestAnimationFrame(ask);
    };
    ask();
  }

  /** The host's name asked for and awaited — a moment at most (a plugin that does not tell leaves it ''). */
  whichHost(wait = 300): Promise<string> {
    return new Promise((done) => {
      const end = () => {
        clearTimeout(timer);
        this.toldHost = null;
        done(this.host);
      };
      const timer = setTimeout(end, wait);
      this.toldHost = end;
      this.post(hostMessage());
    });
  }
  /** The param's description. */
  param(ref: ParamRef): ParamDescription {
    const found = typeof ref === 'object' ? ref : this.description.params.find((p) => (typeof ref === 'number' ? p.id === ref : p.path === ref || p.label === ref));
    if (!found) throw new Error(`the plugin has no control ${String(ref)}`);
    return found;
  }
  /** The param's value as the plugin last told it (its start before that). */
  value(ref: ParamRef): number {
    const p = this.param(ref);
    return this.state?.values.get(p.id) ?? p.init;
  }
  /** Set a param — held to its range by the plugin, heard by the host. */
  set(ref: ParamRef, value: number): void {
    this.post(valueMessage(this.param(ref).id, value));
  }
  /** A hand takes the control … */
  begin(ref: ParamRef): void {
    this.post(gestureMessage(this.param(ref).id, true));
  }
  /** … and lets it go. */
  end(ref: ParamRef): void {
    this.post(gestureMessage(this.param(ref).id, false));
  }
  /** Play a note — a key on the page struck: key 0..127, velocity 0..1 (an instrument's; another plugin drops it). */
  note(key: number, velocity: number): void {
    this.held.add(key);
    this.post(noteMessage(key, velocity));
  }
  /** … and let it go. */
  release(key: number): void {
    this.held.delete(key);
    this.post(releaseMessage(key));
  }
  /** Let go every key this page holds. */
  releaseAll(): void {
    for (const key of [...this.held]) this.release(key);
  }
  /** Load one of the plugin's own presets, by its number — a preset bar's: in any host, one that never asks for them too. */
  loadPreset(preset: number): void {
    this.post(presetMessage(preset));
  }
  /** Ask the host for this size of the page (CLAP's request_resize): a page fits its window to what it shows. */
  requestResize(width: number, height: number): void {
    this.post(resizeMessage(width, height));
  }
  /** `fn` at every answer of the plugin (once a picture); what it returns ends it. */
  onState(fn: (state: PluginState) => void): () => void {
    this.listeners.add(fn);
    return () => this.listeners.delete(fn);
  }
  /** `fn` with the output's levels and waveform, once a picture; what it returns ends it. The plugin is asked only while
   *  someone listens - and no more once it has left the question unanswered (a single-threaded plugin, one built before
   *  there was the question): then `fn` is never called. */
  onSound(fn: (sound: PluginSound) => void): () => void {
    this.soundListeners.add(fn);
    return () => this.soundListeners.delete(fn);
  }
  /** The page leaves: no more questions, no more answers. */
  close(): void {
    this.releaseAll();
    cancelAnimationFrame(this.frame);
    window.removeEventListener('message', this.onMessage);
    window.removeEventListener('pagehide', this.onLeave);
    this.listeners.clear();
    this.soundListeners.clear();
  }
}

/** The plugin this page belongs to: its description read (`plugin.json` beside the page), the talk with it begun, the
 *  host it is in asked for. */
export async function connect(): Promise<PluginGui> {
  const description = (await (await fetch(new URL('plugin.json', document.baseURI))).json()) as PluginDescription;
  const plugin = new PluginGui(description, (message) => window.parent.postMessage(message.buffer, '*'));
  await plugin.whichHost();
  return plugin;
}
