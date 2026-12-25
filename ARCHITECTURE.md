# faustwasm-webclap — architecture

Status: **the target** of the refactor (P2), beside what is there today. What is wrong today against the standards is
measured by this package's tests (T1–T5, the known red pinned in each); the decisions still open are listed at the end.

## What it is

A **Faust architecture for WCLAP** with its toolchain: a Faust patch becomes a WCLAP — one WebAssembly module that
exports the CLAP API — and a bundle around it. Faust calls the code between a DSP and a platform an *architecture*
(`faust2clap` is one, through C++); this one is made of WebAssembly and runs wherever faustwasm runs, with no
toolchain to install.

It does not host plugins. Playing one — its tail measured at build time, the tests — goes through
[webclap-host](https://github.com/crafics/webclap-host): **faustwasm-webclap depends on webclap-host, never the other
way.** (Today the host still lives here, `src/host.ts`; it moves out in the refactor.)

## The standards it follows

| What | Standard |
|---|---|
| the plugin | CLAP headers (`plugin.h`, `plugin-factory.h`, `ext/*.h`) |
| the module and bundle | the WebCLAP README, "Technical description": `clap_entry`, one exported table, `malloc`, memory; a bundle is a directory with `module.wasm`, as `.tar.gz` "expanding into the bundle directory" |
| what a patch says of itself | Faust's metadata: `declare name/author/version/license/description`, `declare options "[nvoices:N][midi:on]…"`, the widget metadata (`[unit:]`, `[scale:log]`, `[style:menu{…}]`, `[midi:ctrl N]`, `[midichannel:N]`, `[hidden:1]` …) |
| the patch's code | faustwasm (libfaust as WebAssembly): the compiler, its arguments, its poly DSP |
| a page | `clap.gui` with `CLAP_WINDOW_API_WEBVIEW` and the draft `clap.webview/3` |

What none of them says is this package's own, and kept small: the config block (how the adapter learns the patch),
the state's bytes (CLAP leaves them to the plugin), the page's messages (webview leaves them to the plugin).

## The pipeline

```
 .dsp ─► compile.ts   faustwasm: the patch's two Faust modules — an effect, or an instrument's voice and its effect
                      (imported memory), as faustwasm's createPolyDSPFactory makes them
      ─► plugin.ts    what the adapter must know (controls, ranges, menus, MIDI, voices, soundfiles) written into the
                      adapter's config block; the description a page reads (plugin.json)
      ─► merge.ts     a small static linker (leb.ts): adapter + faust + effect → one module without imports
      ─► samples.ts   soundfiles decoded into the module (a web host has no file system to read them from)
      ─► tail.ts      the tail, measured by playing the built plugin (through the host)
      ─► bundle.ts    the bundle: module.wasm, LICENSE, notices, the page; and its .tar.gz
         build.ts     all of it in one call (compile.ts compilePlugin: from the patch's source)
```

**The adapter** (`adapter/`, Rust, `no_std`) is the plugin: `clap_entry`, the factory, the extensions, the voices,
the maths the Faust modules import. It reads the config block at `init`. Built once, shipped with the package — no
Rust is needed to make a plugin. Its modules (`adapter/src/`), one each:

| Module | What |
|---|---|
| `lib.rs` | the crate: `no_std`, the panic handler, the modules |
| `faust.rs`, `maths.rs` | the two Faust modules it calls; the maths they import from it |
| `config.rs` | the config block: what the build wrote of the patch, read where it lies |
| `alloc.rs` | `malloc` / `free` (the Faust modules' memory and the plugin's); wasi-libc's in the threaded build |
| `clap.rs` | CLAP's C ABI, the part used (structs as the headers declare them) |
| `state.rs` | one instance (`Inst`): its voices, values, buffers, what the page did |
| `one_thread.rs`, `two_threads.rs` | what the main thread's calls and the audio thread's both touch: plain fields, or (the cargo feature `threads`) atomics, queues and the thread exports |
| `scope.rs` | the output's levels and waveform for the page (the threaded build) |
| `samples.rs`, `notes.rs`, `midi.rs`, `sound.rs`, `transport.rs` | soundfiles; voices (faustwasm's poly-dsp); MIDI onto controls; process; the host's transport onto the sync controls |
| `ports.rs`, `params.rs`, `save.rs`, `info.rs`, `remote_controls.rs` | the extensions: audio and note ports (a note effect's output: `midi.rs` send_notes); params; state; latency, tail, voice-info, note-name; remote controls |
| `gui.rs`, `page.rs` | the page: clap.gui (webview, resizable) and clap.webview/3; what the page is told and asks |
| `presets.rs` | preset discovery and preset-load |
| `entry.rs` | the factory and `clap_entry` |

**Threaded** (`two_threads.rs`; `compilePlugin`'s `threads`): two instances of the module over one shared memory, the audio
side on its own.

- *Who owns what.* `Inst` (the voices, the Faust modules' memory, the clock) is the audio side's; `Front` (the host, the
  page's size, what the page is told) the main side's. Both touch only atomics; the audio side waits for nothing,
  allocates nothing, calls no libc.
- *Main to audio.* A state or a preset is written into one of two buffers and taken whole at the next block's (or flush's) start;
  the main side reads and saves its values from the moment it is loaded. What the page did and its notes are a queue each
  of one writer and one reader; a release that finds it full is counted, by its key.
- *Audio to main.* Every param's value (a bargraph's too), its modulation and the transport, an atomic each; while a page asks,
  the output's last samples in a ring of atomics and its peaks (`scope.rs`).
- *The data once.* wasm-ld makes the adapter's data passive, copied by a start function behind an atomic flag; `samples.ts` adds
  the tables and the samples the same way. The Faust modules have no data and may have no mutable global (`merge.ts`).
- *The tail* is measured on the single-threaded build of the same patch.

Checked as one: the package's tests, among them the native clap-validator (`test/native.test.ts`, T2).

**The GUI side** (`gui.ts`, `scale.ts`) is a library for a plugin's GUI: `connect()`, the controls by their
description, gestures, notes struck on the page. It speaks the page messages the adapter defines.

## Extending it

- **A CLAP extension** — the adapter answers one more id in `get_extension`, with the struct its header declares.
  Standard ids only; a draft one by its versioned id.
- **A Faust metadata** — `plugin.ts` reads it into the config block, the adapter turns it into what CLAP has for it.
  Where Faust has no word for a thing, the word is proposed to Faust (upstream), not invented here.

## Tests

| | What |
|---|---|
| T0 | the plugins of the starting point (`5de043b`) as reference: the same input through old and new, the same output — a change of sound only when named |
| T1 | the lifecycle by clap-helpers' rules on every way this package plays a plugin (`test/lifecycle.ts`) |
| T2 | each kind of patch through the native clap-validator and the wclap-bridge (`npm run validate`, `test/native.test.ts`) |
| T3 | the carried-over validator tests (webclap-host's `validate`) say what the native one says |
| T4 | the plugins in other hosts: the wclap-bridge (native), WebCLAP's browser-test-host, openDAW |
| T5 | (webclap-host's) WCLAPs of other toolchains through the host |
| T6 | the same patch, sample for sample, as faustwasm plays it — but a stolen voice: its own fades, tested on their own |

## Decisions (P2, taken 26.11.)

1. **Precision**: single by default, as Faust's; `-double` Faust's own argument (E1 — done: two adapter builds, a patch
   merged only with its precision's; float as faustwasm's float build, sample for sample; the float maths in double and
   rounded, as faustwasm's JavaScript ones).
2. **Bargraphs**: told the page over `clap.webview` only, no CLAP params (E2 — done: the native validator passes
   every example, the page works in WebCLAP's browser-test-host).
3. **The plugin id**: required, a reverse URI of its maker (E3 — done).
4. **The memory**: no maximum declared for the module's own memory (E4 — done).
5. **The archive**: the bundle's files at its top (E5 — done).
