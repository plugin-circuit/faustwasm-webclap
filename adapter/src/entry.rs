// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! Factory and entry.
#![allow(unused_imports)]

use crate::*;

pub(crate) unsafe extern "C" fn factory_count(_f: *const clap_plugin_factory) -> u32 {
    1
}
pub(crate) unsafe extern "C" fn factory_descriptor(_f: *const clap_plugin_factory, index: u32) -> *const clap_plugin_descriptor {
    if index == 0 { ptr::addr_of!(DESCRIPTOR) } else { ptr::null() }
}
/** A new instance for each call — a host makes as many of the plugin as it has tracks of it. */
pub(crate) unsafe extern "C" fn factory_create(_f: *const clap_plugin_factory, host: *const c_void, id: *const c_char) -> *const clap_plugin {
    let mine = cfg(68);
    let mut i = 0;
    loop {
        let c = ptr::read_volatile(mine.add(i));
        if c != *id.add(i) as u8 {
            return ptr::null();
        }
        if c == 0 {
            break;
        }
        i += 1;
    }
    // (the params found once, for every instance; its params' values and what it tells the page: as many as the patch has)
    if !make_index() {
        return ptr::null();
    }
    let n = params();
    let (Some(values), Some(mods), Some(moved), Some(told)) = (Values::new(n), Values::new(n), zeroed::<u64>(n.div_ceil(64)), zeroed::<u8>(TOLD_HEAD + n * TOLD_PARAM)) else {
        return ptr::null();
    };
    let at = malloc(core::mem::size_of::<Inst>()) as *mut Inst;
    if at.is_null() {
        for p in [values.memory(), mods.memory(), moved.as_mut_ptr().cast(), told.as_mut_ptr().cast::<c_void>()] {
            free(p);
        }
        return ptr::null();
    }
    #[cfg(feature = "threads")]
    let Some(handle) = make_front(host as *const clap_host, values, mods, told) else {
        return ptr::null();
    };
    // (all of it written at once: its functions, its voices free, the rate and tempo a host starts from)
    at.write(Inst {
        #[cfg(not(feature = "threads"))]
        plugin: clap_plugin { desc: ptr::addr_of!(DESCRIPTOR), plugin_data: at.cast(), ..PLUGIN_FNS },
        #[cfg(not(feature = "threads"))]
        host: host as *const clap_host,
        #[cfg(feature = "threads")]
        handle,
        #[cfg(feature = "threads")]
        shared: shared_of(handle),
        #[cfg(feature = "threads")]
        page_due: [0; 128],
        #[cfg(feature = "threads")]
        listens: 0.0,
        voices: [SILENT; MAX_VOICES],
        effect: 0,
        values,
        mods,
        date: 0,
        max_frames: 0,
        in_: [0; MAX_CH],
        temp: [0; MAX_CH],
        mix: [0; MAX_CH],
        out: [0; MAX_CH],
        in_ptrs: [0; MAX_CH],
        temp_ptrs: [0; MAX_CH],
        mix_ptrs: [0; MAX_CH],
        out_ptrs: [0; MAX_CH],
        playing: false,
        sample_rate: 48000.0,
        #[cfg(not(feature = "threads"))]
        pending: [Pending { kind: 0, index: 0, value: 0.0 }; MAX_PENDING],
        moved,
        #[cfg(not(feature = "threads"))]
        pending_n: 0,
        #[cfg(not(feature = "threads"))]
        page_notes: [PageNote { key: 0, velocity: 0.0, on: false }; MAX_PAGE_NOTES],
        #[cfg(not(feature = "threads"))]
        page_notes_n: 0,
        #[cfg(not(feature = "threads"))]
        page_held: [0; 2],
        #[cfg(not(feature = "threads"))]
        page_offs: [0; 2],
        has_clock: false,
        clock_wait: 0.0,
        clock_state: false,
        effect_changes: [(0, 0, 0.0); EFFECT_QUEUE],
        effect_changes_n: 0,
        in_voices: false,
        voices_at: 0,
        transport_bpm: 120.0,
        transport_beat: 0.0,
        has_songpos: false,
        samples: 0.0,
        pos_at: 0.0,
        pos_beat: 0.0,
        pos_known: false,
        ctrls_sent: false,
        next_tick: 0.0,
        #[cfg(not(feature = "threads"))]
        told,
        sleeps: false,
        quiet_for: 0.0,
        #[cfg(not(feature = "threads"))]
        gui_w: 0,
        #[cfg(not(feature = "threads"))]
        gui_h: 0,
    });
    plugin_of(at)
}
pub(crate) static FACTORY: clap_plugin_factory = clap_plugin_factory {
    get_plugin_count: factory_count,
    get_plugin_descriptor: factory_descriptor,
    create_plugin: factory_create,
};
