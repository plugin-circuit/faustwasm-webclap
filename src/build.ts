/*
 * Copyright (c) 2026 Mani Weber
 * SPDX-License-Identifier: MIT
 */

/**
 * A patch's compiled parts made into the plugin a host loads: its samples found for its soundfiles, the parts merged
 * with the adapter, its tail measured and written in. The one way from parts to a
 * plugin — the CLI's `compilePlugin` takes it after compiling, a host that compiles its own parts (the FaustWave IDE's
 * export) takes it as it is.
 */

import { adapterIsThreaded, pluginModule, soundfilesOf, withTail, type FaustJson, type FaustPart, type PluginInfo } from './plugin.js';
import type { PluginSample } from './samples.js';
import { measureTail } from './tail.js';

/** Decoded sounds by the names a patch's soundfiles give (`soundfile("x[url:{'a.wav';'b.wav'}]", n)`). */
export type Sounds = Record<string, { sampleRate: number; channels: Float32Array[] }>;

/** A decoded sound as `Sounds` holds it — a browser's `AudioBuffer` (`decodeAudioData`), or anything shaped so: its rate
 *  and each channel, copied (an AudioBuffer's channel is a view into it, unreadable once the buffer is detached). */
export function soundOf(buffer: { sampleRate: number; numberOfChannels: number; getChannelData(channel: number): Float32Array }): Sounds[string] {
  return { sampleRate: buffer.sampleRate, channels: Array.from({ length: buffer.numberOfChannels }, (_, c) => buffer.getChannelData(c).slice()) };
}

/** The samples of a patch: each soundfile at its zone, its parts by the names its url gives, from `sounds` — the
 *  "faust" module's (the voices'), then an instrument's `effect`'s, each in its own module. Throws for a name `sounds`
 *  does not have. */
export function samplesFor(faust: FaustJson, sounds: Sounds, effect?: FaustJson): PluginSample[] {
  const of = (json: FaustJson, inEffect: boolean): PluginSample[] =>
    soundfilesOf(json).map((sf) => ({
      index: sf.index,
      ...(inEffect ? { effect: true } : {}),
      parts: sf.names.map((n) => {
        const s = sounds[n];
        if (!s) throw new Error(`the patch plays "${n}" — no such sound was given`);
        return s;
      }),
    }));
  return [...of(faust, false), ...(effect ? of(effect, true) : [])];
}

/** The plugin of `faust` and `effect` as `info` names it, its `samples` in it, its tail measured (`silent`: it went
 *  quiet within the measure). Its memory declares no maximum: it grows as its instances need — a module's own memory,
 *  which no host gives a ceiling to (the advice to declare one, wclap-host-js's "Plug-in memory", is for an imported
 *  memory a host makes). `threads`, the threaded adapter of the same precision: the plugin is made with it instead - its
 *  tail measured on the other one's, which plays the same on one thread. */
export async function buildPlugin(
  adapter: Uint8Array,
  faust: FaustPart,
  effect: FaustPart,
  info: PluginInfo,
  samples: PluginSample[] = [],
  threads?: Uint8Array,
): Promise<{ module: Uint8Array<ArrayBuffer>; tail: number; silent: boolean }> {
  if (threads && !adapterIsThreaded(threads)) throw new Error('the adapter given for threads is not a threaded one (faustwasm-webclap-threads.wasm, faustwasm-webclap-threads-double.wasm)');
  const built = pluginModule(adapter, faust, effect, info, samples);
  const { seconds, silent } = await measureTail(built);
  return { module: withTail(threads ? pluginModule(threads, faust, effect, info, samples) : built, seconds), tail: seconds, silent };
}
