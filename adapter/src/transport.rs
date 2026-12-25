// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The transport: Faust's MIDI sync controls, played by the host's transport (faust/gui/MidiUI.h).
#![allow(unused_imports)]

use crate::*;

// `[midi:start]` is 1 when the transport begins, `[midi:stop]` 0 when it ends (one checkbox often carries both), and
// `[midi:clock]` toggles on every tick of a MIDI clock — 24 a quarter note at the host's tempo, the first as it begins.
pub(crate) const SYNC_START: u32 = 1 << 2;
pub(crate) const SYNC_STOP: u32 = 1 << 3;
pub(crate) const SYNC_CLOCK: u32 = 1 << 4;
/** `[midi:songpos]`: the song position, in sixteenths — the place of the clock's last tick (MIDI's Song Position Pointer
 *  sets it, each tick adds a sixth: what a MIDI receiver counts itself; a patch sees a value, a jump as a jump). */
pub(crate) const SYNC_SONGPOS: u32 = 1 << 6;
/** The controls with this sync bit set to `value` (None: only asked) — whether there is one. */
pub(crate) unsafe fn sync_controls(s: &mut Inst, bit: u32, value: Option<f64>) -> bool {
    let mut any = false;
    for &i in index().heard {
        let i = i as usize;
        if cfg_u32(param(i) + 88) & bit != 0 {
            if let Some(v) = value {
                apply(s, i, v);
            }
            any = true;
        }
    }
    any
}
pub(crate) unsafe fn transport_changed(s: &mut Inst, playing: bool) {
    if playing {
        sync_controls(s, SYNC_START, Some(1.0));
        s.clock_wait = 0.0;
        s.clock_state = false;
    } else {
        sync_controls(s, SYNC_STOP, Some(0.0));
    }
}
/** The patch from `at` up to `to`, cut at each tick of the clock that falls between (a patch that has no clock control
 *  is not cut). */
pub(crate) unsafe fn run_to(s: &mut Inst, to: usize, at: &mut usize) {
    let clocked = s.playing && s.has_clock && s.transport_bpm >= 1.0;
    let period = s.sample_rate * 60.0 / (s.transport_bpm * 24.0);
    while clocked {
        let tick = *at + libm::ceil(s.clock_wait) as usize;
        if tick >= to {
            break;
        }
        slice(s, tick - *at, *at);
        s.clock_wait += period - (tick - *at) as f64;
        *at = tick;
        s.voices_at = tick;
        s.clock_state = !s.clock_state;
        if s.has_songpos {
            let at_tick = s.next_tick;
            sync_controls(s, SYNC_SONGPOS, Some(at_tick / 6.0));
            s.next_tick = at_tick + 1.0;
        }
        sync_controls(s, SYNC_CLOCK, Some(s.clock_state as u8 as f64));
    }
    if clocked {
        s.clock_wait -= (to - *at) as f64;
    }
    slice(s, to - *at, *at);
    *at = to;
}

pub(crate) unsafe extern "C" fn plugin_process(p: *const clap_plugin, process: *const clap_process) -> i32 {
    let s = inst(p);
    take_load(s);
    let pr = &*process;
    let frames = (pr.frames_count as usize).min(s.max_frames);
    // an instrument's effect: its changes from here on wait for their sample (the effect is played after the voices)
    s.in_voices = instrument();
    s.voices_at = 0;
    s.effect_changes_n = 0;
    if !pr.transport.is_null() {
        take_transport(s, pr.transport);
    }
    // the host's input as the patch's samples (an effect's); none: silence
    let fin = faust_in();
    let mut silent_in = true;
    let mut c = 0;
    while c < fin {
        let to = s.in_[c] as *mut S;
        let have = pr.audio_inputs_count > 0 && c < (*pr.audio_inputs).channel_count as usize;
        let from = if have { *(*pr.audio_inputs).data32.add(c) } else { ptr::null_mut() };
        let mut i = 0;
        while i < frames {
            // (a subnormal input flushed to 0: WebAssembly has no flush-to-zero mode, and a patch that computes on one is
            // many times slower - the validator's process-audio-denormals, measured 26.11.)
            let x: S = if from.is_null() { 0.0 } else { from_host(*from.add(i)) };
            silent_in &= x == 0.0;
            *to.add(i) = x;
            i += 1;
        }
        c += 1;
    }
    pointers(ptr::addr_of_mut!(s.in_ptrs), &s.in_, 0);
    c = 0;
    while c < faust_out() {
        ptr::write_bytes(s.mix[c] as *mut S, 0, frames);
        c += 1;
    }
    if instrument() {
        let mut v = 0;
        while v < voices() {
            s.voices[v].level = 0.0;
            v += 1;
        }
        render_stolen(s, frames);
    }
    // what the page did, in its order: its controls first, applied and told to the host — then the notes it played, at the
    // block's start (a control written before a key is struck strikes it as written, as the host's own events)
    s.voices_at = 0;
    push_pending(s, pr.out_events);
    play_page_notes(s);
    // the patch, slice by slice between the events — each event on its sample
    let mut at = 0usize;
    if !pr.in_events.is_null() {
        let n = ((*pr.in_events).size)(pr.in_events);
        let mut i = 0;
        while i < n {
            let h = ((*pr.in_events).get)(pr.in_events, i);
            if !h.is_null() {
                let t = ((*h).time as usize).min(frames);
                if t > at {
                    run_to(s, t, &mut at);
                }
                s.voices_at = at;
                take_event(s, h);
            }
            i += 1;
        }
    }
    run_to(s, frames, &mut at);
    if instrument() {
        // a released voice quieter than STOP_LEVEL over the block is free again
        let mut v = 0;
        while v < voices() {
            if s.voices[v].cur == RELEASE && s.voices[v].level < STOP_LEVEL {
                s.voices[v].cur = FREE;
            }
            v += 1;
        }
    }
    s.in_voices = false;
    // what MIDI moved, told the host — at the block's last sample, after what the page told at its first
    moved_told(s, pr.out_events, frames.saturating_sub(1) as u32);
    // the "effect" module over the block, cut where one of its controls changed while the voices played
    let mut from = 0usize;
    let mut k = 0usize;
    while k <= s.effect_changes_n {
        let to = if k < s.effect_changes_n { s.effect_changes[k].0.min(frames) } else { frames };
        if to > from {
            pointers(ptr::addr_of_mut!(s.mix_ptrs), &s.mix, from);
            // (an instrument's effect hears the host on its last inputs, past the voice's own outputs — faustwasm widened the
            // voice to the effect's bus: those channels of it are silence, the host's input stands there instead)
            if instrument() {
                let mut c = 0;
                while c < fin {
                    s.mix_ptrs[faust_out() - fin + c] = s.in_[c] + (SB * from) as u32;
                    c += 1;
                }
            }
            pointers(ptr::addr_of_mut!(s.out_ptrs), &s.out, from);
            effect_compute(s.effect, (to - from) as i32, ptr::addr_of!(s.mix_ptrs) as u32, ptr::addr_of!(s.out_ptrs) as u32);
            from = to;
        }
        if k < s.effect_changes_n {
            let (_, index, value) = s.effect_changes[k];
            effect_set(s.effect, index, value);
        }
        k += 1;
    }
    s.effect_changes_n = 0;
    if pr.audio_outputs_count > 0 {
        let b = &mut *pr.audio_outputs;
        let oc = out_channels();
        // (a channel the same value all through the block — silence, mostly — is said constant: constant_mask,
        // audio-buffer.h — a host may skip reading it)
        let mut constant = 0u64;
        let mut c = 0;
        while c < b.channel_count as usize {
            let from = s.out[c.min(oc - 1)] as *const S;
            let to = *b.data32.add(c);
            let mut same = true;
            let mut i = 0;
            while i < frames {
                *to.add(i) = to_host(*from.add(i) as f64);
                same &= *to.add(i) == *to;
                i += 1;
            }
            if same && c < 64 {
                constant |= 1 << c;
            }
            c += 1;
        }
        b.constant_mask = constant;
        #[cfg(feature = "threads")]
        s.shared.scope.hear(&mut s.listens, b, frames);
    }
    // the notes the bargraphs send (a note effect's), after what MIDI moved at the same last sample: the events in time order
    send_notes(s, pr.out_events, frames.saturating_sub(1) as u32);
    read_outputs(s);
    s.samples += frames as f64;
    // quiet: no input and (an instrument) no voice sounding; quiet for longer than the tail, it may sleep
    let mut quiet = silent_in;
    if instrument() {
        let mut v = 0;
        while v < voices() {
            quiet &= s.voices[v].cur == FREE;
            v += 1;
        }
    }
    s.quiet_for = if quiet { s.quiet_for + frames as f64 } else { 0.0 };
    if s.sleeps && s.quiet_for > cfg_f64(288) * s.sample_rate {
        4 // CLAP_PROCESS_SLEEP: until the next event or a change of its input
    } else {
        1 // CLAP_PROCESS_CONTINUE
    }
}

/** Whether the plugin may ever sleep (process.h CLAP_PROCESS_SLEEP — the host calls it again on the next event or a
 *  change of its input): its tail measured and finite, so it knows when it has rung out (an endless one — a drone, a
 *  generator — never sleeps); and nothing sounds without an event or input: no control played by the transport (the
 *  sync tags: it plays while the transport runs, no event needed) and none held by a key (`[midi:key N]` holds its value
 *  while the key is down, between two events). */
pub(crate) unsafe fn may_sleep(s: &mut Inst) -> bool {
    // (a patch that makes notes never — a note effect sounds nothing, an instrument's own sequencer strikes without an
    // event: the tail says nothing of when its notes come)
    !has_key_bargraphs() && cfg_f64(288) >= 0.0 && !sync_controls(s, SYNC_START | SYNC_STOP | SYNC_CLOCK | SYNC_SONGPOS, None) && index().named.is_empty()
}

/** The bargraphs as they stand after the block — what the page is told (tell_page); no event to the host: a bargraph
 *  is no CLAP param (params.h: the host is the controller of the params; CLAP has no meters). */
pub(crate) unsafe fn read_outputs(s: &mut Inst) {
    for &i in index().outs {
        let value = output_value(s, i as usize);
        s.values.set(i as usize, value);
    }
}
/** A bargraph's value now, from its module: the effect's, or voice 0's. */
pub(crate) unsafe fn output_value(s: &Inst, i: usize) -> f64 {
    let at = param(i);
    let index = cfg_u32(at + 4) as i32;
    if cfg_u32(at) == 1 { effect_get(s.effect, index) } else { voice_get(s.voices[0].dsp, index) }
}

/** A host's sample as the patch's: a subnormal one 0 — WebAssembly has no flush-to-zero mode, and a patch computing
 *  on one is many times slower (clap-validator's process-audio-denormals). Far below anything heard. */
pub(crate) fn from_host(x: f32) -> S {
    if x != 0.0 && x.abs() < f32::MIN_POSITIVE { 0.0 } else { x as S }
}
/** A sample for the host: as f32, and 0 where f32 would make it subnormal — a value such as 1e-38 is subnormal only as
 *  f32 (the double build computes in f64, where -ftz 2 keeps it normal); a host computing on with it may slow down many
 *  times over (clap-validator's process checks). Far below anything heard (about -760 dBFS). */
pub(crate) fn to_host(x: f64) -> f32 {
    let y = x as f32;
    if y != 0.0 && y.abs() < f32::MIN_POSITIVE { 0.0 } else { y }
}
