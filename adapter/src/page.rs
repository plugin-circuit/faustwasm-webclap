// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! What the page is told: the host's transport, the params, the bargraphs.
#![allow(unused_imports)]

use crate::*;


/** What the page is told when it asks (a message of kind 0), little endian: 0 kind u8 (1) | 1 playing u8 | 2 params u16 |
 *  4 unused u32 | 8 tempo f64 | 16 the song's beat f64 | 24 for each param — the controls, then the bargraphs (as the
 *  last block left them, read_outputs) —: its id u32, its value f64, the host's modulation of it f64 (an offset to the
 *  value, 0 without: CLAP_EVENT_PARAM_MOD — a page draws it round its knob). */
pub(crate) const TOLD_HEAD: usize = 24;
pub(crate) const TOLD_PARAM: usize = 20;
/** What the page is told when it asks where it is (a message of kind 2): 0 kind u8 (2), then the host's own name
 *  (clap_host.name, UTF-8, at most 127 bytes) — a page may look at home in the host it is shown in. */
pub(crate) unsafe fn tell_host(s: &mut Front) -> bool {
    if s.host.is_null() {
        return false;
    }
    let view = ((*s.host).get_extension)(s.host, b"clap.webview/3\0".as_ptr().cast()) as *const clap_host_webview;
    if view.is_null() {
        return false;
    }
    let mut told = [0u8; 128];
    told[0] = 2;
    let mut n = 1;
    let name = (*s.host).name as *const u8;
    while !name.is_null() && n < told.len() && *name.add(n - 1) != 0 {
        told[n] = *name.add(n - 1);
        n += 1;
    }
    ((*view).send)(s.host, told.as_ptr().cast(), n as u32)
}
pub(crate) unsafe fn tell_page(s: &mut Front) -> bool {
    if s.host.is_null() {
        return false;
    }
    let view = ((*s.host).get_extension)(s.host, b"clap.webview/3\0".as_ptr().cast()) as *const clap_host_webview;
    if view.is_null() {
        return false;
    }
    let n = params();
    let (playing, bpm, beat) = transport_of(s);
    s.told[0] = 1;
    s.told[1] = playing as u8;
    s.told[2..4].copy_from_slice(&(n as u16).to_le_bytes());
    s.told[8..16].copy_from_slice(&bpm.to_le_bytes());
    s.told[16..24].copy_from_slice(&beat.to_le_bytes());
    let mut i = 0;
    while i < n {
        let at = TOLD_HEAD + i * TOLD_PARAM;
        let (value, modulation) = (value_of(s, i), s.mods.get(i));
        s.told[at..at + 4].copy_from_slice(&param_id(i).to_le_bytes());
        s.told[at + 4..at + 12].copy_from_slice(&value.to_le_bytes());
        s.told[at + 12..at + 20].copy_from_slice(&modulation.to_le_bytes());
        i += 1;
    }
    ((*view).send)(s.host, s.told.as_ptr().cast(), (TOLD_HEAD + n * TOLD_PARAM) as u32)
}

/** A message from the page, one of fixed layout (little endian): [kind u8] — 3 [width u32][height u32]: the size it asks
 *  for (page_resize); 2: which host this is (tell_host), 0: how
 *  things stand (answered at once, by
 *  the host's clap.webview send: tell_page) — or [kind u8][param id u32] and, for a value, [value f64]: kind 5 the
 *  value, 7 a gesture begins, 8 it ends (CLAP's own event numbers). Queued — applied on the audio side at the next
 *  process or flush, where the host hears of it too. And 9 [preset u32]: one of its own presets, loaded at once as the
 *  host's preset-load loads it (its preset bar — a host that never asks for its presets has them so too). And a note the
 *  page plays: 10 [key u32][velocity f64] on, 11 [key u32] off — not CLAP's event numbers (0 and 1): 0 is taken; played
 *  at the next process (page_note). The threaded build: 12, how it sounds (answered at once: tell_sound). */
pub(crate) unsafe extern "C" fn webview_receive(p: *const clap_plugin, buffer: *const c_void, size: u32) -> bool {
    let s = front(p);
    let b = buffer as *const u8;
    if !b.is_null() && size >= 1 && *b == 0 {
        return tell_page(s);
    }
    if !b.is_null() && size >= 1 && *b == 2 {
        return tell_host(s);
    }
    #[cfg(feature = "threads")]
    if !b.is_null() && size >= 1 && *b == 12 {
        return tell_sound(s);
    }
    if !b.is_null() && size >= 5 && *b == 9 {
        let k = u32::from_le_bytes([*b.add(1), *b.add(2), *b.add(3), *b.add(4)]) as usize;
        if k >= presets() {
            say(s, LOG_WARNING, b"faustwasm-webclap: page: a preset this plugin does not have - dropped\0");
            return false;
        }
        // the values the page set before it and the host has not taken yet are behind the preset: dropped (their
        // gestures' begins and ends stay, in their order)
        drop_pending_values(s);
        load_preset(s, k);
        return true;
    }
    if !b.is_null() && size >= 1 && (*b == 10 || *b == 11) {
        return page_note(s, b, size);
    }
    if !b.is_null() && size >= 9 && *b == 3 {
        let w = u32::from_le_bytes([*b.add(1), *b.add(2), *b.add(3), *b.add(4)]);
        let h = u32::from_le_bytes([*b.add(5), *b.add(6), *b.add(7), *b.add(8)]);
        return page_resize(s, w, h);
    }
    if b.is_null() || size < 5 {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: a message too short to read - dropped\0");
        return false;
    }
    if pending_full(s) {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: too many changes before the host's next process or flush - dropped\0");
        return false;
    }
    let kind = *b as u16;
    let id = u32::from_le_bytes([*b.add(1), *b.add(2), *b.add(3), *b.add(4)]);
    let index = index_of(id);
    if index == usize::MAX {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: a param id this plugin does not have - dropped\0");
        return false;
    }
    let value = if kind == EV_PARAM_VALUE {
        if size < 13 {
            say(s, LOG_WARNING, b"faustwasm-webclap: page: a value message without its value - dropped\0");
            return false;
        }
        let mut v = [0u8; 8];
        let mut i = 0;
        while i < 8 {
            v[i] = *b.add(5 + i);
            i += 1;
        }
        let x = f64::from_le_bytes(v);
        let (lo, hi) = (cfg_f64(param(index) + 8), cfg_f64(param(index) + 16));
        if x < lo { lo } else if x > hi { hi } else { x }
    } else if kind == EV_PARAM_GESTURE_BEGIN || kind == EV_PARAM_GESTURE_END {
        0.0
    } else {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: a message of a kind this plugin does not know - dropped\0");
        return false;
    };
    // a value right after a value of the same param takes its place: a drag of any length is its begin, one value, its
    // end — the queue never fills under a hand and the end is never lost (a host blocks its automation of a param while
    // the plugin's gesture on it is open)
    if kind == EV_PARAM_VALUE && replace_pending(s, index, value) {
        request_flush(s);
        return true;
    }
    add_pending(s, Pending { kind, index, value });
    request_flush(s);
    true
}

/** A note from the page (kind 10 on, 11 off): queued for the next process, the host asked to process (a plugin asleep
 *  wakes: host.h request_process). Only a plugin that takes notes (an instrument, or a control that hears a key). A
 *  note-on with the queue full is dropped; a release never is — it waits as a bit of page_offs. */
unsafe fn page_note(s: &mut Front, b: *const u8, size: u32) -> bool {
    let on = *b == 10;
    if size < if on { 13 } else { 5 } {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: a note message too short to read - dropped\0");
        return false;
    }
    if !instrument() && !hears_midi() {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: a note, and this plugin takes none - dropped\0");
        return false;
    }
    let key = u32::from_le_bytes([*b.add(1), *b.add(2), *b.add(3), *b.add(4)]);
    if key > 127 {
        say(s, LOG_WARNING, b"faustwasm-webclap: page: a note's key outside 0..127 - dropped\0");
        return false;
    }
    let mut velocity = 0.0;
    if on {
        let mut v = [0u8; 8];
        let mut i = 0;
        while i < 8 {
            v[i] = *b.add(5 + i);
            i += 1;
        }
        let x = f64::from_le_bytes(v);
        velocity = if x.is_nan() || x < 0.0 { 0.0 } else if x > 1.0 { 1.0 } else { x };
    }
    if !add_page_note(s, PageNote { key: key as i32, velocity, on }) {
        if on {
            say(s, LOG_WARNING, b"faustwasm-webclap: page: too many notes before the host's next process - dropped\0");
            return false;
        }
        add_page_off(s, key as i32);
    }
    if !s.host.is_null() {
        ((*s.host).request_process)(s.host);
    }
    true
}
/** The channel the page's notes are played on: the patch's own (`[midichannel:N]`, config 316), else 0. */
unsafe fn page_channel() -> i32 {
    let c = cfg_u32(316);
    if (1..=16).contains(&c) { c as i32 - 1 } else { 0 }
}
pub(crate) fn has(bits: &[u64; 2], key: i32) -> bool {
    bits[(key / 64) as usize] & 1u64 << (key % 64) != 0
}
pub(crate) fn put(bits: &mut [u64; 2], key: i32, to: bool) {
    let (w, m) = ((key / 64) as usize, 1u64 << (key % 64));
    if to { bits[w] |= m } else { bits[w] &= !m }
}
/** The page's notes, at the block's first sample (before the host's events of the block): take_page_notes. */
pub(crate) unsafe fn play_page_notes(s: &mut Inst) {
    s.voices_at = 0;
    take_page_notes(s, |s, n| note(s, n.key, page_channel(), n.on, n.velocity));
}
/** The page goes (clap.gui destroy): what it held is let go at the next process — its releases would never come. */
pub(crate) unsafe extern "C" fn page_gone(p: *const clap_plugin) {
    let s = front(p);
    if release_page_held(s) && !s.host.is_null() {
        ((*s.host).request_process)(s.host);
    }
}

/** Ask the host to call params.flush soon (clap.params request_flush): what the page did reaches it even while it does not
 *  process (a stopped transport, a sleeping device). */
pub(crate) unsafe fn request_flush(s: &mut Front) {
    if s.host.is_null() {
        return;
    }
    let params = ((*s.host).get_extension)(s.host, b"clap.params\0".as_ptr().cast()) as *const clap_host_params;
    if !params.is_null() {
        ((*params).request_flush)(s.host);
    }
}
/** Tell the host every value may have changed (clap.params rescan, CLAP_PARAM_RESCAN_VALUES): after a state was loaded. */
pub(crate) unsafe fn rescan_values(s: &mut Front) {
    if s.host.is_null() {
        return;
    }
    let params = ((*s.host).get_extension)(s.host, b"clap.params\0".as_ptr().cast()) as *const clap_host_params;
    if !params.is_null() {
        ((*params).rescan)(s.host, 1 << 0);
    }
}
pub(crate) static WEBVIEW: clap_plugin_webview = clap_plugin_webview { get_uri: webview_uri, get_resource: webview_resource, receive: webview_receive };

pub(crate) unsafe extern "C" fn plugin_get_extension(_p: *const clap_plugin, id: *const c_char) -> *const c_void {
    if streq(id, b"clap.audio-ports\0") {
        return ptr::addr_of!(AUDIO_PORTS).cast();
    }
    if streq(id, b"clap.note-ports\0") && (instrument() || hears_midi() || sends_notes()) {
        return ptr::addr_of!(NOTE_PORTS).cast();
    }
    if streq(id, b"clap.params\0") {
        return ptr::addr_of!(PARAMS).cast();
    }
    if streq(id, b"clap.state\0") {
        return ptr::addr_of!(STATE).cast();
    }
    if streq(id, b"clap.latency\0") {
        return ptr::addr_of!(LATENCY).cast();
    }
    if streq(id, b"clap.tail\0") {
        return ptr::addr_of!(TAIL).cast();
    }
    if instrument() && streq(id, b"clap.voice-info\0") {
        return ptr::addr_of!(VOICE_INFO).cast();
    }
    if !instrument() && streq(id, b"clap.note-name\0") && !index().named.is_empty() {
        return ptr::addr_of!(NOTE_NAME).cast();
    }
    if streq(id, b"clap.remote-controls/2\0") && !index().pages.is_empty() {
        return ptr::addr_of!(REMOTE_CONTROLS).cast();
    }
    if has_gui() && streq(id, b"clap.gui\0") {
        return ptr::addr_of!(GUI).cast();
    }
    if has_gui() && streq(id, b"clap.webview/3\0") {
        return ptr::addr_of!(WEBVIEW).cast();
    }
    // its own presets loaded by a host (ext/preset-load.h; the draft id as hosts of CLAP 1.1 ask for it)
    if presets() > 0 && (streq(id, b"clap.preset-load/2\0") || streq(id, b"clap.preset-load.draft/2\0")) {
        return ptr::addr_of!(PRESET_LOAD).cast();
    }
    ptr::null()
}
