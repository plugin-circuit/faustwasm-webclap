/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * From a patch's source to its plugin, through faustwasm: the two Faust modules compiled as the adapter takes them
 * (imported memory; single precision, or `-double` as the arguments say), the plugin made of them, its tail measured and
 * written in.
 *
 * faustwasm is the caller's — its module and a compiler of it are handed in, so this package loads none (it runs in a
 * browser as in Node).
 */
import { declaredOf, hearsOf, nameLabel, pluginDescription, type Declared, type FaustJson, type FaustPart, type PluginInfo, isDouble } from './plugin.js';
import { buildPlugin, samplesFor, type Sounds } from './build.js';
import type { PluginDescription } from './gui.js';

interface Factory {
  code: Uint8Array;
  json: string;
}
/** The part of faustwasm's FaustCompiler used. */
export interface Compiler {
  createPolyDSPFactory(name: string, code: string, args: string): Promise<Factory | null>;
  getErrorMessage(): string;
}
/** The part of the faustwasm module used: its poly generator splits an instrument into its voice and its effect. */
export interface Faustwasm {
  FaustPolyDspGenerator: new () => {
    compile(compiler: any, name: string, code: string, args: string): Promise<unknown>;
    voiceFactory: Factory | null;
    effectFactory: Factory | null;
  };
}

/** The voices a patch asks for: `declare options "[nvoices:N]";` (faustwasm) or `declare nvoices "N";` (the faust2xx
 *  tools) — 0 without. */
export function voicesOf(json: FaustJson): number {
  for (const m of json.meta ?? []) {
    const found = typeof m.options === 'string' ? /\[nvoices:\s*(\d+)\s*\]/.exec(m.options) : null;
    if (found) return Number(found[1]);
  }
  for (const m of json.meta ?? []) if (typeof m.nvoices === 'string' && /^\s*\d+\s*$/.test(m.nvoices)) return Number(m.nvoices);
  return 0;
}


/** Does the source define a top-level `effect` (Faust's poly convention: one effect over the voices' sum)? A look before
 *  compiling it. One inside a comment matches too — the compiler then finds none, and the patch plays without; one
 *  inside a `with` or an environment fails the patch (faustParts: Faust does not say "there is none" of it). Not seen:
 *  an `effect` that only an imported library defines — such an instrument
 *  plays without it (a known limit: asking the compiler instead aborts libfaust uncatchably on a patch without one). */
export function definesEffect(source: string): boolean {
  return /^[ \t]*effect[ \t]*(\(|=)/m.test(source);
}

/**
 * The patch with its voice and its effect in a group of its name: Faust names a program's top only when it is not one
 * group already, so a patch whose controls lie in one group of their own (`/space/size`) had no name in front, and one
 * without `declare name` the compiler's (`/patch/…`). In the group every address starts with the name
 * (`/Wander_Ring/space/size`) — Faust's own top group, said outright; a part already in it is left as it is (`wrap`).
 * The patch in an environment, as faustwasm's poly generator puts it: its declarations and imports hold there. A patch
 * that declares no name is given it (`declared: false`): a module's name is then its own whatever the compiler's name is
 * (an IDE's is an identifier of its own) — the name a control's path leaves out (plugin.ts itemsOf).
 */
export function namedSource(source: string, name: string, wrap: { process: Wrap; effect?: Wrap }, declared = true): string {
  const label = nameLabel(name);
  // (round a lone group of the patch's own, the group says so — [fw:name], in the JSON its meta, never in an address:
  // a page draws the patch as that group, as Faust drew it before)
  const part = (symbol: string, wrapped: Wrap) =>
    `${symbol} = ${wrapped ? `vgroup("${label}${wrapped === 'lone' ? '[fw:name]' : ''}", faustwave_patch.${symbol})` : `faustwave_patch.${symbol}`};\n`;
  // (all of it before the patch's first line, on that line: libfaust's errors name the patch's own lines)
  return (declared ? '' : `declare name "${label}"; `) + `faustwave_patch = environment { ${source}\n};\n` + part('process', wrap.process) + (wrap.effect === undefined ? '' : part('effect', wrap.effect));
}

/** Whether a module's controls already lie in a group of `label` (its top, one group of that name): a part `namedSource`
 *  leaves as it is. */
export const namedAs = (json: FaustJson, label: string) => json.ui.length === 1 && json.ui[0].label === label;

/** How a part goes in its name's group: not (it lies in it, `namedAs`); `'lone'`: its top is one group of its own,
 *  which libfaust leaves unnamed — the group round it is marked (`[fw:name]`), a page draws the patch as that group as
 *  before; `true`: its top is the group libfaust put round more than one thing, named as the compile (`json.name`). */
export type Wrap = boolean | 'lone';
export const wrapOf = (json: FaustJson, label: string): Wrap =>
  namedAs(json, label) ? false : json.ui.length === 1 && json.ui[0].label !== json.name ? 'lone' : true;

/**
 * A patch's two Faust modules: an instrument's voice and its effect (as faustwasm adapts them to each other), or the
 * patch and a module passing its output through. `voices` undefined: as the patch declares (`[nvoices:N]`), none: an
 * effect. Returns the voices it plays with (undefined: an effect) and what the patch declares of itself.
 * Every address starts with the patch's name — `declare name`, else `name` (a file's), else "patch" (`namedSource`).
 * An effect the patch defines and that does not compile fails the patch (faustwasm would play it without: an
 * instrument whose sound IS its effect was built silent, without a word).
 */
export async function faustParts(
  faustwasm: Faustwasm,
  compiler: Compiler,
  source: string,
  options: { voices?: number; args?: string; name?: string } = {},
): Promise<{ faust: FaustPart; effect: FaustPart; voices: number | undefined; declared: Declared }> {
  const args = options.args ?? '-ftz 2';
  const partOf = (f: Factory | null): FaustPart => {
    if (!f) throw new Error(compiler.getErrorMessage() || 'the patch did not compile');
    return { code: new Uint8Array(f.code), json: JSON.parse(f.json) as FaustJson };
  };
  const through = async (n: number) => partOf(await compiler.createPolyDSPFactory('through', `process = ${Array(n).fill('_').join(',')};`, args));
  // (the patch as it is first: what libfaust says of it is about its own lines)
  const patch = partOf(await compiler.createPolyDSPFactory('patch', source, args));
  const voices = options.voices ?? voicesOf(patch.json);
  const declared = declaredOf(patch.json);
  const label = nameLabel(declared.name ?? options.name ?? 'patch');
  // (the patch alone — in its name's group, unless it is there already)
  const own = declared.name !== undefined;
  const alone = async () => {
    const wrap = wrapOf(patch.json, label);
    return wrap ? partOf(await compiler.createPolyDSPFactory('patch', namedSource(source, label, { process: wrap }, own), args)) : patch;
  };
  // (an effect, or an instrument without an `effect`: faustwasm's poly generator would try the effect anyway — libfaust
  // fails it with an exception it cannot catch, "Aborted(…exception catching…)" — and then compile just the patch,
  // which is `patch` already)
  if (hearsOf(patch.json) && !(voices && definesEffect(source))) throw new Error('[hears:N] is an instrument\'s: its effect hears the host — the patch has no voices or no effect');
  if (!voices || !definesEffect(source)) return { faust: await alone(), effect: await through(patch.json.outputs), voices: voices || undefined, declared };
  const first = await generated(faustwasm, compiler, source, args);
  // (an `effect =` the compiler does not see, in a comment: there is no effect)
  if (!first) return { faust: await alone(), effect: await through(patch.json.outputs), voices, declared };
  const wrap = { process: wrapOf(first.faust.json, label), effect: wrapOf(first.effect.json, label) };
  const made = wrap.process || wrap.effect ? (await generated(faustwasm, compiler, namedSource(source, label, wrap, own), args))! : first;
  // (what it hears of the host, `[hears:N]`: the effect's last N inputs, past the voice's own outputs — Faust joins the
  // voice to the effect by `<:`, so the effect takes a multiple of them; its inputs past the voice's are the host's)
  const hears = hearsOf(patch.json);
  if (hears && made.effect.json.inputs - patch.json.outputs !== hears)
    throw new Error(`[hears:${hears}]: the effect takes ${made.effect.json.inputs} inputs, the voice gives ${patch.json.outputs} — the host's ${hears} come after the voice's, ${patch.json.outputs + hears} in all`);
  return { ...made, voices, declared };
}

/** An instrument's voice and effect as faustwasm's poly generator makes them; null: the effect is none the compiler sees.
 *  (The generator compiles three times — the effect alone, as the patch wrote it; the voice on the bus both share; the
 *  effect on that bus — and goes on without the effect when one of them fails, with a warning on the console: what each
 *  made and why it failed is kept here. The first one's outputs are the effect's own.) */
async function generated(faustwasm: Faustwasm, compiler: Compiler, source: string, args: string): Promise<{ faust: FaustPart; effect: FaustPart } | null> {
  const partOf = (f: Factory | null): FaustPart => {
    if (!f) throw new Error(compiler.getErrorMessage() || 'the patch did not compile');
    return { code: new Uint8Array(f.code), json: JSON.parse(f.json) as FaustJson };
  };
  const tries: { made?: Factory | null; failed?: unknown }[] = [];
  const seen: Compiler = Object.create(compiler);
  seen.createPolyDSPFactory = async (name, code, a) => {
    const t: (typeof tries)[number] = {};
    tries.push(t);
    try {
      return (t.made = await compiler.createPolyDSPFactory(name, code, a));
    } catch (e) {
      t.failed = e;
      throw e;
    }
  };
  const g = new faustwasm.FaustPolyDspGenerator();
  await g.compile(seen, 'patch', source, args);
  const said = (e: unknown) => (e instanceof Error ? e.message : String(e));
  const alone = tries[0]?.made;
  if (!g.effectFactory || !alone) {
    const at = tries.findIndex((t) => t.failed !== undefined);
    const why = at < 0 ? compiler.getErrorMessage() : said(tries[at].failed);
    if (at === 0 && why.includes('undefined symbol : effect')) return null;
    throw new Error(`${at === 1 ? 'the patch does not compile with its effect' : "the patch's effect does not compile"}${why ? `: ${why}` : ''}`);
  }
  // (never 0: Faust does not compile a program without an output)
  return { faust: partOf(g.voiceFactory), effect: { ...partOf(g.effectFactory), sounding: (JSON.parse(alone.json) as FaustJson).outputs } };
}

/** A patch's decoded sounds by the names its soundfiles' urls give (`soundfile("s[url:{'a.wav'}]", 2)`: `a.wav`). */
export type { Sounds };

/**
 * The plugin of a patch: compiled, merged with `adapter` (this package's `faustwasm-webclap.wasm` for single precision,
 * Faust's default, `faustwasm-webclap-double.wasm` for `-double`; or both, the patch's taken — and with `threads`, the
 * two threaded ones, `faustwasm-webclap-threads.wasm` and `…-threads-double.wasm`, a plugin whose sound a host may play
 * on a thread of its own), its samples carried in it,
 * its tail measured. What `info` leaves open the patch's own declarations fill: its name (`declare name`, else
 * `options.name` — a file's —, else "Plugin"), its vendor (`declare author`), its version (the id is the caller's: `info.id`, required);
 * `info.voices` as `faustParts` takes it. `info.gui` its GUI's size, or the size of the GUI for these controls: asked
 * once the patch is compiled, with the plugin's description and Faust's UI trees (its voice's, its effect's) — a page laid
 * out to its controls starts at its own size (clap.gui get_size). Returns the plugin, what it was built as (`info`), its
 * description for a page (`plugin.json`), its tail in seconds.
 */
/** The size of a plugin's page for its controls: its description (the params a host has, its bargraphs) and Faust's UI
 *  trees, its voice's and its effect's. */
export type GuiSizeOf = (description: PluginDescription, trees: unknown[][]) => { width: number; height: number };

export async function compilePlugin(
  faustwasm: Faustwasm,
  compiler: Compiler,
  adapter: Uint8Array | { single: Uint8Array; double: Uint8Array; threads?: { single: Uint8Array; double: Uint8Array } },
  source: string,
  info: Partial<Omit<PluginInfo, 'gui'>> & { gui?: PluginInfo['gui'] | GuiSizeOf } = {},
  options: { args?: string; sounds?: Sounds; name?: string } = {},
): Promise<{
  module: Uint8Array<ArrayBuffer>;
  info: PluginInfo;
  description: PluginDescription;
  declared: Declared;
  faust: FaustJson;
  effect: FaustJson;
  voices: number | undefined;
  tail: number;
}> {
  const { faust, effect, voices, declared } = await faustParts(faustwasm, compiler, source, { voices: info.voices, args: options.args, name: options.name || info.name });
  const name = info.name || declared.name || options.name || 'Plugin';
  // the id is its maker's to give: a reverse URI (CLAP plugin.h: "eg: com.u-he.diva") — Faust declares none, and one
  // made of the name collides with another maker's plugin of that name
  if (!info.id) throw new Error('a plugin needs its id: a reverse URI of its maker, as CLAP asks ("com.u-he.diva") — give it (--id, info.id)');
  const resolved: PluginInfo = {
    id: info.id,
    name,
    vendor: info.vendor || declared.author || 'Faust',
    version: info.version || declared.version || '1.0.0',
    ...(voices ? { voices } : {}),
    ...(info.presets?.length ? { presets: info.presets } : {}),
  };
  // (its GUI's size: given, or of its controls — the description needs none of it)
  const gui = typeof info.gui === 'function' ? info.gui(pluginDescription(faust.json, effect.json, resolved), [faust.json.ui, effect.json.ui]) : info.gui;
  if (gui) resolved.gui = gui;
  // (one adapter: it must be the patch's precision's; both: the one it takes)
  const own = adapter instanceof Uint8Array ? adapter : isDouble(faust) ? adapter.double : adapter.single;
  const threads = adapter instanceof Uint8Array ? undefined : adapter.threads?.[isDouble(faust) ? 'double' : 'single'];
  const { module, tail } = await buildPlugin(own, faust, effect, resolved, samplesFor(faust.json, options.sounds ?? {}, effect.json), threads);
  return {
    module,
    info: resolved,
    description: pluginDescription(faust.json, effect.json, resolved),
    declared,
    faust: faust.json,
    effect: effect.json,
    voices,
    tail,
  };
}
