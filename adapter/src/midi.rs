// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! MIDI onto the patch's controls, as faustwasm maps them (FaustBaseWebAudioDsp.ctrlChange / pitchWheel).
#![allow(unused_imports)]

use crate::*;

// A param's flags (config +88): bit 0 stepped, bit 1 `[midi:pitchwheel]`, bits 2, 3, 4 `[midi:start]`, `[midi:stop]`, `[midi:clock]`, bit 5 its values have names, bits 8..15 its ctrl's or key's number + 1 (0:
// none), bits 16..23 its channel (0: any, else 1..16), bits 24..25 which: 0 `[midi:ctrl N]`, 1 `[midi:key N]`,
// 2 `[midi:keyon N]`, 3 `[midi:keyoff N]`. A value laid linearly onto the param's range (faustwasm's remap).
pub(crate) const PITCHWHEEL: u32 = 2;
pub(crate) const CTRL: u32 = 0;
pub(crate) const KEY: u32 = 1;
pub(crate) const KEY_ON: u32 = 2;
pub(crate) const KEY_OFF: u32 = 3;
/** A param's flags as the MIDI it listens to: a bargraph listens to none — its key tags are the notes it sends
 *  (sent_key), as Faust's MidiUI binds a passive widget's tags to its MIDI output. (What a key moves goes through
 *  apply, which leaves a bargraph alone; this is for what asks whether the patch hears a key: its note input, its
 *  note names, a reset.) */
pub(crate) unsafe fn heard_flags(i: usize) -> u32 {
    if is_output(i) { 0 } else { cfg_u32(param(i) + 88) }
}
/** The note a bargraph sends (Faust's MidiUI: a bargraph tagged `[midi:key N]` or `[midi:keyon N]` sends a key-on of key
 *  N as its value changes, `[midi:keyoff N]` a key-off; with a channel M or not): its key, its CLAP channel and the tag
 *  (KEY, KEY_ON, KEY_OFF); None for a control or an untagged bargraph. Without a channel MidiUI sends on all sixteen;
 *  here on the first (CLAP's 0, MIDI's 1): a CLAP note on names one channel (events.h: -1 in a note on is invalid), and a
 *  host that reads no channel (openDAW) played sixteen notes. */
pub(crate) unsafe fn sent_key(i: usize) -> Option<(i16, i16, u32)> {
    if !is_output(i) {
        return None;
    }
    let flags = cfg_u32(param(i) + 88);
    let (n, ch, which) = ((flags >> 8) & 0xFF, (flags >> 16) & 0xFF, (flags >> 24) & 3);
    if which == CTRL || n == 0 {
        return None;
    }
    Some(((n - 1) as i16, if ch == 0 { 0 } else { (ch - 1) as i16 }, which))
}
/** The controller a bargraph sends (Faust's MidiUI: a bargraph tagged `[midi:ctrl N]` sends control change N as its value
 *  changes; with a channel M or not): its number and its CLAP channel; None for a control or a bargraph of no ctrl tag.
 *  Without a channel on the first, as sent_key. */
pub(crate) unsafe fn sent_ctrl(i: usize) -> Option<(u8, i16)> {
    if !is_output(i) {
        return None;
    }
    let flags = cfg_u32(param(i) + 88);
    let (n, ch, which) = ((flags >> 8) & 0xFF, (flags >> 16) & 0xFF, (flags >> 24) & 3);
    if which != CTRL || n == 0 {
        return None;
    }
    Some(((n - 1) as u8, if ch == 0 { 0 } else { (ch - 1) as i16 }))
}
/** A bargraph's value as MidiUI sends it: clipped to its range, laid linearly onto 0..127, rounded (uiConverter). */
unsafe fn as_midi(i: usize, v: f64) -> f64 {
    let at = param(i);
    let (lo, hi) = (cfg_f64(at + 8), cfg_f64(at + 16));
    libm::round(if hi != lo { (v.clamp(lo.min(hi), lo.max(hi)) - lo) / (hi - lo) * 127.0 } else { 63.5 })
}
/** Whether the patch sends notes — a bargraph with a key tag: a note effect (CLAP's `note-effect`, a note output port,
 *  no audio ports). An instrument's key bargraphs are no notes out: it plays them itself (send_notes). */
pub(crate) unsafe fn sends_notes() -> bool {
    !instrument() && has_key_bargraphs()
}
/** Whether a bargraph has a key tag: notes the patch makes itself — sent out, or played by its own voices. */
pub(crate) unsafe fn has_key_bargraphs() -> bool {
    let mut i = 0;
    while i < params() {
        if sent_key(i).is_some() {
            return true;
        }
        i += 1;
    }
    false
}
/** The note output port of a CLAP channel the patch sends on — where it names an instrument a channel
 *  (ports_by_channel), else its one, 0: a port each such channel, in the channels' order — a
 *  patch's parts on their own channels (a sequencer's tracks) each its own port, each played by its own instrument
 *  (note-ports.h: a plugin's ports, as many as it has; events.h: a note's port_index). */
pub(crate) unsafe fn note_port_of(channel: i16) -> i16 {
    if !ports_by_channel() {
        return 0;
    }
    (index().channels & ((1u16 << channel) - 1)).count_ones() as i16
}
/** The notes and the control changes the bargraphs send after a block: each tagged bargraph whose value changed since the block before (the
 *  value of its last sample — MidiUI sends as the value changes, read after the patch ran), at the block's last sample.
 *  Its velocity as MidiUI's: the value clipped to the bargraph's range, laid linearly onto 0..127 and rounded
 *  (uiConverter, LinearValueConverter) — a key-on of velocity 0 is MIDI's note off, CLAP's NOTE_OFF (events.h: a CLAP
 *  NOTE_ON of velocity 0 is no off). On its channel's note output port (note_port_of), no note id. */
pub(crate) unsafe fn send_notes(s: &mut Inst, out: *const clap_output_events, time: u32) {
    // (the first block sends every control change, whatever its value — MidiUI's first reflectZone: s.ctrls_sent)
    let first = !s.ctrls_sent;
    for &i in index().outs {
        let i = i as usize;
        if let Some((ctrl, channel)) = sent_ctrl(i) {
            // a controller: its control change as its value comes to another of MIDI's 128 (MidiUI sends each change;
            // one that stays on the same number is none to MIDI), on its channel's port — MIDI's dialect
            let v = as_midi(i, output_value(s, i));
            // (a value that is no number sends nothing: NaN is never equal, it would send 0 each block)
            let moved = v.is_finite() && (first || v != as_midi(i, s.values.get(i)));
            // an instrument plays its own, as its notes: the change moves its controls tagged with the same controller
            // (its voices' — a sequencer in the patch moving the instrument it is part of: a bend, a filter); none leaves
            // the plugin (it has no note output). Not filtered by the channel the patch hears, as its own notes. Only as it
            // changes: not the first block's (that one tells a device outside where the controller stands — here it would
            // put the effect's start over what the host or a state set)
            if instrument() {
                if moved && !first {
                    control_change(s, channel as i32, ctrl as u32, v);
                }
                continue;
            }
            if moved && !out.is_null() {
                let e = clap_event_midi {
                    header: clap_event_header { size: 24, time, space_id: 0, type_: EV_MIDI, flags: 0 },
                    port_index: note_port_of(channel) as u16,
                    data: [0xB0 | channel as u8, ctrl, v as u8],
                };
                ((*out).try_push)(out, ptr::addr_of!(e).cast());
            }
        } else if let Some((key, channel, which)) = sent_key(i) {
            let v = output_value(s, i);
            // an instrument plays its own: its voices take the note as one played to it (from the next block on, as the
            // page's) — a sequencer in the patch strikes the instrument it is part of. A note as MIDI has it: struck as its
            // velocity comes to another of MIDI's numbers (a value moving within one strikes nothing), the key's note
            // before it ended first — one voice a key, none left sounding. Its own notes: not filtered by the channel the
            // patch hears ([midichannel:N] is what comes from outside)
            if instrument() {
                let (was, now) = (as_midi(i, s.values.get(i)), as_midi(i, v));
                let on = which != KEY_OFF && now > 0.0;
                if now != was || (which == KEY_OFF && v != s.values.get(i)) {
                    if was > 0.0 && which != KEY_OFF {
                        note_off(s, key as i32, channel as i32);
                    }
                    if on {
                        note_on(s, key as i32, now / 127.0, channel as i32);
                    } else if which == KEY_OFF {
                        note_off(s, key as i32, channel as i32);
                    }
                }
                continue;
            }
            if v != s.values.get(i) && !out.is_null() {
                let velocity = as_midi(i, v);
                let type_ = if which != KEY_OFF && velocity > 0.0 { EV_NOTE_ON } else { EV_NOTE_OFF };
                let e = clap_event_note {
                    header: clap_event_header { size: 40, time, space_id: 0, type_, flags: 0 },
                    note_id: -1,
                    port_index: note_port_of(channel),
                    channel,
                    key,
                    velocity: velocity / 127.0,
                };
                ((*out).try_push)(out, ptr::addr_of!(e).cast());
            }
        }
    }
    if !out.is_null() {
        s.ctrls_sent = true;
    }
}
/** The patch's channel (`[midichannel:N]`, config 316): 0 hears every channel, else only N (1..16) — faustwasm's
 *  acceptMidiStatus, for notes and every channel message. */
pub(crate) unsafe fn hears_channel(chan: i32) -> bool {
    let c = cfg_u32(316);
    c == 0 || c as i32 == chan + 1
}
/** A note onto the controls bound to its key (a patch without voices — faustwasm's keyOn / keyOff of its base dsp):
 *  `key` and `keyon` take the note-on's velocity, `keyoff` the note-off's, `key` falls to 0 as the note ends.
 *  `velocity` 0..1 (MIDI's / 127). */
pub(crate) unsafe fn key_controls(s: &mut Inst, chan: i32, key: i32, on: bool, velocity: f64) {
    // (the controls that listen: a bargraph's key tag is a note it sends, apply leaves it alone)
    for &i in index().heard {
        let i = i as usize;
        let at = param(i);
        let flags = cfg_u32(at + 88);
        let (n, ch, which) = ((flags >> 8) & 0xFF, (flags >> 16) & 0xFF, (flags >> 24) & 3);
        if which != CTRL && n as i32 == key + 1 && (ch == 0 || ch as i32 == chan + 1) {
            let (lo, hi) = (cfg_f64(at + 8), cfg_f64(at + 16));
            let to = lo + velocity * (hi - lo);
            match (which, on) {
                (KEY, true) | (KEY_ON, true) | (KEY_OFF, false) => apply_moved(s, i, to),
                (KEY, false) => apply_moved(s, i, 0.0),
                _ => {}
            }
        }
    }
}
pub(crate) unsafe fn control_change(s: &mut Inst, chan: i32, ctrl: u32, value: f64) {
    // a poly patch: CC 123 lets the channel's voices go (their release), CC 120 stops them (faustwasm channelNotesOff)
    if instrument() && (ctrl == 123 || ctrl == 120) {
        let mut v = 0;
        while v < voices() {
            if s.voices[v].chan == chan && s.voices[v].cur != FREE {
                set_one(s.voices[v].dsp, 44, 0.0);
                s.voices[v].cur = if ctrl == 120 { FREE } else { RELEASE };
            }
            v += 1;
        }
        return;
    }
    for &i in index().heard {
        let i = i as usize;
        let at = param(i);
        let flags = cfg_u32(at + 88);
        let (c, ch) = ((flags >> 8) & 0xFF, (flags >> 16) & 0xFF);
        if (flags >> 24) & 3 == CTRL && c == ctrl + 1 && (ch == 0 || ch as i32 == chan + 1) {
            let (lo, hi) = (cfg_f64(at + 8), cfg_f64(at + 16));
            apply_moved(s, i, lo + value / 127.0 * (hi - lo));
        }
    }
}
/** The pitch wheel of MIDI channel `chan` (0..15) onto the controls bound to it — on every channel, or on theirs
 *  (bits 16..23: 1..16, as a ctrl's). */
pub(crate) unsafe fn pitch_wheel(s: &mut Inst, chan: i32, wheel: f64) {
    for &i in index().heard {
        let i = i as usize;
        let at = param(i);
        let flags = cfg_u32(at + 88);
        let ch = (flags >> 16) & 0xFF;
        if flags & PITCHWHEEL != 0 && (ch == 0 || ch as i32 == chan + 1) {
            let (lo, hi) = (cfg_f64(at + 8), cfg_f64(at + 16));
            apply_moved(s, i, lo + wheel / 16383.0 * (hi - lo));
        }
    }
}
/** Whether a control listens to MIDI (a ctrl, the pitch wheel): an effect then has a note input, else a host sends it none. */
pub(crate) unsafe fn hears_midi() -> bool {
    let mut i = 0;
    while i < params() {
        if heard_flags(i) & (PITCHWHEEL | 0xFF00) != 0 {
            return true;
        }
        i += 1;
    }
    false
}

/** A note on or off, on the patch's channel: an instrument's voices take it, a patch without them its key controls. */
pub(crate) unsafe fn note(s: &mut Inst, key: i32, chan: i32, on: bool, velocity: f64) {
    if !hears_channel(chan) {
        return;
    }
    match (instrument(), on) {
        (true, true) => note_on(s, key, velocity, chan),
        (true, false) => note_off(s, key, chan),
        (false, _) => key_controls(s, chan, key, on, velocity),
    }
}

/** The host's transport — the block's (clap_process.transport, at its start) or an event of the block's (CLAP_EVENT_TRANSPORT,
 *  on its sample: the block is played up to it first) — the same struct: its tempo, its beat, its play. */
pub(crate) unsafe fn take_transport(s: &mut Inst, t: *const clap_event_transport) {
    let t = &*t;
    if t.flags & TRANSPORT_HAS_TEMPO != 0 {
        // the wait for the next tick is in samples at the old tempo: what is left of the tick, at the new one —
        // else every tick of a tempo ramp comes late and the clock stays behind the host's beat after it
        if t.tempo >= 1.0 && s.transport_bpm >= 1.0 && t.tempo != s.transport_bpm {
            s.clock_wait *= s.transport_bpm / t.tempo;
        }
        s.transport_bpm = t.tempo;
    }
    // (CLAP_BEATTIME_FACTOR: a beat is 2^31)
    s.transport_beat = t.song_pos_beats as f64 / 2147483648.0;
    let playing = t.flags & TRANSPORT_IS_PLAYING != 0;
    let started = playing && !s.playing;
    if playing != s.playing {
        transport_changed(s, playing);
    }
    s.playing = playing;
    share_transport(s);
    if s.has_songpos && t.flags & TRANSPORT_HAS_BEATS_TIMELINE != 0 {
        song_position(s, started);
    }
}

/** The song position, as a MIDI master gives it (Song Position Pointer, then the clock): where the host's beat is, on
 *  the clock's grid (24 a quarter) — the next tick's place, in sixteenths — when the play begins and whenever the beat
 *  is not where the play so far would have brought it (a loop, a jump in the timeline, a locate while standing):
 *  `[midi:songpos]` is that place at once, the next tick falls on the sample where the host's beat reaches it, and
 *  from there each tick moves it on by a sixth (run_to). */
pub(crate) unsafe fn song_position(s: &mut Inst, started: bool) {
    let now = s.samples + s.voices_at as f64;
    let beat = s.transport_beat;
    let expected = if s.playing && s.pos_known && !started { s.pos_beat + (now - s.pos_at) * s.transport_bpm / (60.0 * s.sample_rate) } else { s.pos_beat };
    // (a jump: more than half a tick from where the play would be)
    let jumped = !s.pos_known || started || libm::fabs(beat - expected) > 1.0 / 48.0;
    s.pos_at = now;
    s.pos_beat = beat;
    s.pos_known = true;
    if !jumped {
        return;
    }
    // (+ 0.0: a ceil of a hair below 0 is -0, a place no host means)
    s.next_tick = libm::ceil(beat * 24.0 - 1e-9) + 0.0;
    let grid = s.next_tick / 24.0;
    sync_controls(s, SYNC_SONGPOS, Some(s.next_tick / 6.0));
    if s.playing && s.transport_bpm >= 1.0 {
        s.clock_wait = (grid - beat) * 60.0 / s.transport_bpm * s.sample_rate;
    }
}

pub(crate) unsafe fn take_event(s: &mut Inst, h: *const clap_event_header) {
    if h.is_null() || (*h).space_id != 0 {
        return;
    }
    match (*h).type_ {
        EV_NOTE_ON => {
            let e = h as *const clap_event_note;
            if (*e).key >= 0 {
                note(s, (*e).key as i32, ((*e).channel as i32).max(0), true, (*e).velocity);
            }
        }
        EV_NOTE_OFF | EV_NOTE_CHOKE => {
            let e = h as *const clap_event_note;
            let (key, chan, choke) = ((*e).key as i32, (*e).channel as i32, (*h).type_ == EV_NOTE_CHOKE);
            if key >= 0 && chan >= 0 && !choke {
                // (its velocity too: [midi:keyoff N] takes the note-off's)
                note(s, key, chan, false, (*e).velocity);
            } else {
                end_notes(s, key, chan, choke, (*e).velocity);
            }
        }
        EV_MIDI => {
            let d = (*(h as *const clap_event_midi)).data;
            let chan = (d[0] & 0x0F) as i32;
            if !hears_channel(chan) {
                return;
            }
            match d[0] & 0xF0 {
                0x90 | 0x80 => note(s, d[1] as i32, chan, d[0] & 0xF0 == 0x90 && d[2] > 0, d[2] as f64 / 127.0),
                0xB0 => control_change(s, chan, d[1] as u32, d[2] as f64),
                0xE0 => pitch_wheel(s, chan, d[2] as f64 * 128.0 + d[1] as f64),
                _ => {}
            }
        }
        // (a transport event: a host that changes play or tempo on its sample, inside the block — CLAP's events.h)
        EV_TRANSPORT => take_transport(s, h as *const clap_event_transport),
        EV_PARAM_VALUE => {
            let e = h as *const clap_event_param_value;
            let i = index_of((*e).param_id);
            if i != usize::MAX {
                apply(s, i, (*e).value);
            }
        }
        // (the host's modulation of a control, the whole of it — this plugin says of no param that it takes one per
        // note, key or channel, so only an event for all of them is its)
        EV_PARAM_MOD => {
            let e = h as *const clap_event_param_value;
            let i = index_of((*e).param_id);
            if i != usize::MAX && (*e).note_id == -1 && (*e).key == -1 && (*e).channel == -1 {
                modulate(s, i, (*e).value);
            }
        }
        _ => {}
    }
}
