// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The patch, as it is written in (little endian).
#![allow(unused_imports)]

use crate::*;

// 0 magic[8] | 8 flags (1: an instrument, 2: a note output port each channel sent on — declare instrument names one a
//   channel; bits 8..23: the preset it starts with, its number + 1 — 0: none) | 12 faust_size | 16 effect_size | 20 voices | 24 the host's input channels
//   (an effect: the patch's inputs; an instrument: its effect's last inputs, past the voice's own outputs) | 28 faust_out | 32 out
// 36 freq | 40 gain | 44 gate | 48 menus u32, 52 their table u32 | 56 key | 60 vel  (indices in the "faust" module, NONE when absent)
// 64 params | 68 id[64] | 132 name[64] | 196 vendor[64] | 260 version[16] | 276 presets u32, 280 their table u32
// 284 gui u32 (1: the package carries a GUI — clap.gui + clap.webview) | 288 tail f64 (seconds; < 0: endless)
// 296 gui width u32 | 300 gui height u32 | 304 the description u32 (its text's offset, after the presets' table; 0: none)
// 308 samples u32, 312 their length u32 — the segment of the patch's soundfiles (faustwasm-webclap samples.ts; 0, 0 without)
// 316 the patch's MIDI channel u32 ([midichannel:N]: 1..16; 0 every channel)
// 320 freq[128] f64 — each MIDI key's frequency as faustwasm computes it (its pow, not ours: the same last bit)
// 1344 tables u32, 1348 their length u32 — the segment the build appends to the module (faustwasm-webclap
//      plugin.ts configure): the config goes on there, at offset CFG_LEN — an offset at or past it lies in the tables
// 1352 (CFG_PARAMS, the tables' start) params × { 0 target u32 (0 "faust", 1 "effect"), 4 index u32, 8 min f64, 16 max f64, 24 init f64, 32 step f64,
//                40 name[32], 72 unit[16], 88 flags u32 (1 stepped, PARAM_OUTPUT a bargraph, PARAM_HIDDEN [hidden:1]),
//                92 clap id u32 (a hash of its Faust path: stable), 96 module[64] (the group it lies in; `a/b` where two groups share a name) }
//                — the controls, then the bargraphs: no CLAP params, told the page only (a bargraph's target: 0 "faust",
//                read from voice 0, 1 "effect" — as faustwasm reads a poly patch's output from its effect, else voice 0)
// the menus' table (config 52, an offset in the config): menus × { 0 param u32 (its place above), 8 value f64, 16 label[24] }
// — a control's named values (`[style:menu{…}]`, `[style:radio{…}]`)
// (the block holds only what every plugin has; the tables are as long as the patch needs: no most controls)
pub const CFG_LEN: usize = 1352;
pub(crate) const CFG_TABLES: usize = 1344;
pub(crate) const CFG_FREQ: usize = 320;
pub(crate) const CFG_PARAMS: usize = CFG_LEN;
pub(crate) const CFG_PARAM: usize = 160;
pub(crate) const CFG_MENU: usize = 40;
pub(crate) const NONE: u32 = u32::MAX;
pub(crate) const MAX_VOICES: usize = 32;
pub(crate) const MAX_CH: usize = 8;
/** faustwasm's VOICE_STOP_LEVEL: a released voice whose RMS over a block falls below it (-90 dB) is free. */
pub(crate) const STOP_LEVEL: f64 = 3162e-8;

#[no_mangle]
pub static mut FAUSTWASM_WEBCLAP_CONFIG: [u8; CFG_LEN] = {
    let mut a = [0xAAu8; CFG_LEN];
    let m = *b"FAUSTWC2";
    let mut i = 0;
    while i < 8 {
        a[i] = m[i];
        i += 1;
    }
    a
};

/** The config's byte at `off`: in the block, or past it in the tables. */
pub(crate) unsafe fn cfg(off: usize) -> *const u8 {
    if off < CFG_LEN {
        ptr::addr_of!(FAUSTWASM_WEBCLAP_CONFIG).cast::<u8>().add(off)
    } else {
        (tables_at() + (off - CFG_LEN)) as *const u8
    }
}
/** Where the tables begin — read from the block once (its reads are volatile: the build writes them after the compiler). */
static mut TABLES_AT: usize = 0;
unsafe fn tables_at() -> usize {
    if TABLES_AT == 0 {
        TABLES_AT = block_u32(CFG_TABLES) as usize;
    }
    TABLES_AT
}
/** Where the config ends: the block and its tables. */
pub(crate) unsafe fn cfg_end() -> usize {
    CFG_LEN + block_u32(CFG_TABLES + 4) as usize
}
/** The tables' span in memory: where they begin and where they end (0, 0 before a build wrote them). */
#[cfg(not(feature = "threads"))]
pub(crate) unsafe fn tables_span() -> (usize, usize) {
    let at = block_u32(CFG_TABLES) as usize;
    (at, at + block_u32(CFG_TABLES + 4) as usize)
}
unsafe fn block_u32(off: usize) -> u32 {
    let at = ptr::addr_of!(FAUSTWASM_WEBCLAP_CONFIG).cast::<u8>().add(off);
    let mut b = [0u8; 4];
    let mut i = 0;
    while i < 4 {
        b[i] = ptr::read_volatile(at.add(i));
        i += 1;
    }
    u32::from_le_bytes(b)
}
pub(crate) unsafe fn cfg_u32(off: usize) -> u32 {
    // (a field lies whole in the block or whole in the tables: its start says where — the tables are memory the
    // compiler knows nothing of, read as it is; the block, volatile)
    if off >= CFG_LEN {
        return u32::from_le(ptr::read_unaligned(cfg(off).cast::<u32>()));
    }
    block_u32(off)
}
pub(crate) unsafe fn cfg_f64(off: usize) -> f64 {
    f64::from_bits(cfg_u32(off) as u64 | (cfg_u32(off + 4) as u64) << 32)
}
/** Whether a note effect sends each channel on a port of its own (config flag 2: `declare instrument` names an
 *  instrument a channel — the website plays each port on its own); else every note goes out on its one port, its
 *  channel in the note, as a DAW routes them. */
pub(crate) unsafe fn ports_by_channel() -> bool {
    cfg_u32(8) & 2 != 0
}
pub(crate) unsafe fn instrument() -> bool {
    cfg_u32(8) & 1 != 0
}
pub(crate) unsafe fn params() -> usize {
    (cfg_u32(64) as usize).min((cfg_end() - CFG_PARAMS) / CFG_PARAM)
}
pub(crate) unsafe fn voices() -> usize {
    if instrument() { (cfg_u32(20) as usize).clamp(1, MAX_VOICES) } else { 1 }
}
pub(crate) unsafe fn faust_in() -> usize {
    (cfg_u32(24) as usize).min(MAX_CH)
}
pub(crate) unsafe fn faust_out() -> usize {
    (cfg_u32(28) as usize).clamp(1, MAX_CH)
}
pub(crate) unsafe fn out_channels() -> usize {
    (cfg_u32(32) as usize).clamp(1, MAX_CH)
}
pub(crate) unsafe fn param(i: usize) -> usize {
    CFG_PARAMS + i * CFG_PARAM
}
pub(crate) unsafe fn param_id(i: usize) -> u32 {
    cfg_u32(param(i) + 92)
}
/** The params by what they are, found once — the config is the module's, every instance's the same. What runs each
 *  block, each event and each host's question goes through these, not through all the params (a sequencer has tens of
 *  thousands: each block over all of them took most of its time). */
pub(crate) struct Index {
    /** The bargraphs' places. */
    pub(crate) outs: &'static [u32],
    /** The places of the controls that listen to MIDI or the transport (a key, a ctrl, the pitch wheel, a sync tag). */
    pub(crate) heard: &'static [u32],
    /** The controls' places in CLAP's order (its param index: the config's params, the bargraphs left out). */
    pub(crate) controls: &'static [u32],
    /** Each control's CLAP id and place, by id. */
    pub(crate) by_id: &'static [(u32, u32)],
    /** The CLAP channels the bargraphs send notes or control changes on, a bit each: a note output port each (note_port_of). */
    pub(crate) channels: u16,
    /** The controls on a remote-controls page, by group; the pages (make_pages). */
    pub(crate) members: &'static [u32],
    pub(crate) pages: &'static [Page],
    /** The params that name a key, the first bound to each (make_named). */
    pub(crate) named: &'static [u32],
    /** Where the start preset's values lie in the config (presets.rs start_preset); 0: it has none. */
    pub(crate) start: usize,
}
static mut INDEX: Index = Index { outs: &[], heard: &[], controls: &[], by_id: &[], channels: 0, members: &[], pages: &[], named: &[], start: 0 };
static mut INDEXED: bool = false;
/** The index — made by the first instance (`make_index`: an instance is made only when it could be). */
pub(crate) unsafe fn index() -> &'static Index {
    &*ptr::addr_of!(INDEX)
}
/** Find the params once; false when the memory has no room for the lists. */
pub(crate) unsafe fn make_index() -> bool {
    if INDEXED {
        return true;
    }
    let n = params();
    let (mut outs, mut heard, mut controls) = (0, 0, 0);
    let mut i = 0;
    while i < n {
        if is_output(i) {
            outs += 1;
        } else {
            controls += 1;
            heard += listens(i) as usize;
        }
        i += 1;
    }
    let (Some(o), Some(h), Some(c), Some(b)) = (zeroed::<u32>(outs), zeroed::<u32>(heard), zeroed::<u32>(controls), zeroed::<(u32, u32)>(controls)) else {
        return false;
    };
    let (mut ko, mut kh, mut kc, mut channels) = (0, 0, 0, 0u16);
    let mut i = 0;
    while i < n {
        if is_output(i) {
            o[ko] = i as u32;
            ko += 1;
            // (an instrument's key and control bargraphs are played by its own voices: no note output)
            if !instrument() {
                if let Some((_, channel, _)) = sent_key(i) {
                    channels |= 1 << channel;
                } else if let Some((_, channel)) = sent_ctrl(i) {
                    channels |= 1 << channel;
                }
            }
        } else {
            if listens(i) {
                h[kh] = i as u32;
                kh += 1;
            }
            c[kc] = i as u32;
            b[kc] = (param_id(i), i as u32);
            kc += 1;
        }
        i += 1;
    }
    b.sort_unstable_by_key(|e| e.0);
    let (Some((members, pages)), Some(named)) = (make_pages(), make_named()) else {
        return false;
    };
    let start = start_preset().map_or(0, |k| preset_at(k) + PRESET_NAME);
    INDEX = Index { outs: o, heard: h, controls: c, by_id: b, channels, members, pages, named, start };
    INDEXED = true;
    true
}
/** Whether control `i` listens to MIDI or the transport: a key or a ctrl (bits 8..15), the pitch wheel, a sync tag. */
unsafe fn listens(i: usize) -> bool {
    cfg_u32(param(i) + 88) & (0xFF00 | PITCHWHEEL | SYNC_START | SYNC_STOP | SYNC_CLOCK | SYNC_SONGPOS) != 0
}
/** A control by its CLAP id — its place in the config; usize::MAX when there is none — a bargraph is none: it is no param (CLAP's params are the host's to control, params.h),
 *  only the page is told its value). */
pub(crate) unsafe fn index_of(id: u32) -> usize {
    let by_id = index().by_id;
    match by_id.binary_search_by_key(&id, |e| e.0) {
        Ok(k) => by_id[k].1 as usize,
        Err(_) => usize::MAX,
    }
}
pub(crate) unsafe fn has_gui() -> bool {
    cfg_u32(284) & 1 != 0
}
