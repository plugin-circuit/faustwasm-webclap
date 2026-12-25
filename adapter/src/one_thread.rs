// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The two sides of an instance - the main thread's calls and the audio thread's - where one thread plays both: they
//! never run at once, and everything lies in `Inst`. (The threaded build's: two_threads.rs, the same names.)

use crate::*;

/** What the main thread's calls work on. */
pub(crate) type Front = Inst;
/** The instance a host's plugin pointer is, for the main thread's calls. */
pub(crate) unsafe fn front<'a>(p: *const clap_plugin) -> &'a mut Front {
    inst(p)
}
pub(crate) unsafe fn inst_at(p: *const clap_plugin) -> *mut Inst {
    p as *mut Inst
}
/** The pointer a new instance's host is given. */
pub(crate) unsafe fn plugin_of(at: *mut Inst) -> *const clap_plugin {
    ptr::addr_of!((*at).plugin)
}
/** The instance's memory given back. */
pub(crate) unsafe fn free_inst(p: *const clap_plugin) {
    free(inst(p).told.as_mut_ptr().cast());
    free(p as *mut c_void);
}

/** A value for each param. */
pub(crate) struct Values(&'static mut [f64]);
impl Values {
    pub(crate) unsafe fn new(n: usize) -> Option<Values> {
        zeroed(n).map(Values)
    }
    pub(crate) fn get(&self, i: usize) -> f64 {
        self.0[i]
    }
    pub(crate) fn set(&mut self, i: usize, value: f64) {
        self.0[i] = value;
    }
    pub(crate) fn memory(&self) -> *mut c_void {
        self.0.as_ptr() as *mut c_void
    }
}

/** A control's value as the main thread's calls see it. */
pub(crate) unsafe fn value_of(s: &Front, i: usize) -> f64 {
    s.values.get(i)
}
/** Whether it plays, its tempo and its beat, as the page is told them. */
pub(crate) unsafe fn transport_of(s: &Front) -> (bool, f64, f64) {
    (s.playing, s.transport_bpm, s.transport_beat)
}
pub(crate) unsafe fn share_transport(_s: &Inst) {}

// a state or a preset loaded: each value applied at once
pub(crate) unsafe fn begin_load(_s: &mut Front) {}
pub(crate) unsafe fn load(s: &mut Front, i: usize, value: f64) {
    apply(s, i, value);
}
pub(crate) unsafe fn end_load(_s: &mut Front) {}
pub(crate) unsafe fn take_load(_s: &mut Inst) {}

// what the page did, in its order (Inst's pending)
pub(crate) unsafe fn pending_full(s: &Front) -> bool {
    s.pending_n >= MAX_PENDING
}
/** The last thing the page did was a value of the same param: this one in its place. */
pub(crate) unsafe fn replace_pending(s: &mut Front, index: usize, value: f64) -> bool {
    if s.pending_n > 0 {
        let last = &mut s.pending[s.pending_n - 1];
        if last.kind == EV_PARAM_VALUE && last.index == index {
            last.value = value;
            return true;
        }
    }
    false
}
pub(crate) unsafe fn add_pending(s: &mut Front, p: Pending) {
    s.pending[s.pending_n] = p;
    s.pending_n += 1;
}
pub(crate) unsafe fn drop_pending_values(s: &mut Front) {
    let mut kept = 0;
    let mut i = 0;
    while i < s.pending_n {
        if s.pending[i].kind != EV_PARAM_VALUE {
            s.pending[kept] = s.pending[i];
            kept += 1;
        }
        i += 1;
    }
    s.pending_n = kept;
}
/** The `k`th thing the page did since the last time; None after the last - they are done with then. */
pub(crate) unsafe fn next_pending(s: &mut Inst, k: usize) -> Option<Pending> {
    if k < s.pending_n {
        return Some(s.pending[k]);
    }
    s.pending_n = 0;
    None
}

/** A note of the page's queued; false with the queue full. */
pub(crate) unsafe fn add_page_note(s: &mut Front, n: PageNote) -> bool {
    if s.page_notes_n >= MAX_PAGE_NOTES {
        return false;
    }
    s.page_notes[s.page_notes_n] = n;
    s.page_notes_n += 1;
    true
}
pub(crate) unsafe fn add_page_off(s: &mut Front, key: i32) {
    put(&mut s.page_offs, key, true);
}
/** What the page holds let go; whether there is any. */
pub(crate) unsafe fn release_page_held(s: &mut Front) -> bool {
    s.page_offs[0] |= s.page_held[0];
    s.page_offs[1] |= s.page_held[1];
    (s.page_offs[0] | s.page_offs[1]) != 0
}
pub(crate) unsafe fn forget_page_notes(s: &mut Inst) {
    s.page_notes_n = 0;
    s.page_held = [0; 2];
    s.page_offs = [0; 2];
}
/** The page's notes to play now, `each` (the key, on or off, the velocity) in their order. A release of a key struck in
 *  this same block waits for the next one, with what came after it - a tap shorter than the time between two blocks still
 *  sounds (its gate seen for a block). The releases that came with the queue full, after the queue. */
pub(crate) unsafe fn take_page_notes(s: &mut Inst, each: impl Fn(&mut Inst, PageNote)) {
    let mut struck = [0u64; 2];
    let mut k = 0;
    while k < s.page_notes_n {
        let n = s.page_notes[k];
        if !n.on && has(&struck, n.key) {
            break;
        }
        if n.on {
            put(&mut struck, n.key, true);
        }
        put(&mut s.page_held, n.key, n.on);
        each(s, n);
        k += 1;
    }
    let left = s.page_notes_n - k;
    let mut i = 0;
    while i < left {
        s.page_notes[i] = s.page_notes[k + i];
        i += 1;
    }
    s.page_notes_n = left;
    if left > 0 {
        return;
    }
    let mut key = 0;
    while key < 128 {
        if has(&s.page_offs, key) && !has(&struck, key) {
            put(&mut s.page_offs, key, false);
            put(&mut s.page_held, key, false);
            each(s, PageNote { key, velocity: 0.0, on: false });
        }
        key += 1;
    }
}
