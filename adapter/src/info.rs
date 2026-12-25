// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! What a host asks of the plugin: latency, tail, voice-info, note-name.
#![allow(unused_imports)]

use crate::*;

// latency: none — every sample out belongs to the sample in
pub(crate) unsafe extern "C" fn latency_get(_p: *const clap_plugin) -> u32 {
    0
}
pub(crate) static LATENCY: clap_plugin_latency = clap_plugin_latency { get: latency_get };

/** How long it sounds on after its input or its last note ends, in samples — measured when it was built; endless when
 *  it may never fall silent (a feedback the patch keeps up). */
pub(crate) unsafe extern "C" fn tail_get(p: *const clap_plugin) -> u32 {
    let seconds = cfg_f64(288);
    if !(seconds >= 0.0) {
        return u32::MAX;
    }
    let samples = libm::ceil(seconds * ptr::addr_of!((*inst_at(p)).sample_rate).read());
    if samples >= u32::MAX as f64 { u32::MAX } else { samples as u32 }
}
pub(crate) static TAIL: clap_plugin_tail = clap_plugin_tail { get: tail_get };

// voice-info (ext/voice-info.h): an instrument's voices, all of them usable — what a host's polyphonic modulation follows
// (one voice: the host maps its modulation globally). Overlapping notes are not claimed: a note's end finds its voice by
// channel and key, not by note_id.
#[repr(C)]
pub struct clap_voice_info {
    pub(crate) voice_count: u32,
    pub(crate) voice_capacity: u32,
    pub(crate) flags: u64,
}
#[repr(C)]
pub struct clap_plugin_voice_info {
    pub(crate) get: unsafe extern "C" fn(*const clap_plugin, *mut clap_voice_info) -> bool,
}
pub(crate) unsafe extern "C" fn voice_info_get(_p: *const clap_plugin, info: *mut clap_voice_info) -> bool {
    let n = voices() as u32;
    *info = clap_voice_info { voice_count: n, voice_capacity: n, flags: 0 };
    true
}
pub(crate) static VOICE_INFO: clap_plugin_voice_info = clap_plugin_voice_info { get: voice_info_get };

// note-name (ext/note-name.h): a patch without voices names the keys its controls are bound to (`[midi:key N]`,
// `[midi:keyon N]`, `[midi:keyoff N]`) by the control's label — a drum patch shows "kick" where a host showed C1. A key
// bound twice (its keyon and its keyoff) is named once, by the first of them in the params' order.
#[repr(C)]
pub struct clap_note_name {
    pub(crate) name: [c_char; 256],
    pub(crate) port: i16,
    pub(crate) key: i16,
    pub(crate) channel: i16,
}
#[repr(C)]
pub struct clap_plugin_note_name {
    pub(crate) count: unsafe extern "C" fn(*const clap_plugin) -> u32,
    pub(crate) get: unsafe extern "C" fn(*const clap_plugin, u32, *mut clap_note_name) -> bool,
}
/** The key and channel (flags' bits 8..15 key + 1, 16..23 channel 0 any / 1..16) a param is bound to by a key tag. */
pub(crate) unsafe fn key_binding(i: usize) -> Option<(u32, u32)> {
    let flags = heard_flags(i);
    let (n, ch, which) = ((flags >> 8) & 0xFF, (flags >> 16) & 0xFF, (flags >> 24) & 3);
    if which != CTRL && n != 0 { Some((n - 1, ch)) } else { None }
}
/** The named keys, found once (make_index): for each key and channel bound, the first param bound to it — in the
 *  params' order (a key, 0..127, and a channel, 0 any or 1..16: the build refuses others). None: no room. */
pub(crate) unsafe fn make_named() -> Option<&'static [u32]> {
    // (a bit each key and channel: 128 × 17)
    let first = |i: usize, seen: &mut [u64; 34]| -> bool {
        let Some((key, ch)) = key_binding(i) else { return false };
        let b = (key as usize % 128) * 17 + (ch as usize % 17);
        let new = seen[b / 64] & (1 << (b % 64)) == 0;
        seen[b / 64] |= 1 << (b % 64);
        new
    };
    let (mut seen, mut count, mut i) = ([0u64; 34], 0, 0);
    while i < params() {
        count += first(i, &mut seen) as usize;
        i += 1;
    }
    let named = zeroed::<u32>(count)?;
    let (mut seen, mut k, mut i) = ([0u64; 34], 0, 0);
    while i < params() {
        if first(i, &mut seen) {
            named[k] = i as u32;
            k += 1;
        }
        i += 1;
    }
    Some(named)
}
pub(crate) unsafe extern "C" fn note_name_count(_p: *const clap_plugin) -> u32 {
    crate::index().named.len() as u32
}
pub(crate) unsafe extern "C" fn note_name_get(_p: *const clap_plugin, index: u32, out: *mut clap_note_name) -> bool {
    let Some(&i) = crate::index().named.get(index as usize) else { return false };
    let i = i as usize;
    let (key, ch) = key_binding(i).unwrap();
    copy_text((*out).name.as_mut_ptr(), 256, cfg(param(i) + 40), 32);
    (*out).port = 0;
    (*out).key = key as i16;
    (*out).channel = if ch == 0 { -1 } else { ch as i16 - 1 };
    true
}
pub(crate) static NOTE_NAME: clap_plugin_note_name = clap_plugin_note_name { count: note_name_count, get: note_name_get };
