# faustwasm-webclap

A [Faust](https://faust.grame.fr) patch as a WebCLAP plugin: one `.wasm` module without
imports that speaks [CLAP](https://cleveraudio.org), packed as `<Name>.wclap` — a library.

**Try it: [faustwave.io/webclap](https://faustwave.io/webclap)** — write a patch, hear it as a plugin, download it, all
in the browser. On the command line, the [FaustWave CLI](https://faustwave.io/cli) does it:

```
faustwave build plugin keys.dsp
→ faust-keys.wclap.tar.gz    the plugin (module.wasm, plugin.json), its page, LICENSE, THIRD-PARTY-NOTICES.md
                             — named after the patch's declare name "Faust Keys"; a web host takes it as it is
```

It plays **as the patch plays in [faustwasm](https://github.com/grame-cncm/faustwasm), sample for sample** — the tests
render every case through both and expect a difference of 0. Two places differ, on purpose: a stolen voice (below),
and an instrument's effect that plays a soundfile — faustwasm gives soundfiles to the voices alone, the effect's stays
empty; here the effect has its own.

Not to be confused with Faust's own `faust2clap`, which builds a native CLAP plugin through C++ and CMake. This
package makes the WebAssembly kind (WCLAP) — for hosts in a browser, and for a CLAP DAW through a wclap bridge — and
needs no toolchain to make one: it runs wherever faustwasm runs.

## How it works

Three wasm modules become one:

| Module | What it is |
|---|---|
| the adapter (`adapter/`, Rust, `no_std`, ~100 kB, most of it the config block) | the CLAP plugin: entry, factory, ports, params, state, notes, voices, the maths Faust imports |
| `faust` | the patch compiled by libfaust — an effect, or an instrument's voice |
| `effect` | an instrument's `effect = …` over the voices' sum, or a module passing its input through |

The Faust modules are compiled with imported memory (faustwasm's `createPolyDSPFactory`), in single precision as Faust
compiles by default, or in double with Faust's own `-double` (`args: '-ftz 2 -double'`); the adapter is built once for
each (`adapter.wasm`, `adapter-double.wasm`), and a patch is merged only with its precision's. What the adapter
must know of a patch — its controls, their ranges, which of them the notes play — is written into a config block in
the adapter's data before the merge (`src/plugin.ts`, `configure`). The merge (`src/merge.ts`) is a small wasm linker
of its own, in place of binaryen's `wasm-merge`: no dependencies, and it runs in a browser as in Node. No Rust is
needed to make a plugin — the built adapter ships with the package.

### Threaded

With the threaded adapters beside the two (`threads: { single, double }`, from `adapter-threads.wasm` and
`adapter-threads-double.wasm`) the plugin is a threaded WebCLAP: a host may run its `process` on a second instance of the
module while the main thread reads texts, loads a state or talks to its page. It imports its memory (`env.memory`,
shared, at most 1 GiB) and a few WASI functions, and exports `_initialize`, wasi-libc's `wasi_thread_start` and the
`wclap_thread_*` functions a second instance is attached with (`adapter/src/two_threads.rs`); a host without threads
runs it on one. It sounds the same, is about 15 kB larger, and carries `threadsNotices` instead of `notices` (`…/notices`): wasi-libc is in it.

## What a plugin has

- **An effect or an instrument.** Voices as the patch declares them (`declare options "[nvoices:N]";` or
  `declare nvoices "N";`); a patch that takes no sound in is an instrument, as with `faust2clap`.
  A polyphonic instrument plays as faustwasm's poly dsp does: `freq` / `gain` / `gate` (and
  `key`, `vel`), a released voice free again below −90 dB. A voice stolen while it sounds (every voice busy) fades
  its old note out over 10 ms with the gate down, then its new note in over as long, a raised cosine each, from the
  top of the block after the note — faustwasm (and Faust's poly-dsp) fade over half a block, linearly: 1.3 ms at a
  browser's 128 frames, shorter than one wave of a low note, so a stolen bass note was heard to wobble.
- **An instrument that hears the host.** `declare options "[nvoices:N][hears:M]";`: the effect's last M inputs are the
  host's sound, after the voice's own outputs — the effect takes them both (Faust joins the voice to it by `<:`, so
  the voice's outputs plus M). The plugin gets a second input, no main one, named "side in", and the feature
  `analyzer` (ext/audio-ports.h, plugin-features.h). A tuner listening to a real instrument while its own voices play.
- **Params**: every other control, automatable, with its unit and steps as text, its groups (`hgroup`, `vgroup`) as
  the param's module, a menu's or radio's values (`[style:menu{'Sine':0;'Saw':1}]`) by their names. A param's id is a hash of its Faust
  path — it stays the same while the control is where it is, so automation and saved states survive a changed patch.
- **Events on their sample**: notes, param values and MIDI split the block where they fall — an instrument's
  `effect` too, which plays after the voices: it is cut where one of its controls changed (faustwasm sets them at the
  block's start).
- **MIDI as faustwasm maps it**: `[midi:ctrl N]`, `[midi:ctrl N M]`, `[midi:pitchwheel]`, `[midi:key N]`,
  `[midi:keyon N]`, `[midi:keyoff N]`, `[midichannel:N]`; CC 120 / 123.
- **Notes out — a note effect**: a bargraph tagged `[midi:key N]`, `[midi:keyon N]` or `[midi:keyoff N]` (with a channel
  `M` or not) sends notes, as Faust's MidiUI sends them: a key-on of key `N` as its value changes, its velocity the value
  laid onto 0..127 (0: the note's end), `[midi:keyoff N]` a key-off. The patch is then a CLAP note effect (the feature
  `note-effect`, a note output port, no audio ports — its sound is no one's), its notes sent at the end of the block
  (MidiUI reads a bargraph after the patch ran, too). Without a channel on the first (MidiUI sends on all sixteen; a CLAP
  note on names one; channel 0 is MidiUI's "every channel", the same). The tag is read as MidiUI reads it. A patch
  with voices, or one that hears sound, sends none: the build fails — as do a key past 127, a channel past 16, two notes
  on one bargraph, another MIDI tag beside a note and a velocity on a `[scale:log]`/`[scale:exp]` bargraph (MidiUI
  would send those otherwise). A reset or a deactivate sends no note off: a note ends when its bargraph changes (CLAP
  headers ask for none there). `%i` in a `par` names a
  key a bargraph — `par(k, 128, … hbargraph("note %k[midi:keyon %k]", 0, 1))`; `examples/arp.dsp` is an arpeggiator, `examples/chord.dsp` plays a chord from each key.
  `declare instrument "<slug>"` names the instrument to play its notes — its name in faustwave.io's plugin catalog
  (CLAP has no field for it): `plugin.json` says it as `instrumentAfter`, for a host to put it after the note effect.
  Only a note effect names one, and only a slug (a-z, 0-9, -): otherwise the build fails. A note effect of parts on
  several channels names one a channel — `declare instrument "1: cellar-pipe; 2: tine-73; 10: lino-drum"` (MIDI's
  numbering; a tag without a channel sends on 1): `plugin.json` says them as `instruments`, each with the note output
  port of its channel, for a host to play each port on its own: such a plugin has a note output port each channel it
  sends on, in order (`notes out ch 1`, …). Any other sends every note on its one port, its channel in the note, as a
  DAW routes them. A channel it sends on not, one twice: the build fails. At most 65535 controls and bargraphs: the
  plugin's page is told their count in 16 bits.
  Beside its notes a note effect sends control changes: a bargraph tagged `[midi:ctrl N]` (with a channel `M` or not)
  sends control change `N` as MidiUI does, its value laid onto 0..127 — as the value comes to another of MIDI's
  numbers, at the end of the block, on its channel's port (CLAP has no controller of its own: a `clap_event_midi`; the
  note output ports take CLAP's notes and MIDI). An instrument after it hears it as any CC (`[midi:ctrl N]` on its
  control) — a sequencer playing its instruments' controls. Two controllers or another MIDI tag beside one, a
  controller past 127, a channel past 16, a `[scale:log]`/`[scale:exp]` one: the build fails.
- **Transport** through Faust's own MIDI sync metadata: `[midi:start]` is 1 as the host's transport begins,
  `[midi:stop]` 0 as it ends, `[midi:clock]` toggles 24 times a quarter note at the host's tempo, on its sample. No hand turns
  them, so they are `CLAP_PARAM_IS_HIDDEN` params (as Faust's `[hidden:1]`): a host shows them to no one.
- **Soundfiles**: the decoded samples are carried in the module (a web host has no file system) — the voices' and an
  instrument's effect's alike.
- **State** (`clap.state`), **latency** (none), **tail** (`clap.tail`, measured on the built plugin — at its defaults and with each preset, the longest).
- **Presets of its own** (factory content): found through `clap.preset-discovery-factory/2` (one provider, its
  presets in the plugin — `CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN`, each its number as its load key) and loaded through
  `clap.preset-load/2`, the values set as a state's are. A preset leaves what the transport plays. See *Presets* below.
- **A page of its own**: any `index.html` is the plugin's interface, through `clap.gui` with the webview API and
  `clap.webview/3` — see below.
- **Modulation** (`CLAP_PARAM_IS_MODULATABLE`, `CLAP_EVENT_PARAM_MOD`): every control but one whose values have names
  (a menu, a radio) takes the host's modulation — an offset the patch plays beside the control's value, held to its
  range (a stepped control to its whole numbers); the value itself, what the host and a state know, stays. The page is
  told each offset (`state.modulation`) and may draw it round its knob. Not per note, key or channel.
- **Bargraphs told the page**: each bargraph — Faust's output beside the sound — is told the plugin's page, with the
  controls' values, as the last block left it (`state.bargraphs`; `plugin.json` lists them as `bargraphs`). They are no
  CLAP params: in CLAP the host is the controller of the params (`ext/params.h`), and CLAP has no meters — as
  read-only params they failed the clap-validator's param tests. A host does not see them; a state carries the controls.

**Memory**: the module's own (exported), with no maximum declared — it grows as the instances in it need, as many as
a host makes (the wclap-bridge keeps one module for every track of a plugin). The advice to declare a realistic
maximum (wclap-host-js, "Plug-in memory") is for an imported memory, which a host makes.

Limits: 32 voices, 8 channels, one audio port in and out, 16 soundfiles; as many params as the config block holds
(`MAX_PARAMS`, 401 — controls and bargraphs together).

## Install

```
npm install @faustwave/faustwasm-webclap @grame/faustwasm
```

faustwasm (Faust's compiler as WebAssembly, LGPL) is a peer dependency: you bring the version you use.

## The library

```js
// build.mjs — Node, run where examples/keys.dsp of this repository lies (it reads keys.dsp from there)
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { gzipSync } from 'node:zlib';
import { compilePlugin, pluginPackage, tar } from '@faustwave/faustwasm-webclap';
// faustwasm's ES module build, by its path: its package's `main` names its CommonJS build, which Node imports empty
import * as faustwasm from '@grame/faustwasm/dist/esm/index.js';

// a FaustCompiler of faustwasm — in Node from its libfaust-wasm.js, in a browser as faustwasm describes
const libfaust = await faustwasm.instantiateFaustModuleFromFile(fileURLToPath(import.meta.resolve('@grame/faustwasm/libfaust-wasm/libfaust-wasm.js')));
const compiler = new faustwasm.FaustCompiler(new faustwasm.LibFaust(libfaust));
// the adapter, in single and double precision
const read = (p) => new Uint8Array(readFileSync(new URL(import.meta.resolve(`@faustwave/faustwasm-webclap/${p}`))));
const adapter = { single: read('adapter.wasm'), double: read('adapter-double.wasm') };

const source = readFileSync('keys.dsp', 'utf8');
const { module, info, description, tail } = await compilePlugin(faustwasm, compiler, adapter, source, {
  id: 'com.example.keys', // what is left out, the patch's own `declare name / author / version` fill
  // (its `declare description` is the CLAP descriptor's description — as Faust's JSON gives it: Faust writes an
  // apostrophe in a declare as a hyphen, "LFO's" comes out "LFO-s")
}, { args: '-ftz 2' }); // Faust's own arguments; `sounds` for its soundfiles
const files = pluginPackage(module, 'MIT'); // its LICENSE's text; a page of its own: pluginPackage(module, licence, pageFiles)
writeFileSync('keys.wclap.tar.gz', gzipSync(tar(files))); // in a browser: CompressionStream('gzip')
console.log(`${info.name} ${info.version} by ${info.vendor}`); // Faust Keys 1.0.0 by faustwasm-webclap
```

A control's CLAP param id by its Faust address — the address a presets file names; a host's module and name are
only its innermost group's: `paramIdOf(files, '/Patch/filter/cutoff')`, `files` the bundle's (webclap-host's
`(await bundleOf(tarGz)).files`), read from its plugin.json.

Its presets: `presets` beside `id` — see *Presets*. Step by step instead: `faustParts` (the two Faust modules), `pluginModule` (the merge), `measureTail` and `withTail`.
Playing a plugin — the tail measurement, the tests — goes through
[webclap-host](https://github.com/crafics/webclap-host), a host for any WCLAP and a package of its own (this one
depends on it, never the other way).

## Presets

A control's Faust address starts with the patch's name, always — `declare name`, else the name the build is given (a
file's), blanks as `_`: `/Wander_Ring/space/size`, in its voice and its effect alike. (libfaust names a program's top
only when it is not one group already; `faustParts` puts a part that lies in one group of its own into a group of the
name — `namedSource`. Since 2.0.0; its CLAP ids are of the path without the name, they stayed. Since 2.0.1 that group
says so, `[fw:name]` — in the JSON its meta, in no address: a page draws it as what it holds, the patch as that one
group, as Faust drew it before.)

A patch's presets lie beside it, `<patch>.presets.json` — values in the control's units, by its Faust address; what a
preset does not name stands at its start:

```json
{ "format": "presets", "presets": [
  { "name": "Init", "values": {} },
  { "name": "Wobble Bass", "values": { "/Wavetable/filter/cutoff": 600, "/Wavetable/macros/wobble": 0.8 } }
] }
```

One preset may say `"start": true`: a new instance stands on it — its values are the controls' defaults in the
plugin (CLAP's `default_value`), so a host's reset returns to it and Play sounds before anything is loaded. A preset
that sets few controls starts the rest at their own defaults, as Faust declares them.

`parsePresets(text)` reads one (`presetsFileOf(patch)` names it, `presetsText` writes one), `compilePlugin` /
`pluginModule` take them as `presets` (a preset naming a control the patch has not is refused), and `presetValue` is
the one rule of what a preset sets a control to — a host that loads presets from the file sets what the plugin sets.
`examples/wavetable.presets.json` has four.

## A page for your plugin

A plugin's interface is a web page — any page: its files go into the package (`pluginPackage`'s `page`), an
`index.html` and beside it what the page needs to reach the plugin:

- `plugin.json` — what the plugin is: its controls (their CLAP id, path, Faust address, groups, label, widget, range, step, unit,
  `[scale:log]`, `[style:…]` and a menu's named values) and its bargraphs (path, label, Faust address, range);
- `@faustwave/faustwasm-webclap/gui` — one small module without dependencies that talks to the plugin, bundled into
  the page (a host loads the page from the plugin: no npm names, nothing from outside).

```js
import { connect } from '@faustwave/faustwasm-webclap/gui';

const plugin = await connect();
plugin.description.params; // every control of the patch
plugin.onState((state) => {
  state.values.get(id); // each param's value, by its id
  state.bargraphs; // each bargraph's value
  state.playing, state.tempo, state.beat; // the host's transport
});
plugin.onSound(({ levels, wave }) => {}); // a threaded plugin's output: its peaks left and right, its newest 2048 samples (never called by another)
plugin.begin('filter/cutoff'); // a hand takes a control (by its description, id, path or label) …
plugin.set('filter/cutoff', 1200);
plugin.end('filter/cutoff'); // … and lets go: the host records automation between the two
plugin.loadPreset(1); // one of its own presets, by its number — as clap.preset-load loads it (a host that never asks for them too)
plugin.note(60, 0.8); // a key on the page struck: an instrument plays it at its next block, through the voices the host's notes take …
plugin.release(60);   // … and lets it go (CLAP leaves a GUI's notes to the plugin; they are not told the host)
```

The plugin tells its page the host's own name (`plugin.host`), so the page can look at home where it is shown.
The page's address is a `file:` URI under the bundle's path the host gave at init, as `clap.webview/3` asks; the
messages themselves are described at `webview_receive` and `tell_page` in `adapter/src/page.rs`, and in `scope.rs`. A page that draws
with canvas, WebGL or a framework is as welcome as one of sliders.

## In the browser

Both halves run in a browser. A plugin made here plays in a WebCLAP host on the web (tried in openDAW). And the
library needs no server: with faustwasm on the page, a patch is compiled, made a plugin, played and offered as a
`.wclap.tar.gz` right there — it has no dependencies and uses nothing of Node. That is what
[faustwave.io/webclap](https://faustwave.io/webclap) does.

`import { examples, examplePresets } from '@faustwave/faustwasm-webclap/examples'` gives them by file name, and
`import { notices } from '@faustwave/faustwasm-webclap/notices'` the adapter's third-party notices a plugin carries.
`examples/*.dsp` are patches to start from — a synth, a plucked string, an echo, a tremolo with a bargraph, a step sequencer, a gate on
the host's clock, and a wavetable synth (two oscillators through eight wavetables made at start, a morphing filter, an
LFO, two macros, 29 params — and four presets); the tests build each (with its presets), check it as clap-validator does and play it (test/examples.test.ts).

## Building

```
npm install
npm run build     # the adapter (cargo, targets wasm32-unknown-unknown, wasm32-wasip1-threads) and the library → dist/
npm test          # against faustwasm, sample for sample
```

Rust with `rustup target add wasm32-unknown-unknown wasm32-wasip1-threads`; Node 22 or later.

## Licence

MIT — the tool, and so the adapter inside every plugin made with it. The crates the adapter is built from keep theirs:
the build writes their notices to `dist/THIRD-PARTY-NOTICES.md` — put it into every plugin's package beside the
module (`pluginPackage`'s `page` files take it). The patch's own licence is yours: `pluginPackage`'s `license`.
