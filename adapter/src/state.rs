// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The plugin's state.
#![allow(unused_imports)]

use crate::*;

/** A voice's note: playing a key (>= 0), free, released, or stolen (its old note fading out, its next note waiting). */
pub(crate) const FREE: i32 = -1;
pub(crate) const RELEASE: i32 = -2;
pub(crate) const LEGATO: i32 = -3;
#[derive(Clone, Copy)]
pub(crate) struct Voice {
    pub(crate) dsp: u32,
    pub(crate) cur: i32,
    pub(crate) next_key: i32,
    pub(crate) next_vel: f64,
    pub(crate) date: u32,
    pub(crate) level: f64,
    pub(crate) stolen: bool,
    /** Taken over while it sounded: its old note fades out, then its new one in (sound.rs render_stolen); `fade` the
     *  frames of the two fades done (0..2 × fade_frames). */
    pub(crate) stealing: bool,
    pub(crate) fade: u32,
    /** The MIDI channel its note came on (0..15) — what CC 120/123 let go. */
    pub(crate) chan: i32,
}
pub(crate) const SILENT: Voice = Voice { dsp: 0, cur: FREE, next_key: -1, next_vel: 0.0, date: 0, level: 0.0, stolen: false, stealing: false, fade: 0, chan: 0 };
/** What the page did, for the host to hear at the next process or flush: a value (5), a gesture's begin (7) or end (8). */
#[derive(Clone, Copy)]
pub(crate) struct Pending {
    pub(crate) kind: u16,
    pub(crate) index: usize,
    pub(crate) value: f64,
}
pub(crate) const MAX_PENDING: usize = 64;
/** A note the page played (a key on screen tapped, let go) — played at the top of the next process, before the host's
 *  events of that block, through the voices the host's notes take (CLAP leaves a GUI's notes to the plugin: params.h,
 *  "keeping its audio processor and its GUI in sync"; Surge XT's on-screen keyboard does so). Not told the host. */
#[derive(Clone, Copy)]
pub(crate) struct PageNote {
    pub(crate) key: i32,
    pub(crate) velocity: f64,
    pub(crate) on: bool,
}
pub(crate) const MAX_PAGE_NOTES: usize = 32;
/** The MIDI clock the host's transport gives the patch: whether a control listens to it, the samples until its next tick,
 *  and what the last tick left the controls at. */
/** An instrument's "effect" module runs once over the block, after the voices: what changes its controls while the
 *  voices play (an event, the transport's sync) waits here with its sample, and the effect is cut there — each change
 *  on its sample, as a voice's. Unchanged, the effect plays as in one piece (Faust computes on, sample by sample). */
/// As many as a block may bring (the host of this package takes at most 1024 events a block, host.ts EVENTS): at 256,
/// the 257th change of one block went to the effect at once — on the wrong sample, and nothing said it. A host that
/// sends more than this in one block still gets that: the change at once rather than lost.
pub(crate) const EFFECT_QUEUE: usize = 1024;
/** The voices are being played (the effect's changes wait), and the sample they have reached. */

/** `n` zeroed `T`s on the heap, the instance's for its life (`free` takes them back: never a 0-byte block — one
 *  element at least is taken, `n` shown); None when the memory has no room. */
pub(crate) unsafe fn zeroed<T>(n: usize) -> Option<&'static mut [T]> {
    let p = malloc(n.max(1) * core::mem::size_of::<T>()) as *mut T;
    if p.is_null() {
        return None;
    }
    // (volatile: malloc and a fill become a call of calloc, which this module has not)
    let bytes = p.cast::<u8>();
    let mut i = 0;
    while i < n.max(1) * core::mem::size_of::<T>() {
        ptr::write_volatile(bytes.add(i), 0);
        i += 1;
    }
    Some(core::slice::from_raw_parts_mut(p, n))
}
/** One plugin instance — everything that is its own (a DAW makes several of one module: the wclap-bridge keeps one
 *  instance of the module and asks its factory for each). Its clap_plugin first: the pointer a host holds is the
 *  instance's (plugin_data points here too). What is the module's (the config, the descriptor, the samples) stays global. */
#[repr(C)]
pub(crate) struct Inst {
    #[cfg(not(feature = "threads"))]
    pub(crate) plugin: clap_plugin,
    #[cfg(not(feature = "threads"))]
    pub(crate) host: *const clap_host,
    /** The threaded build: what a host's plugin pointer points to, and what both threads touch (two_threads.rs) - the
     *  fields below that are not in it are there. */
    #[cfg(feature = "threads")]
    pub(crate) handle: *mut c_void,
    #[cfg(feature = "threads")]
    pub(crate) shared: &'static Shared,
    /** The page's releases that found its queue full, taken and not yet played, how many of each key. */
    #[cfg(feature = "threads")]
    pub(crate) page_due: [u32; 128],
    /** The frames the output is still kept for the page (scope.rs). */
    #[cfg(feature = "threads")]
    pub(crate) listens: f64,
    pub(crate) voices: [Voice; MAX_VOICES],
    pub(crate) effect: u32,
    /** Each param's value (as many as the patch has: `params()`, on the heap — `zeroed`). */
    pub(crate) values: Values,
    /** The host's modulation of each control (CLAP_EVENT_PARAM_MOD: an offset to its value, 0 without) — the patch
     *  plays the value and this, the value itself stays what the host and a state know. */
    pub(crate) mods: Values,
    pub(crate) date: u32,
    pub(crate) max_frames: usize,
    pub(crate) in_: [u32; MAX_CH], // the host's input (an effect), as doubles
    pub(crate) temp: [u32; MAX_CH], // one voice's block
    pub(crate) mix: [u32; MAX_CH], // the voices summed (an effect: its output) — the "effect" module's input
    pub(crate) out: [u32; MAX_CH], // the "effect" module's output
    pub(crate) in_ptrs: [u32; MAX_CH],
    pub(crate) temp_ptrs: [u32; MAX_CH],
    pub(crate) mix_ptrs: [u32; MAX_CH],
    pub(crate) out_ptrs: [u32; MAX_CH],
    pub(crate) playing: bool,
    pub(crate) sample_rate: f64,
    /** What the page did, for the host to hear at the next process or flush. */
    #[cfg(not(feature = "threads"))]
    pub(crate) pending: [Pending; MAX_PENDING],
    /** The controls MIDI moved in this block (a ctrl, the pitch wheel, a key): told the host at its end (moved_told). */
    pub(crate) moved: &'static mut [u64],
    #[cfg(not(feature = "threads"))]
    pub(crate) pending_n: usize,
    /** The page's notes, for the next process (page_notes, play_page_notes). */
    #[cfg(not(feature = "threads"))]
    pub(crate) page_notes: [PageNote; MAX_PAGE_NOTES],
    #[cfg(not(feature = "threads"))]
    pub(crate) page_notes_n: usize,
    /** The keys the page holds (struck, not yet let go), and the releases that came with the queue full — a bit a key
     *  (two u64 each): a release is never lost, so no note the page struck hangs. */
    #[cfg(not(feature = "threads"))]
    pub(crate) page_held: [u64; 2],
    #[cfg(not(feature = "threads"))]
    pub(crate) page_offs: [u64; 2],
    /** The MIDI clock the host's transport gives the patch: whether a control listens to it, the samples until its next
     *  tick, and what the last tick left the controls at. */
    pub(crate) has_clock: bool,
    pub(crate) clock_wait: f64,
    pub(crate) clock_state: bool,
    /** An instrument's effect: its changes while the voices play, each with its sample (see EFFECT_QUEUE). */
    pub(crate) effect_changes: [(usize, i32, f64); EFFECT_QUEUE],
    pub(crate) effect_changes_n: usize,
    /** The voices are being played (the effect's changes wait), and the sample they have reached. */
    pub(crate) in_voices: bool,
    pub(crate) voices_at: usize,
    pub(crate) transport_bpm: f64,
    pub(crate) transport_beat: f64,
    /** The song position (`[midi:songpos]`): whether a control listens; the samples played since activate, the first
     *  of this block; where and at which beat the host's transport last said where it is. */
    pub(crate) has_songpos: bool,
    pub(crate) samples: f64,
    pub(crate) pos_at: f64,
    pub(crate) pos_beat: f64,
    pub(crate) pos_known: bool,
    /** The place of the next tick of the clock, in ticks (24 a quarter, whole: exact) — `[midi:songpos]` becomes it ÷ 6
     *  at that tick. */
    pub(crate) next_tick: f64,
    #[cfg(not(feature = "threads"))]
    pub(crate) told: &'static mut [u8],
    /** Whether it may tell the host to stop calling it (CLAP_PROCESS_SLEEP), set at init (see `may_sleep`), and the
     *  samples it has been quiet for: no input, no voice sounding. */
    pub(crate) sleeps: bool,
    pub(crate) quiet_for: f64,
    /** Its page's size now (clap.gui set_size, or a resize the host took); 0: the size it was built with. */
    #[cfg(not(feature = "threads"))]
    pub(crate) gui_w: u32,
    #[cfg(not(feature = "threads"))]
    pub(crate) gui_h: u32,
    /** Whether the bargraphs' control changes have gone out once (send_notes): the first block sends each, as MidiUI's
     *  first reflectZone does (its cache starts at a value no zone holds, GUI.h) — an instrument after it then knows them
     *  all, a value equal to the bargraph's default too. */
    pub(crate) ctrls_sent: bool,
}
/** The instance a host's plugin pointer is - the audio side's (a main-thread call that may come while it processes
 *  takes `front`). */
pub(crate) unsafe fn inst<'a>(p: *const clap_plugin) -> &'a mut Inst {
    &mut *inst_at(p)
}

pub(crate) static FEATURE_INSTRUMENT: &[u8] = b"instrument\0";
pub(crate) static FEATURE_SYNTH: &[u8] = b"synthesizer\0";
pub(crate) static FEATURE_EFFECT: &[u8] = b"audio-effect\0";
pub(crate) static FEATURE_ANALYZER: &[u8] = b"analyzer\0";
pub(crate) static FEATURE_NOTE_EFFECT: &[u8] = b"note-effect\0";
pub(crate) static mut FEATURES: [*const c_char; 4] = [ptr::null(), ptr::null(), ptr::null(), ptr::null()];
pub(crate) static EMPTY: &[u8] = b"\0";
pub(crate) static STEREO: &[u8] = b"stereo\0";
pub(crate) static MONO: &[u8] = b"mono\0";

pub(crate) static mut DESCRIPTOR: clap_plugin_descriptor = clap_plugin_descriptor {
    clap_version: VERSION,
    id: ptr::null(),
    name: ptr::null(),
    vendor: ptr::null(),
    url: ptr::null(),
    manual_url: ptr::null(),
    support_url: ptr::null(),
    version: ptr::null(),
    description: ptr::null(),
    features: ptr::null(),
};
/** Each instance's functions (its desc set as the factory makes it). */
pub(crate) const PLUGIN_FNS: clap_plugin = clap_plugin {
    desc: ptr::null(),
    plugin_data: ptr::null_mut(),
    init: plugin_init,
    destroy: plugin_destroy,
    activate: plugin_activate,
    deactivate: plugin_nothing,
    start_processing: plugin_true,
    stop_processing: plugin_nothing,
    reset: plugin_reset,
    process: plugin_process,
    get_extension: plugin_get_extension,
    on_main_thread: plugin_nothing,
};

pub(crate) unsafe fn streq(a: *const c_char, b: &[u8]) -> bool {
    if a.is_null() {
        return false;
    }
    let mut i = 0;
    while i < b.len() {
        if *a.add(i) as u8 != b[i] {
            return false;
        }
        i += 1;
    }
    true
}
pub(crate) unsafe fn copy_text(to: *mut c_char, cap: usize, from: *const u8, len: usize) {
    let mut i = 0;
    while i + 1 < cap && i < len {
        let c = ptr::read_volatile(from.add(i));
        if c == 0 {
            break;
        }
        *to.add(i) = c as c_char;
        i += 1;
    }
    *to.add(i) = 0;
}

pub(crate) unsafe fn set_all(s: &mut Inst, index: u32, value: f64) {
    if index == NONE {
        return;
    }
    let mut v = 0;
    while v < voices() {
        voice_set(s.voices[v].dsp, index as i32, value);
        v += 1;
    }
}
pub(crate) unsafe fn is_output(i: usize) -> bool {
    cfg_u32(param(i) + 88) & PARAM_OUTPUT != 0
}
pub(crate) unsafe fn apply(s: &mut Inst, id: usize, value: f64) {
    // (an output is the patch's to tell: a host, the page, a state or a controller sets none)
    if is_output(id) {
        return;
    }
    s.values.set(id, value);
    play(s, id);
}
/** The host's modulation of a control (CLAP_EVENT_PARAM_MOD): the patch plays its value and this amount — of one it
 *  was told takes it (params_info: none whose values have names). */
pub(crate) unsafe fn modulate(s: &mut Inst, id: usize, amount: f64) {
    if is_output(id) || cfg_u32(param(id) + 88) & PARAM_NAMED != 0 {
        return;
    }
    s.mods.set(id, amount);
    play(s, id);
}
/** What the patch plays of a control: its value and the host's modulation of it, held to its range — a stepped one (a
 *  button, a checkbox, a step of 1) to its whole numbers. */
unsafe fn play(s: &mut Inst, id: usize) {
    let at = param(id);
    let (lo, hi) = (cfg_f64(at + 8), cfg_f64(at + 16));
    let value = if s.mods.get(id) == 0.0 {
        s.values.get(id)
    } else {
        let v = (s.values.get(id) + s.mods.get(id)).max(lo).min(hi);
        if cfg_u32(at + 88) & 1 != 0 { libm::round(v) } else { v }
    };
    if cfg_u32(at) == 0 {
        set_all(s, cfg_u32(at + 4), value);
    } else if s.in_voices && s.effect_changes_n < EFFECT_QUEUE {
        s.effect_changes[s.effect_changes_n] = (s.voices_at, cfg_u32(at + 4) as i32, value);
        s.effect_changes_n += 1;
    } else {
        effect_set(s.effect, cfg_u32(at + 4) as i32, value);
    }
}
