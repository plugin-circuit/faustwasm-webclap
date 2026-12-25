// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! Samples: faustwasm's soundfiles, made from the segment the build carried (faustwasm-webclap samples.ts).
#![allow(unused_imports)]

use crate::*;

pub(crate) const MAX_SOUNDFILES: usize = 16;
/** faustwasm's Soundfile.MAX_SOUNDFILE_PARTS, and what it gives a part it has no file for. */
pub(crate) const SF_PARTS: usize = 256;
pub(crate) const SF_EMPTY_FRAMES: usize = 1024;
pub(crate) const SF_EMPTY_RATE: i64 = 44100;
/** Each soundfile: its zone in its module's DSP, its structure, and whether that module is the effect (else the voices'). */
pub(crate) static mut SOUNDFILES: [(u32, u32, bool); MAX_SOUNDFILES] = [(0, 0, false); MAX_SOUNDFILES];
/** A soundfile's entry in the segment, in bytes (faustwasm-webclap samples.ts). */
const ENTRY: usize = 20;
pub(crate) static mut N_SOUNDFILES: usize = 0;
/** The soundfiles are the module's (read only): made by the first instance, every voice of every instance points at them. */
pub(crate) static mut SOUNDFILES_MADE: bool = false;

pub(crate) unsafe fn rd(at: usize) -> u32 {
    ptr::read_unaligned(at as *const u32)
}
/** The samples' segment: where it begins and where it ends (0, 0 without). */
pub(crate) unsafe fn samples_span() -> (usize, usize) {
    let at = cfg_u32(308) as usize;
    (at, at + cfg_u32(312) as usize)
}
/** faustwasm's Soundfile for each soundfile of the segment (lengths, rates and offsets as wide as a sample - i64 with
 *  -double, i32 else -, the samples S): one
 *  buffer a channel holding the parts one after another, then the parts it has no file for (1024 silent frames each). */
pub(crate) unsafe fn make_soundfiles() -> bool {
    let (base, end) = samples_span();
    if end == base || SOUNDFILES_MADE {
        return true;
    }
    let n = (rd(base) as usize).min(MAX_SOUNDFILES);
    let mut k = 0;
    while k < n {
        let e = base + 4 + k * ENTRY;
        let parts = (rd(e + 4) as usize).min(SF_PARTS);
        let chans = (rd(e + 8) as usize).max(1);
        let table = base + rd(e + 12) as usize;
        let mut total = (SF_PARTS - parts) * SF_EMPTY_FRAMES;
        let mut p = 0;
        while p < parts {
            total += rd(table + p * 16) as usize;
            p += 1;
        }
        let head = malloc(28) as usize;
        let lengths = malloc(SF_PARTS * SB) as usize;
        let rates = malloc(SF_PARTS * SB) as usize;
        let offsets = malloc(SF_PARTS * SB) as usize;
        let buffers = malloc(chans * 4) as usize;
        if head == 0 || lengths == 0 || rates == 0 || offsets == 0 || buffers == 0 {
            return false;
        }
        let mut c = 0;
        while c < chans {
            let Some(bytes) = total.checked_mul(SB) else { return false };
            let b = malloc(bytes) as usize;
            if b == 0 {
                return false;
            }
            ptr::write_unaligned((buffers + c * 4) as *mut u32, b as u32);
            c += 1;
        }
        // (24: faustwasm's flag of a double soundfile)
        for (off, v) in [(0, buffers), (4, lengths), (8, rates), (12, offsets), (16, chans), (20, parts), (24, (SB == 8) as usize)] {
            ptr::write_unaligned((head + off) as *mut u32, v as u32);
        }
        let mut offset = 0usize;
        let mut p = 0;
        while p < SF_PARTS {
            let (frames, rate) = if p < parts {
                let t = table + p * 16;
                let (frames, from) = (rd(t) as usize, base + rd(t + 12) as usize);
                let mut c = 0;
                while c < (rd(t + 8) as usize).min(chans) {
                    let to = rd(buffers + c * 4) as usize + offset * SB;
                    let mut i = 0;
                    while i < frames {
                        let x = ptr::read_unaligned((from + (c * frames + i) * 4) as *const f32);
                        ptr::write_unaligned((to + i * SB) as *mut S, x as S);
                        i += 1;
                    }
                    c += 1;
                }
                (frames, rd(t + 4) as I)
            } else {
                (SF_EMPTY_FRAMES, SF_EMPTY_RATE as I)
            };
            ptr::write_unaligned((lengths + p * SB) as *mut I, frames as I);
            ptr::write_unaligned((rates + p * SB) as *mut I, rate);
            ptr::write_unaligned((offsets + p * SB) as *mut I, offset as I);
            offset += frames;
            p += 1;
        }
        SOUNDFILES[k] = (rd(e), head as u32, rd(e + 16) == 1);
        k += 1;
    }
    N_SOUNDFILES = n;
    SOUNDFILES_MADE = true;
    true
}

/** The soundfiles of one module — the voices' or the effect's — written into a DSP of it at their zones. */
unsafe fn give_soundfiles(dsp: u32, effect: bool) {
    let mut k = 0;
    while k < N_SOUNDFILES {
        let (zone, head, of_effect) = SOUNDFILES[k];
        if of_effect == effect {
            ptr::write_unaligned((dsp + zone) as *mut u32, head);
        }
        k += 1;
    }
}

pub(crate) unsafe fn start(s: &mut Inst, sample_rate: i32, fresh: bool) {
    s.quiet_for = 0.0;
    #[cfg(feature = "threads")]
    s.shared.scope.begin(s.sample_rate);
    let mut v = 0;
    while v < voices() {
        voice_init(s.voices[v].dsp, sample_rate);
        let dsp = s.voices[v].dsp;
        s.voices[v] = Voice { dsp, ..SILENT };
        // (its soundfiles after its init, as faustwasm gives them — all voices the same)
        give_soundfiles(dsp, false);
        v += 1;
    }
    effect_init(s.effect, sample_rate);
    // (an instrument's effect its own, after its init — faustwasm gives the voices alone, the effect's zone stayed empty)
    give_soundfiles(s.effect, true);
    let mut i = 0;
    while i < params() {
        // (a bargraph is the patch's: fresh, it stands at its low end — an instrument's own key there at velocity 0, so
        // the first value its sequencer gives it strikes)
        if fresh && is_output(i) {
            s.values.set(i, cfg_f64(param(i) + 8));
        }
        apply(s, i, if fresh { default_of(i) } else { s.values.get(i) });
        i += 1;
    }
}

pub(crate) unsafe extern "C" fn plugin_init(p: *const clap_plugin) -> bool {
    let s = inst(p);
    let size = cfg_u32(12) as usize;
    let mut v = 0;
    while v < voices() {
        s.voices[v].dsp = malloc(size) as u32;
        if s.voices[v].dsp == 0 {
            say(front(p), LOG_ERROR, b"faustwasm-webclap: init: no memory for a voice (the module's memory maximum is reached)\0");
            return false;
        }
        v += 1;
    }
    s.effect = malloc(cfg_u32(16) as usize) as u32;
    if s.effect == 0 {
        say(front(p), LOG_ERROR, b"faustwasm-webclap: init: no memory for the effect (the module's memory maximum is reached)\0");
        return false;
    }
    if !make_soundfiles() {
        say(front(p), LOG_ERROR, b"faustwasm-webclap: init: no memory for the samples (the module's memory maximum is reached)\0");
        return false;
    }
    s.has_clock = sync_controls(s, SYNC_CLOCK, None);
    s.has_songpos = sync_controls(s, SYNC_SONGPOS, None);
    s.sleeps = may_sleep(s);
    start(s, 48000, true);
    true
}
pub(crate) unsafe extern "C" fn plugin_activate(p: *const clap_plugin, sample_rate: f64, _min: u32, max: u32) -> bool {
    let s = inst(p);
    take_load(s);
    s.sample_rate = sample_rate;
    if max as usize > s.max_frames {
        s.max_frames = max as usize;
        let mut c = 0;
        while c < MAX_CH {
            // (the smaller ones it had go back)
            for b in [s.in_[c], s.temp[c], s.mix[c], s.out[c]] {
                free(b as *mut c_void);
            }
            s.in_[c] = malloc(SB * s.max_frames) as u32;
            s.temp[c] = malloc(SB * s.max_frames) as u32;
            s.mix[c] = malloc(SB * s.max_frames) as u32;
            s.out[c] = malloc(SB * s.max_frames) as u32;
            if s.in_[c] == 0 || s.temp[c] == 0 || s.mix[c] == 0 || s.out[c] == 0 {
                // (the memory's maximum reached: a later activate makes them again)
                s.max_frames = 0;
                say(front(p), LOG_ERROR, b"faustwasm-webclap: activate: no memory for the audio buffers (the module's memory maximum is reached; fewer frames may fit)\0");
                return false;
            }
            c += 1;
        }
    }
    start(s, sample_rate as i32, false);
    true
}
pub(crate) unsafe extern "C" fn plugin_nothing(_p: *const clap_plugin) {}
/** The instance gone: what it took goes back — its voices, its effect, its buffers, itself (the soundfiles are the
 *  module's). */
pub(crate) unsafe extern "C" fn plugin_destroy(p: *const clap_plugin) {
    let s = inst(p);
    let mut v = 0;
    while v < MAX_VOICES {
        free(s.voices[v].dsp as *mut c_void);
        v += 1;
    }
    free(s.effect as *mut c_void);
    let mut c = 0;
    while c < MAX_CH {
        for b in [s.in_[c], s.temp[c], s.mix[c], s.out[c]] {
            free(b as *mut c_void);
        }
        c += 1;
    }
    for a in [s.values.memory(), s.mods.memory(), s.moved.as_mut_ptr().cast()] {
        free(a);
    }
    free_inst(p);
}
pub(crate) unsafe extern "C" fn plugin_true(_p: *const clap_plugin) -> bool {
    true
}
/** clap plugin.h: "Clears all buffers, performs a full reset of the processing state (filters, oscillators, envelopes,
 *  lfo, ...) and kills all voices. The parameter's value remain unchanged." — the voices and the effect initialised again
 *  (Faust's init: its delays, counters and soundfile reads from the start), the params at their values, and what this
 *  adapter keeps of the transport as a new instance has it: not playing, no song position, no clock — so the next play
 *  is a start again (`[midi:start]`, fwsync's reset). It only let the voices go, and a host that stopped calling process
 *  while its transport stopped (a plugin kept between plays) got one that still thought it played: no start, every
 *  counter where it was (26.11.). */
pub(crate) unsafe extern "C" fn plugin_reset(p: *const clap_plugin) {
    let s = inst(p);
    take_load(s);
    // (the controls the transport plays are this adapter's, not the host's: back where a new instance has them — and a
    // `[midi:key N]` held: in a patch without voices that control is the voice, and a reset kills the voices; no
    // note-off follows a reset to let it go. `[midi:keyon]`/`[midi:keyoff]` hold a velocity, not a sounding key.)
    // (an instrument's own notes, its bargraphs': its voices are gone — a key still on is struck again: its last value
    // back at the bargraph's low end, MIDI 0. A note effect's were sent: sent again they would be twice)
    for &i in index().outs {
        if instrument() && sent_key(i as usize).is_some() {
            s.values.set(i as usize, cfg_f64(param(i as usize) + 8));
        }
    }
    let mut i = 0;
    while i < params() {
        let flags = heard_flags(i);
        let held_key = (flags >> 24) & 3 == KEY && (flags >> 8) & 0xFF != 0;
        if flags & (SYNC_START | SYNC_STOP | SYNC_CLOCK | SYNC_SONGPOS) != 0 || held_key {
            s.values.set(i, cfg_f64(param(i) + 24));
        }
        i += 1;
    }
    start(s, s.sample_rate as i32, false);
    s.playing = false;
    s.clock_wait = 0.0;
    s.clock_state = false;
    s.effect_changes_n = 0;
    forget_page_notes(s);
    s.in_voices = false;
    s.voices_at = 0;
    s.samples = 0.0;
    s.pos_at = 0.0;
    s.pos_beat = 0.0;
    s.pos_known = false;
    s.next_tick = 0.0;
    s.moved.fill(0);
    share_transport(s);
}
