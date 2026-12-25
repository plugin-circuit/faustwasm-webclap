/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * A Faust patch as one WebCLAP plugin module: the adapter (adapter/, Rust) with
 * the patch's facts written into its config block, merged with the patch's two Faust modules — "faust" (the patch, or an
 * instrument's voice) and "effect" (an instrument's effect, or a module passing its input through). Both compiled with
 * imported memory, in single precision or with `-double`, as faustwasm's createPolyDSPFactory compiles them.
 *
 * The block's layout is the adapter's (adapter/src/config.rs, FAUSTWASM_WEBCLAP_CONFIG) — the two change together.
 */
import { mergeWasm, exportNames } from './merge.js';
import { samplesBlob, withData, type PluginSample } from './samples.js';
import type { PluginDescription } from './gui.js';
import { presetValue, type PluginPreset } from './presets.js';

/** What the adapter reads of a Faust module's JSON. */
export interface FaustJson {
  /** The module's name: the patch's `declare name`, else its file's. */
  name?: string;
  size: number;
  inputs: number;
  outputs: number;
  ui: FaustUiItem[];
  /** libfaust's meta of the module (its options, a midichannel). */
  meta?: Record<string, string>[];
  /** The arguments libfaust compiled it with, as it writes them (`… -single -ftz 2`, `… -double …`). */
  compile_options?: string;
}
interface FaustUiItem {
  type: string;
  label?: string;
  address?: string;
  /** Its place in the patch, as this package names it (itemsOf). */
  path?: string;
  /** The group it sits in, by its label as the patch writes it ('osc A'): a host's module of the param. */
  section?: string;
  /** Its groups' labels, outermost first, `a/b`. */
  trail?: string;
  index?: number;
  /** A soundfile's: its parts' names, `{'a.wav';'b.wav'}`. */
  url?: string;
  min?: number;
  max?: number;
  init?: number;
  step?: number;
  meta?: Record<string, string>[];
  items?: FaustUiItem[];
}
export interface FaustPart {
  code: Uint8Array;
  json: FaustJson;
  /** Of the module's outputs, the first ones that carry sound — fewer than `json.outputs` for an instrument's effect
   *  whose voice has more channels than the effect gives back: faustwasm widens both to the widest bus, the channels
   *  past the effect's own are silence. Not set: all of them. */
  sounding?: number;
}

/** Whether a Faust module is compiled in double precision — as Faust's own JSON says (compile_options: libfaust writes
 *  `-double` or `-single` there, whichever argument chose it). */
export function isDouble(part: FaustPart): boolean {
  return /(^|\s)-double(\s|$)/.test(part.json.compile_options ?? '');
}
/** Whether an adapter is the single-precision build: its own export says so (its export section read - no compile). */
export function adapterIsSingle(adapter: Uint8Array): boolean {
  return exportNames(adapter).includes('faustwasm_webclap_single');
}
/** Whether an adapter is a threaded build: a host may run its plugin's process on an instance of its own. */
export function adapterIsThreaded(adapter: Uint8Array): boolean {
  return exportNames(adapter).includes('wclap_thread_abi_version');
}
export interface PluginInfo {
  /** Its CLAP id, a reverse domain name: `com.example.warm-keys`. */
  id: string;
  name: string;
  vendor: string;
  version: string;
  /** An instrument's voices; absent: an effect. */
  voices?: number;
  /** The package carries a GUI (its `index.html`): the plugin offers clap.gui (webview) and clap.webview/3, this size. */
  gui?: { width: number; height: number };
  /** Its own presets (factory content): each a name and its controls' values by their Faust address, in the control's
   *  units — a control a preset does not name stands at its start. A host finds them through the preset-discovery factory
   *  and loads one through clap.preset-load. */
  presets?: PluginPreset[];
}

/** A preset's name: up to its room in the config (31 bytes, a character's start). */
const PRESET_NAME = 32;

const MAGIC = 'FAUSTWC2';
/** The block in the adapter: what every plugin has. The config goes on in its tables — a data segment as long as the
 *  patch needs (adapter/src/config.rs): an offset at or past CFG_LEN lies there. */
const CFG_LEN = 1352;
const CFG_FREQ = 320;
/** Where the tables are (u32) and how long (u32 after it). */
const CFG_TABLES = 1344;
const CFG_PARAMS = CFG_LEN;
const CFG_PARAM = 160;
/** A named value of a control: its entry in the table after the params. */
const CFG_MENU = 40;
/** The adapter's room (adapter/src/config.rs MAX_CH, MAX_VOICES): channels a side, voices. Past them the adapter clamped —
 *  and a Faust module of more channels still wrote all of them, past its pointer tables into the instance (review
 *  2026-11-20, R1): refused here, at the build. */
export const MAX_CHANNELS = 8;
export const MAX_VOICES = 32;
/** A param's flags (config 88): a bargraph (no CLAP param: told the page only), and Faust's `[hidden:1]` — CLAP_PARAM_IS_HIDDEN. */
const PARAM_OUTPUT = 1 << 7;
const PARAM_HIDDEN = 1 << 26;
const NONE = 0xffffffff;
/** Where the samples' segment is (u32) and how long (u32 after it) — samples.ts writes them. */
const CFG_SAMPLES = 308;
const INPUTS = new Set(['hslider', 'vslider', 'nentry', 'button', 'checkbox']);

const BARGRAPHS = new Set(['hbargraph', 'vbargraph']);

/**
 * A module's items of these widgets, each with its path: its groups and its label, `filter/cutoff`. That is its Faust
 * address without the patch's own name — every part is in a top group of that name (faustParts: libfaust's own, or
 * namedSource's where a part lay in one group of its own). A module not compiled so, whose top is a group of another
 * name, keeps it in its paths.
 */
function itemsOf(json: FaustJson, widgets: Set<string>): FaustUiItem[] {
  const wrapped = json.ui.length === 1 && json.ui[0].label === nameLabel(json.name ?? '');
  const out: FaustUiItem[] = [];
  // (trail: an item's groups as the patch names them, the patch's own wrapper not among them)
  const walk = (items: FaustUiItem[], section: string, trail: string[]) => {
    for (const it of items) {
      if (it.items) walk(it.items, it.label ?? '', wrapped && it === json.ui[0] ? trail : [...trail, it.label ?? '']);
      else if (widgets.has(it.type) && it.index !== undefined)
        out.push({
          ...it,
          section,
          trail: trail.join('/'),
          path: (it.address ?? it.label ?? '')
            .split('/')
            .filter(Boolean)
            .slice(wrapped ? 1 : 0)
            .join('/'),
        });
    }
  };
  // (the patch's own wrapper is no section)
  walk(json.ui, '', []);
  const sectioned = out.map((it) => (wrapped && it.section === json.name && !it.path?.includes('/') ? { ...it, section: '' } : it));
  // two groups of one name (osc A/env, osc B/env) keep their whole path: a module names one group
  const paths = new Map<string, Set<string>>();
  for (const it of sectioned) if (it.section) paths.set(it.section, (paths.get(it.section) ?? new Set()).add(it.trail ?? ''));
  return sectioned.map((it) => (it.section && paths.get(it.section)!.size > 1 ? { ...it, section: it.trail } : it));
}
const inputsOf = (json: FaustJson) => itemsOf(json, INPUTS);

/** The label a patch's name is in Faust: what a string literal and a group's label can hold — no quote, no backslash, no
 *  `[`/`]` (they would open metadata), no `/` (a path in a label). Faust writes its blanks as `_` in an address. */
export function nameLabel(name: string): string {
  return name.replace(/["\\[\]\/]/g, '').trim() || 'patch';
}

/** The soundfiles a Faust module names: their zone in its DSP and their parts' names, as faustwasm splits them
 *  (FaustBaseWebAudioDsp.splitSoundfileNames). */
export function soundfilesOf(json: FaustJson): { label: string; index: number; names: string[] }[] {
  const out: { label: string; index: number; names: string[] }[] = [];
  const walk = (items: FaustUiItem[]) => {
    for (const it of items) {
      if (it.items) walk(it.items);
      else if (it.type === 'soundfile' && it.index !== undefined)
        out.push({
          label: it.label ?? '?',
          index: it.index,
          names: (it.url ?? '')
            .replace(/^\{|\}$/g, '')
            .split(';')
            .map((n) => (n.length <= 2 ? '' : n.substring(1, n.length - 1)).trim())
            .filter((n) => n.length > 0),
        });
    }
  };
  walk(json.ui);
  return out;
}

/** A patch's bargraphs (its outputs beside the sound), told the plugin's page: the effect's, then the voice's
 *  that the effect does not have (faustwasm reads a poly patch's output from its effect when it is there, else voice 0). */
function bargraphsOf(faust: FaustJson, effect: FaustJson): { target: 0 | 1; it: FaustUiItem }[] {
  const fx = itemsOf(effect, BARGRAPHS);
  const fxAt = new Set(fx.map((it) => it.path));
  return [...fx.map((it) => ({ target: 1 as const, it })), ...itemsOf(faust, BARGRAPHS).filter((it) => !fxAt.has(it.path)).map((it) => ({ target: 0 as const, it }))];
}

/**
 * A control's CLAP id: a hash (FNV-1a, 32 bits) of its path (itemsOf: without the patch's own name — a renamed patch
 * keeps its ids), an effect's marked apart from a voice's. Stable while the control is where it is: automation and
 * saved states find it again after the patch changed (a DAW expects that).
 */
export function paramId(target: 0 | 1, path: string): number {
  path = (target ? 'effect:' : '') + path;
  let h = 0x811c9dc5;
  for (const byte of new TextEncoder().encode(path)) h = Math.imul(h ^ byte, 0x01000193) >>> 0;
  return h;
}
const ends = (it: FaustUiItem, ...names: string[]) => names.some((n) => (it.address ?? '').endsWith('/' + n));

/** What of a patch's controls the adapter plays itself (an instrument's voice) and what it offers the host
 *  as its params — each with its id. */
function controlsOf(faust: FaustJson, effect: FaustJson, instrument: boolean) {
  const own = inputsOf(faust);
  // an instrument's voice: the controls the adapter plays (faustwasm's poly labels)
  const find = (pred: (it: FaustUiItem) => boolean) => own.find(pred)?.index ?? NONE;
  const roles = instrument
    ? {
        freq: find((it) => ends(it, 'freq')),
        gain: find((it) => ends(it, 'gain')),
        gate: find((it) => ends(it, 'gate')),
        key: find((it) => ends(it, 'key')),
        vel: find((it) => ends(it, 'vel', 'velocity')),
      }
    : { freq: NONE, gain: NONE, gate: NONE, key: NONE, vel: NONE };
  const played = new Set<number>(Object.values(roles));
  // the controls, then the bargraphs (the patch's outputs beside its sound: no CLAP params, told the page only)
  const params = [
    ...own.filter((it) => !played.has(it.index!)).map((it) => ({ target: 0, it })),
    ...inputsOf(effect).map((it) => ({ target: 1, it })),
    ...bargraphsOf(faust, effect),
  ];
  const ids = params.map(({ target, it }) => paramId(target as 0 | 1, it.path ?? ''));
  // (each id against those seen: a sequencer has tens of thousands — against all of them was quadratic)
  const seen = new Set<number>();
  const twice = ids.findIndex((id) => seen.size === seen.add(id).size);
  if (twice >= 0) throw new Error(`two controls share a path — "${params[twice].it.address}"; name them apart`);
  return { roles, params, ids };
}
const pathOf = (it: FaustUiItem) => it.path ?? '';
/** The groups a control lies in (`hgroup`, `vgroup`, `tgroup`), `a/b` — its page's (plugin.json). */
const groupOf = (it: FaustUiItem) => pathOf(it).split('/').slice(0, -1).join('/');
/** A control as its Faust metadata is read: its type and its meta (the UI JSON's item). */
export interface FaustControlMeta {
  type?: string;
  meta?: Record<string, string | undefined>[];
}
const metaOf = (it: FaustControlMeta, key: string): string => it.meta?.find((m) => key in m)?.[key] ?? '';
/** A control's scale — `[scale:log]` / `[scale:exp]`, Faust's metadata; linear for any other. A host's knob turns it so. */
export function scaleOf(it: FaustControlMeta): 'linear' | 'log' | 'exp' {
  const s = metaOf(it, 'scale').trim();
  return s === 'log' || s === 'exp' ? s : 'linear';
}
/** A control's named values: `[style:menu{'Sine':0;'Saw':1}]` or `[style:radio{…}]` — none for any other. (libfaust's
 *  wasm backend writes the quotes of its JSON as `-`, as in a soundfile's url.) */
export function menuOf(it: FaustControlMeta): { label: string; value: number }[] {
  const found = /^(?:menu|radio) *[{](.*)[}] *$/.exec(metaOf(it, 'style').trim());
  if (!found) return [];
  return found[1]
    .split(';')
    .map((entry) => /^ *['-](.*)['-] *: *([-+0-9.eE]+) *$/.exec(entry))
    .filter((m) => m !== null)
    .map((m) => ({ label: m[1], value: Number(m[2]) }));
}
const isToggle = (it: FaustUiItem) => it.type === 'button' || it.type === 'checkbox';
const isOutput = (it: FaustControlMeta) => BARGRAPHS.has(it.type ?? '');
/** Faust's `[hidden:1]` (MetaDataUI): a control or a bargraph no one is shown — CLAP_PARAM_IS_HIDDEN. */
/** …and a control the host's transport plays (Faust's sync controls: `[midi:start]`, `[midi:stop]`, `[midi:clock]`,
 *  `[midi:songpos]` — fwsync.lib's) — no hand turns it, so a host shows it to no one either. */
export const SYNC_BITS = 4 | 8 | 16 | 64;
export const isHidden = (it: FaustControlMeta): boolean => metaOf(it, 'hidden').trim() === '1' || (!isOutput(it) && (midiBits(it) & SYNC_BITS) !== 0);
/** The MIDI controller a control listens to (`[midi:ctrl N]`, `[midi:ctrl N M]`) — undefined for none (or another
 *  binding: a key, the pitch wheel). */
export function midiCcOf(it: FaustControlMeta): number | undefined {
  const bits = midiBits(it);
  const n = (bits >> 8) & 0xff;
  return n > 0 && (bits >> 24) === 0 && (bits & 2) === 0 ? n - 1 : undefined;
}

/**
 * What MIDI a control listens to, as faustwasm reads it (FaustBaseWebAudioDsp.parseUI): `[midi:ctrl N]` or
 * `[midi:ctrl N M]` (M a channel 1..16, none: any) — bits 8..15 N + 1, bits 16..23 M; `[midi:pitchwheel]` or
 * `[midi:pitchbend]`, with a channel M or not — bit 1, M in bits 16..23 (as the C++ MidiUI reads them; faustwasm dropped
 * "pitchwheel M" and did not know "pitchbend" — a fix proposed to faustwasm); `[midi:key N]`,
 * `[midi:keyon N]`, `[midi:keyoff N]` (each with a channel M or not) — N and M as a ctrl's, bits 24..25 1, 2, 3 (a patch
 * without voices only: faustwasm's poly dsp gives notes to its voices). The first such meta counts. Beside it Faust's
 * MIDI sync, played by the host's transport: `[midi:start]` bit 2, `[midi:stop]` bit 3, `[midi:clock]` bit 4,
 * `[midi:songpos]` bit 6 (MIDI's Song Position Pointer — proposed to Faust).
 */
export function midiBits(it: FaustControlMeta): number {
  let sync = 0;
  let bound = 0;
  for (const m of it.meta ?? []) {
    const midi = m.midi?.trim();
    if (midi === undefined) continue;
    if (midi === 'start') sync |= 4;
    else if (midi === 'stop') sync |= 8;
    else if (midi === 'clock') sync |= 16;
    else if (midi === 'songpos') sync |= 64;
    else if (bound) continue;
    else if (/^(pitchwheel|pitchbend)(\s+\d+)?(\s|$)/.test(midi)) bound = 2 | (Number(/^\S+\s+(\d+)/.exec(midi)?.[1] ?? 0) << 16);
    else {
      const ctrl = /^ctrl\s(\d+)(?:\s(\d+))?/.exec(midi);
      const key = /^(key|keyon|keyoff)\s+(\d+)(?:\s+(\d+))?$/.exec(midi);
      if (ctrl) bound = ((Number(ctrl[1]) + 1) << 8) | (Number(ctrl[2] ?? 0) << 16);
      else if (key) bound = ((Number(key[2]) + 1) << 8) | (Number(key[3] ?? 0) << 16) | ({ key: 1, keyon: 2, keyoff: 3 }[key[1] as 'key'] << 24);
    }
  }
  return sync | bound;
}
/**
 * The note a bargraph sends, as Faust's MidiUI binds a passive widget's tags to its MIDI output: `[midi:key N]` and
 * `[midi:keyon N]` a key-on of key N as its value changes, `[midi:keyoff N]` a key-off (each with a channel M or not) —
 * the config's key bits (N + 1 in bits 8..15, M in 16..23, which in 24..25: 1 key, 2 keyon, 3 keyoff — as midiBits packs
 * a control's), 0 for an untagged bargraph. A tag read as MidiUI reads it (`sscanf(tag, "keyon %u %u")`, then
 * `"keyon %u"`: a space matches none or more, what follows the numbers is not read): `[midi:keyon60]` is key 60 too, M 0
 * every channel (as none — the adapter sends on the first). What the adapter would send otherwise than MidiUI is an
 * error, not a different note: a key past MIDI's 0..127 or a channel past 16 (checked before it is packed — packed, it ran
 * into the next field), two notes on one bargraph, another MIDI tag beside its note (MidiUI sends both; the adapter sends
 * the note alone), a velocity through `[scale:log]` or `[scale:exp]` (MidiUI's converter follows the scale; the adapter's
 * is linear).
 */
export function sentKeyBits(it: FaustControlMeta): number {
  const midi = (it.meta ?? []).map((m) => m.midi?.trim()).filter((m): m is string => m !== undefined);
  const notes = midi.map((m) => /^(keyon|keyoff|key)\s*\+?(\d+)(?:\s*\+?(\d+))?/.exec(m)).filter((t) => t !== null);
  if (notes.length === 0) return 0;
  const tags = midi.map((m) => `[midi:${m}]`).join('');
  if (notes.length > 1) throw new Error(`${tags} — a bargraph sends one note`);
  if (midi.length > 1) throw new Error(`${tags} — a bargraph that sends a note sends nothing else`);
  const [, which, key, channel = '0'] = notes[0];
  if (Number(key) > 127 || Number(channel) > 16) throw new Error(`${tags} — a note is key 0..127, channel 1..16 (0 or none: the first)`);
  if (scaleOf(it) !== 'linear') throw new Error(`${tags} with [scale:${metaOf(it, 'scale').trim()}] — a note's velocity is linear here`);
  return ((Number(key) + 1) << 8) | (Number(channel) << 16) | ({ key: 1, keyon: 2, keyoff: 3 }[which as 'key'] << 24);
}

/**
 * The controller a bargraph sends, as Faust's MidiUI binds a passive widget's `[midi:ctrl N]` (with a channel M or not)
 * to its MIDI output: control change N as its value changes — the config's bits as a control's (N + 1 in bits 8..15, M
 * in 16..23, which 0), 0 for a bargraph of no ctrl tag. Read as MidiUI reads it (`sscanf(tag, "ctrl %u %u")`). What the
 * adapter would send otherwise than MidiUI is an error, as with a note: a controller past 127 or a channel past 16, two
 * controllers or another MIDI tag beside one, a value through `[scale:log]` or `[scale:exp]`.
 */
export function sentCtrlBits(it: FaustControlMeta): number {
  const midi = (it.meta ?? []).map((m) => m.midi?.trim()).filter((m): m is string => m !== undefined);
  const ctrls = midi.map((m) => /^ctrl\s*\+?(\d+)(?:\s*\+?(\d+))?/.exec(m)).filter((t) => t !== null);
  if (ctrls.length === 0) return 0;
  const tags = midi.map((m) => `[midi:${m}]`).join('');
  if (midi.length > 1) throw new Error(`${tags} — a bargraph that sends a controller sends nothing else`);
  const [, ctrl, channel = '0'] = ctrls[0];
  if (Number(ctrl) > 127 || Number(channel) > 16) throw new Error(`${tags} — a controller is 0..127, channel 1..16 (0 or none: the first)`);
  if (scaleOf(it) !== 'linear') throw new Error(`${tags} with [scale:${metaOf(it, 'scale').trim()}] — a controller's value is linear here`);
  return ((Number(ctrl) + 1) << 8) | (Number(channel) << 16);
}

/** The patch's MIDI channel as faustwasm reads it (FaustBaseWebAudioDsp.parseMidiChannel): `[midichannel:N]` in its
 *  options, else a `midichannel` meta; 1..16, 0 (or anything else) every channel. */
export function midiChannelOf(json: FaustJson): number {
  let value: string | undefined;
  for (const m of json.meta ?? []) {
    const found = typeof m.options === 'string' ? /\[midichannel:([^\]]*)\]/.exec(m.options) : null;
    if (found) value = found[1];
  }
  if (value === undefined) for (const m of json.meta ?? []) if (typeof m.midichannel === 'string') value = m.midichannel;
  if (value === undefined || value.trim() === '') return 0;
  const channel = /^\s*\d+\s*$/.test(value) ? Number(value) : NaN;
  return channel >= 0 && channel <= 16 ? channel : 0;
}

/** What a plugin's page needs to know of it — `plugin.json` beside the page: its controls (its CLAP params, their ids
 *  the host's) and its bargraphs (told the page only), each in the config block's order. */
export function pluginDescription(faust: FaustJson, effect: FaustJson, info: PluginInfo): PluginDescription {
  const { params, ids } = controlsOf(faust, effect, info.voices !== undefined);
  // (a note effect as the adapter makes one: a bargraph that sends a note — adapter/src/midi.rs sends_notes. An instrument's
  // such bargraphs are no notes out: its voices play them — a sequencer in the patch strikes its own instrument)
  const noteEffect = info.voices === undefined && params.some(({ it }) => isOutput(it) && sentKeyBits(it) !== 0);
  return {
    id: info.id,
    name: info.name,
    vendor: info.vendor,
    version: info.version,
    // (the adapter's own rule for its descriptor: adapter/src/presets.rs — test/gui.test.ts holds the two together)
    features: noteEffect ? ['note-effect'] : info.voices !== undefined ? ['instrument', 'synthesizer', ...(hearsOf(faust) ? ['analyzer'] : [])] : faust.inputs === 0 ? ['instrument'] : ['audio-effect'],
    instrument: !noteEffect && (info.voices !== undefined || faust.inputs === 0),
    ...(noteEffect ? { noteEffect: true as const } : {}),
    ...(noteEffect && instrumentAfterOf(faust) !== undefined ? { instrumentAfter: instrumentAfterOf(faust) } : {}),
    ...(noteEffect && instrumentsOf(faust, sentChannels(params)) ? { instruments: instrumentsOf(faust, sentChannels(params)) } : {}),
    ...(info.voices !== undefined ? { voices: info.voices } : {}),
    params: params.flatMap(({ it }, i) => (isOutput(it) ? [] : [{
      id: ids[i],
      path: pathOf(it),
      group: groupOf(it),
      label: it.label ?? '',
      address: it.address ?? '',
      type: it.type,
      min: isToggle(it) ? 0 : (it.min ?? 0),
      max: isToggle(it) ? 1 : (it.max ?? 1),
      init: it.init ?? 0,
      step: isToggle(it) ? 1 : (it.step ?? 0),
      unit: metaOf(it, 'unit'),
      scale: metaOf(it, 'scale') === 'log' ? 'log' : metaOf(it, 'scale') === 'exp' ? 'exp' : 'linear',
      style: metaOf(it, 'style').replace(/[{].*$/, '').trim(),
      values: menuOf(it),
      hidden: isHidden(it),
    }])),
    bargraphs: params.flatMap(({ it }, i) => (isOutput(it) ? [{
      id: ids[i],
      path: pathOf(it),
      group: groupOf(it),
      label: it.label ?? '',
      address: it.address ?? '',
      type: it.type,
      min: it.min ?? 0,
      max: it.max ?? 1,
      unit: metaOf(it, 'unit'),
      hidden: isHidden(it),
    }] : [])),
  };
}

/** What a patch says of itself: `declare name "…";`, `author`, `version`, `license`, `description` — those it
 *  declares (Faust's own metadata, in its JSON's meta). */
export interface Declared {
  name?: string;
  author?: string;
  version?: string;
  license?: string;
  description?: string;
}
/** What `declare instrument` says, as written — none declared: undefined. */
function declaredInstrument(json: FaustJson): string | undefined {
  return json.meta?.find((m) => typeof m.instrument === 'string')?.instrument.trim();
}
const SLUG = /^[a-z0-9][a-z0-9-]*$/;

/** The instrument a note effect names to play its notes — `declare instrument "<slug>"`: its name in faustwave.io's
 *  plugin catalog (CLAP has no field for it). A host may play another; a name that is no slug is refused. One named a
 *  channel each (instrumentsOf): none here. */
export function instrumentAfterOf(json: FaustJson): string | undefined {
  const value = declaredInstrument(json);
  if (value === undefined || value.includes(':')) return undefined;
  if (!SLUG.test(value)) throw new Error(`declare instrument "${value}" — an instrument's name in the catalog: a-z, 0-9 and -`);
  return value;
}

/** The instruments a note effect of several parts names, a channel each — `declare instrument "1: cellar-pipe; 2:
 *  tine-73; 10: lino-drum"`: each channel (MIDI's numbering) it sends on, its instrument; said with the note output port
 *  of that channel (the adapter gives each channel the patch sends on a port, in the channels' order:
 *  adapter/src/ports.rs). `channels`: the channels it sends on. A channel it sends on not, one twice, a name that is no
 *  slug: refused. None named so: undefined. */
export function instrumentsOf(json: FaustJson, channels: number[]): { channel: number; port: number; slug: string }[] | undefined {
  const value = declaredInstrument(json);
  if (value === undefined || !value.includes(':')) return undefined;
  const sent = [...new Set(channels)].sort((a, b) => a - b);
  const named = value.split(';').map((s) => s.trim()).filter(Boolean).map((entry) => {
    const m = /^(\d+)\s*:\s*(\S+)$/.exec(entry);
    if (!m || !SLUG.test(m[2])) throw new Error(`declare instrument: "${entry}" — a channel and an instrument's name in the catalog, as "2: tine-73"`);
    const channel = Number(m[1]);
    if (!sent.includes(channel)) throw new Error(`declare instrument: channel ${channel} — the patch sends on ${sent.join(', ') || 'none'}`);
    return { channel, port: sent.indexOf(channel), slug: m[2] };
  });
  const twice = named.find((n, i) => named.findIndex((o) => o.channel === n.channel) !== i);
  if (twice) throw new Error(`declare instrument: channel ${twice.channel} twice`);
  return named;
}

/** A bargraph's sent bits, by the patch's controls: a key tag's note, or a ctrl tag's controller — that only in a
 *  note effect (a patch that sends notes): another patch's meter tagged [midi:ctrl N] sends nothing, and is not
 *  checked as a controller. */
function sentOf(params: { it: FaustControlMeta }[]): (it: FaustControlMeta) => number {
  const notes = params.some(({ it }) => isOutput(it) && sentKeyBits(it) !== 0);
  return (it) => (isOutput(it) ? sentKeyBits(it) || (notes ? sentCtrlBits(it) : 0) : 0);
}

/** The channels a note effect sends on (its notes and its controllers) (MIDI's numbering: a `[midi:keyon N]` without one, channel 1 — as the adapter
 *  reads it, adapter/src/midi.rs sent_key). */
function sentChannels(params: { it: FaustControlMeta }[]): number[] {
  const sent = sentOf(params);
  return params.flatMap(({ it }) => {
    const bits = sent(it);
    return bits ? [Math.max((bits >> 16) & 0xff, 1)] : [];
  });
}

export function declaredOf(json: FaustJson): Declared {
  const out: Declared = {};
  for (const m of json.meta ?? []) for (const key of ['name', 'author', 'version', 'license', 'description'] as const) if (typeof m[key] === 'string' && m[key].trim()) out[key] = m[key].trim();
  // (a patch that declares no name is given its file's by the compiler: not its own word)
  const fileName = json.meta?.find((m) => typeof m.filename === 'string')?.filename.replace(/[.]dsp$/, '');
  if (out.name === fileName) delete out.name;
  return out;
}

/** A control's CLAP param id by its Faust address (`/Patch/filter/cutoff`), as the package's plugin.json says it (its
 *  PluginDescription, the bundle's files as webclap-host's bundleOf gives them) — the address a presets file names; a
 *  host's module and name are only its innermost group's. An address the plugin has no control at: an error naming it. */
export function paramIdOf(files: ReadonlyMap<string, Uint8Array>, address: string): number {
  const raw = files.get('plugin.json');
  if (!raw) throw new Error('the bundle has no plugin.json — the addresses are said there (faustwave build plugin writes it)');
  const description = JSON.parse(new TextDecoder().decode(raw)) as PluginDescription;
  const p = description.params.find((q) => q.address === address);
  if (!p) throw new Error(`no control at ${address} — it has ${description.params.map((q) => q.address).join(', ') || 'none'}`);
  return p.id;
}

/** What an instrument hears of the host: `declare options "[hears:N]";` — its effect's last N inputs are the host's
 *  sound (a tuner's microphone), not the voices'; 0: none. (Faust names no such input — its poly architecture gives the
 *  host's input to the voices, which compute only while a note sounds; CLAP leaves it the plugin's: a port that is no
 *  main one, ext/audio-ports.h.) */
export function hearsOf(json: FaustJson): number {
  for (const m of json.meta ?? []) {
    const found = typeof m.options === 'string' ? /\[hears:\s*(\d+)\s*\]/.exec(m.options) : null;
    if (found) return Number(found[1]);
  }
  return 0;
}

/** The adapter with the patch's facts written into its config block, and the tables after it as one more data segment
 *  (a copy). */
/** (`outputs`: the channels of the plugin's port — the effect's sounding ones) */
export function configure(adapter: Uint8Array, faust: FaustJson, effect: FaustJson, info: PluginInfo, outputs = effect.outputs): Uint8Array {
  const magic = new TextEncoder().encode(MAGIC);
  const at = indexOf(adapter, magic);
  if (at < 0) throw new Error(`the adapter has no config block ${MAGIC}`);
  const instrument = info.voices !== undefined;
  for (const [what, n] of [['inputs', faust.inputs], ['outputs', faust.outputs], ["effect's inputs", effect.inputs], ["effect's outputs", effect.outputs]] as const)
    if (n > MAX_CHANNELS) throw new Error(`${n} ${what} — a plugin has at most ${MAX_CHANNELS} channels a side`);
  if (!(outputs >= 1 && outputs <= effect.outputs)) throw new Error(`${outputs} outputs of the effect's ${effect.outputs} — a plugin sounds on 1 to all of them`);
  if (instrument && !(Number.isInteger(info.voices) && info.voices! >= 1 && info.voices! <= MAX_VOICES))
    throw new Error(`${info.voices} voices — an instrument has 1 to ${MAX_VOICES}`);
  // the host's input: an effect's own inputs; an instrument's, its effect's last inputs past its voice's own outputs
  // (an instrument that hears a sound — the voices' sum first, then the host's channels: a tuner listening to a real
  // instrument) — an input port that is no main one (ext/audio-ports.h)
  const hears = hearsOf(faust);
  if (hears && !instrument) throw new Error('[hears:N] is an instrument\'s: its effect hears the host past its voices — this patch has none');
  // (the adapter lays the host's channels on the effect's last inputs of the voices' bus: the bus is the effect's inputs)
  if (hears && (hears >= effect.inputs || faust.outputs !== effect.inputs))
    throw new Error(`[hears:${hears}]: the effect's ${effect.inputs} inputs are the voices' ${faust.outputs} and the host's — it hears fewer than it takes`);
  const hostIn = instrument ? hears : faust.inputs;
  const { roles, params, ids } = controlsOf(faust, effect, instrument);
  // a note effect: bargraphs that send notes (sentKeyBits) — of a patch that hears no sound and has no voices (its notes
  // are its, not a voice's; a note effect has no audio ports, adapter/src/ports.rs)
  // (the instrument it names: a slug, and only a note effect's — instrumentAfterOf refuses what is none)
  const after = instrumentAfterOf(faust) ?? declaredInstrument(faust);
  // (its notes on a port each channel: where it names an instrument a channel — else on one port, as a DAW routes them)
  let byChannel = false;
  // (the page is told the controls' and bargraphs' count in 16 bits: adapter/src/page.rs tell_page, gui.ts)
  if (params.length > 0xffff) throw new Error(`${params.length} controls and bargraphs — a plugin has at most 65535: its page is told their count in 16 bits`);
  if (instrument) {
    // an instrument plays its effect's note bargraphs itself (a sequencer in the patch: adapter/src/midi.rs send_notes); a
    // voice's would be one voice's
    if (params.some(({ target, it }) => target === 0 && isOutput(it) && sentKeyBits(it) !== 0)) throw new Error('a voice sends no notes — an instrument\'s notes come from its effect ([midi:keyon N] on a bargraph there), which its voices play');
    // (and no controllers, once it plays its own notes: one voice's bargraph would move every voice's control)
    if (params.some(({ it }) => isOutput(it) && sentKeyBits(it) !== 0) && params.some(({ target, it }) => target === 0 && isOutput(it) && sentCtrlBits(it) !== 0))
      throw new Error('a voice sends no controllers — an instrument that plays its own notes moves its voices\' controls from its effect ([midi:ctrl N] on a bargraph there)');
    if (after !== undefined) throw new Error('declare instrument names the instrument after a note effect — an instrument plays its own notes');
  } else if (params.some(({ it }) => isOutput(it) && sentKeyBits(it) !== 0)) {
    if (faust.inputs > 0) throw new Error(`a patch that sends notes hears no sound — it has ${faust.inputs} inputs`);
    byChannel = instrumentsOf(faust, sentChannels(params)) !== undefined;
  } else if (after !== undefined) throw new Error('declare instrument names the instrument after a note effect — this patch sends no notes ([midi:keyon N] on a bargraph)');

  // the named values, a table after the params
  const menus = params.flatMap(({ it }, i) => menuOf(it).map((entry) => ({ i, ...entry })));
  const menusAt = CFG_PARAMS + params.length * CFG_PARAM;
  // its presets, a table after the named values: each its name and a value for each control — the params before the
  // bargraphs; an output keeps no value (adapter/src/presets.rs)
  const presets = info.presets ?? [];
  const presetsAt = menusAt + menus.length * CFG_MENU;
  const controls = params.filter(({ it }) => !isOutput(it));
  const presetSize = PRESET_NAME + controls.length * 8;
  const addresses = new Set(controls.map(({ it }) => it.address ?? ''));
  for (const p of presets) {
    if (!p.name.trim()) throw new Error('a preset needs a name');
    const unknown = Object.keys(p.values).filter((a) => !addresses.has(a));
    if (unknown.length) throw new Error(`preset "${p.name}": the patch has no control ${unknown.join(', ')}`);
  }
  if (new Set(presets.map((p) => p.name)).size !== presets.length) throw new Error('two presets share a name');
  // (as parsePresets refuses them: one start, said as true)
  if (presets.some((p) => p.start !== undefined && typeof p.start !== 'boolean')) throw new Error('a preset\'s "start" is true or false');
  if (presets.filter((p) => p.start).length > 1) throw new Error('two presets say "start": a plugin starts with one');
  // its description (clap_plugin_descriptor.description): what the patch declares, a text after the presets
  const description = declaredOf(faust).description ?? '';
  const descriptionAt = presetsAt + presets.length * presetSize;
  const end = description ? descriptionAt + new TextEncoder().encode(description).length + 1 : descriptionAt;

  // (the whole config, the block and its tables, one offset space — split below)
  const cfg = new Uint8Array(end);
  const d = new DataView(cfg.buffer);
  // a text in its field, NUL-terminated: cut at a character's start — cut at a byte, it ended in half a UTF-8 character
  const text = (s: string, off: number, cap: number) => {
    const bytes = new TextEncoder().encode(s);
    let end = Math.min(bytes.length, cap - 1);
    while (end > 0 && end < bytes.length && (bytes[end] & 0xc0) === 0x80) end--;
    cfg.set(bytes.subarray(0, end), off);
  };
  // the plugin's id is not cut: cut, two ids could become one, and a host take the one plugin for the other
  if (new TextEncoder().encode(info.id).length > 63) throw new Error(`the plugin id "${info.id}" is longer than 63 bytes — a CLAP id is not cut, choose a shorter one`);
  text(MAGIC, 0, 9);
  const u32s = [
    (instrument ? 1 : 0) | (byChannel ? 2 : 0) | ((presets.findIndex((p) => p.start) + 1) << 8),
    faust.size,
    effect.size,
    info.voices ?? 1,
    hostIn,
    faust.outputs,
    outputs,
    roles.freq,
    roles.gain,
    roles.gate,
    menus.length,
    menusAt,
    roles.key,
    roles.vel,
    params.length,
  ];
  u32s.forEach((v, i) => d.setUint32(8 + 4 * i, v >>> 0, true));
  text(info.id, 68, 64);
  text(info.name, 132, 64);
  text(info.vendor, 196, 64);
  text(info.version, 260, 16);
  d.setUint32(284, info.gui ? 1 : 0, true);
  // (the tail is measured on the built plugin — withTail; until then: endless)
  d.setFloat64(288, -1, true);
  d.setUint32(296, info.gui?.width ?? 0, true);
  d.setUint32(300, info.gui?.height ?? 0, true);
  d.setUint32(304, description ? descriptionAt : 0, true);
  if (description) text(description, descriptionAt, end - descriptionAt);
  d.setUint32(316, midiChannelOf(faust), true);
  // each key's frequency as faustwasm computes it (FaustWebAudioDspVoice.midiToFreq), to the last bit
  for (let key = 0; key < 128; key++) d.setFloat64(CFG_FREQ + 8 * key, 440 * 2 ** ((key - 69) / 12), true);
  const sent = sentOf(params);
  params.forEach(({ target, it }, i) => {
    const o = CFG_PARAMS + i * CFG_PARAM;
    const toggle = isToggle(it);
    const min = toggle ? 0 : (it.min ?? 0);
    const max = toggle ? 1 : (it.max ?? 1);
    const step = toggle ? 1 : (it.step ?? 0);
    d.setUint32(o, target, true);
    d.setUint32(o + 4, it.index!, true);
    d.setFloat64(o + 8, min, true);
    d.setFloat64(o + 16, max, true);
    d.setFloat64(o + 24, it.init ?? 0, true);
    d.setFloat64(o + 32, step, true);
    text(it.label ?? it.address ?? '', o + 40, 32);
    text(metaOf(it, 'unit'), o + 72, 16);
    // (the host's module: the group the control sits in, as the patch names it — one level in a host's menu, not the
    // patch's rows: openDAW nests every part of a module, 03.12.)
    text(it.section ?? '', o + 96, 64);
    const named = menuOf(it).length > 0;
    const whole = (x: number) => Number.isInteger(x);
    const stepped = toggle || named || (step > 0 && whole(step) && whole(min) && whole(max)) ? 1 : 0;
    // (a bargraph's key tag is the note it sends, its ctrl tag the controller — sentKeyBits, sentCtrlBits; adapter/src/midi.rs
    // sent_key, sent_ctrl)
    const flags = isOutput(it) ? PARAM_OUTPUT | sent(it) : stepped | midiBits(it) | (named ? 32 : 0);
    d.setUint32(o + 88, (flags | (isHidden(it) ? PARAM_HIDDEN : 0)) >>> 0, true);
    d.setUint32(o + 92, ids[i], true);
  });
  menus.forEach(({ i, label, value }, k) => {
    const o = menusAt + k * CFG_MENU;
    d.setUint32(o, i, true);
    d.setFloat64(o + 8, value, true);
    text(label, o + 16, 24);
  });
  d.setUint32(276, presets.length, true);
  d.setUint32(280, presets.length ? presetsAt : 0, true);
  presets.forEach((p, k) => {
    const o = presetsAt + k * presetSize;
    text(p.name, o, PRESET_NAME);
    // each param's value: what the preset sets it to (presets.ts — the one rule)
    controls.forEach(({ it }, i) => {
      const [min, max] = isToggle(it) ? [0, 1] : [it.min ?? 0, it.max ?? 1];
      d.setFloat64(o + PRESET_NAME + i * 8, presetValue(p, it.address ?? '', { min, max, init: it.init ?? 0 }), true);
    });
  });
  const out = adapter.slice();
  out.set(cfg.subarray(0, CFG_LEN), at);
  return end > CFG_LEN ? withData(out, cfg.subarray(CFG_LEN), magic, CFG_TABLES) : out;
}

/** The plugin: the configured adapter merged with the patch's two Faust modules — one module, no imports (a threaded adapter's: its shared memory and WASI); `samples`, the
 *  "faust" module's soundfiles decoded, carried in it (samples.ts). */
export function pluginModule(adapter: Uint8Array, faust: FaustPart, effect: FaustPart, info: PluginInfo, samples: PluginSample[] = []): Uint8Array<ArrayBuffer> {
  // (the two Faust modules and the adapter of one precision: their imports and exports are typed by it)
  const double = isDouble(faust);
  if (isDouble(effect) !== double) throw new Error('the patch and its effect are compiled in different precisions');
  if (adapterIsSingle(adapter) === double) throw new Error(`the patch is compiled in ${double ? 'double' : 'single'} precision, the adapter is the ${double ? 'single' : 'double'} one (faustwasm-webclap${double ? '-double' : ''}.wasm takes it)`);
  const merged = mergeWasm([
    ['env', configure(adapter, faust.json, effect.json, info, effect.sounding)],
    // (libfaust's JSON, a data segment at address 0, stays behind: the config block says what the adapter needs of it)
    ['faust', faust.code, { data: false }],
    ['effect', effect.code, { data: false }],
  ]);
  return samples.length ? withData(merged, samplesBlob(samples), new TextEncoder().encode(MAGIC), CFG_SAMPLES) : merged;
}

/** The plugin with its tail written in (seconds it sounds on after its input or its last note ends; < 0: endless) — a
 *  copy; the config block lies in the module's data as configure wrote it. */
export function withTail(module: Uint8Array<ArrayBuffer>, seconds: number): Uint8Array<ArrayBuffer> {
  const at = indexOf(module, new TextEncoder().encode(MAGIC));
  if (at < 0) throw new Error(`the plugin has no config block ${MAGIC}`);
  const out = module.slice();
  new DataView(out.buffer).setFloat64(at + 288, seconds, true);
  return out;
}

function indexOf(hay: Uint8Array, needle: Uint8Array): number {
  outer: for (let i = 0; i + needle.length <= hay.length; i++) {
    for (let k = 0; k < needle.length; k++) if (hay[i + k] !== needle[k]) continue outer;
    return i;
  }
  return -1;
}
