// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The two sides of an instance - the main thread's calls and the audio thread's - where they run at once, each on its
//! own WebAssembly instance of the module over one shared memory (the threaded build; else one_thread.rs, the same names).
//!
//! `Inst` is the audio side's alone: the Faust modules' memory, the voices, the clock. `Front` is the main side's alone.
//! What both touch is `Shared`, atomics only: neither side waits for the other, and the audio side takes no lock,
//! allocates nothing and calls nothing of the system.
//!   main -> audio: a load (a state, a preset) as a whole; what the page did and the notes it played, a queue each of one
//!                  writer and one reader; the releases that found it full, counted a key
//!   audio -> main: each param's value and modulation (Values, written by the audio side only); the transport; the
//!                  output's levels and waveform (scope.rs)
//! CLAP calls init, activate, deactivate, destroy and an inactive plugin's flush while nothing processes: they are the
//! audio side's here, whichever thread they come on.

use crate::*;
use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU64, AtomicU8, Ordering::*};

/** What a host's plugin pointer points to. */
#[repr(C)]
struct Handle {
    /** Read only once it is made (plugin_data: the audio side's Inst). */
    plugin: clap_plugin,
    front: Front,
}
/** The main side's own. */
pub(crate) struct Front {
    pub(crate) host: *const clap_host,
    pub(crate) values: Values,
    pub(crate) mods: Values,
    pub(crate) told: &'static mut [u8],
    pub(crate) gui_w: u32,
    pub(crate) gui_h: u32,
    /** The keys the page holds (struck, not yet let go), a bit each. */
    page_held: [u64; 2],
    /** The load written last: its number, and its buffer of the two. */
    load: i32,
    buffer: usize,
    /** The answer to the page's question for the sound (tell_sound). */
    told_sound: &'static mut [u8],
    shared: &'static Shared,
}
struct Slot {
    kind: AtomicU32,
    index: AtomicU32,
    value: AtomicU64,
}
/** One writer (the main side) and one reader (the audio side): `written` and `read` count on, a slot is their rest. */
struct Queue<const N: usize> {
    slots: [Slot; N],
    written: AtomicU32,
    read: AtomicU32,
}
impl<const N: usize> Queue<N> {
    fn full(&self) -> bool {
        self.written.load(Relaxed).wrapping_sub(self.read.load(Acquire)) >= N as u32
    }
    fn at(&self, k: u32) -> &Slot {
        &self.slots[k as usize % N]
    }
    fn add(&self, kind: u32, index: u32, value: u64) {
        let k = self.written.load(Relaxed);
        let slot = self.at(k);
        slot.kind.store(kind, Relaxed);
        slot.index.store(index, Relaxed);
        slot.value.store(value, Relaxed);
        self.written.store(k.wrapping_add(1), Release);
    }
}
/** A state's or a preset's values: `given` 1 where it has one. Its number counts on with each load. */
struct Load {
    number: AtomicI32,
    given: &'static [AtomicU8],
    values: Values,
}
pub(crate) struct Shared {
    playing: AtomicU32,
    bpm: AtomicU64,
    beat: AtomicU64,
    pending: Queue<MAX_PENDING>,
    notes: Queue<MAX_PAGE_NOTES>,
    /** The page's releases that found `notes` full, how many of each key (a bit a key made two one: a note hung). */
    page_offs: [AtomicU32; 128],
    loads: [Load; 2],
    /** The buffer (1, 2) of a load the audio side has not taken yet; 0: none. */
    load: AtomicU32,
    /** The number of the last load the audio side has applied. */
    loaded: AtomicI32,
    pub(crate) scope: Scope,
}
/** A queued value that is taken, or behind a preset: no number (a NaN) the page's messages hold. */
const TAKEN: u64 = u64::MAX;

pub(crate) unsafe fn front<'a>(p: *const clap_plugin) -> &'a mut Front {
    &mut *ptr::addr_of_mut!((*(p as *mut Handle)).front)
}
pub(crate) unsafe fn inst_at(p: *const clap_plugin) -> *mut Inst {
    (*p).plugin_data.cast()
}
/** What of an instance is not `Inst`: made before it. None: no room. */
pub(crate) unsafe fn make_front(host: *const clap_host, values: Values, mods: Values, told: &'static mut [u8]) -> Option<*mut c_void> {
    let n = params();
    let handle = malloc(core::mem::size_of::<Handle>()) as *mut Handle;
    // (all zero: the queues empty, no load)
    let shared = zeroed::<Shared>(1).map(|s| s.as_mut_ptr());
    let load = || Some(Load { number: AtomicI32::new(0), given: &*(zeroed::<u8>(n)? as *mut [u8] as *const [AtomicU8]), values: Values::new(n)? });
    let (Some(shared), Some(a), Some(b), false) = (shared, load(), load(), handle.is_null()) else { return None };
    let scope = Scope::new()?;
    let told_sound = zeroed::<u8>(scope.told())?;
    ptr::addr_of_mut!((*shared).loads).write([a, b]);
    ptr::addr_of_mut!((*shared).scope).write(scope);
    handle.write(Handle {
        plugin: PLUGIN_FNS,
        front: Front { host, values, mods, told, gui_w: 0, gui_h: 0, page_held: [0; 2], load: 0, buffer: 0, told_sound, shared: &*shared },
    });
    Some(handle.cast())
}
pub(crate) unsafe fn shared_of(handle: *mut c_void) -> &'static Shared {
    (*(handle as *mut Handle)).front.shared
}
pub(crate) unsafe fn scope_of(s: &mut Front) -> (&'static Scope, &mut [u8]) {
    (&s.shared.scope, &mut *s.told_sound)
}
pub(crate) unsafe fn plugin_of(at: *mut Inst) -> *const clap_plugin {
    let handle = (*at).handle as *mut Handle;
    (*handle).plugin = clap_plugin { desc: ptr::addr_of!(DESCRIPTOR), plugin_data: at.cast(), ..PLUGIN_FNS };
    share_transport(&*at);
    handle.cast()
}
pub(crate) unsafe fn free_inst(p: *const clap_plugin) {
    let f = front(p);
    free(f.told.as_mut_ptr().cast());
    free(f.told_sound.as_mut_ptr().cast());
    free(f.shared.scope.memory());
    for l in &f.shared.loads {
        free(l.given.as_ptr() as *mut c_void);
        free(l.values.memory());
    }
    free(f.shared as *const Shared as *mut c_void);
    free(inst_at(p).cast());
    free(p as *mut c_void);
}

/** A value for each param, written by one side (the audio side; a load's by the main side) and read by both. */
#[derive(Clone, Copy)]
pub(crate) struct Values(&'static [AtomicU64]);
impl Values {
    pub(crate) unsafe fn new(n: usize) -> Option<Values> {
        zeroed::<u64>(n).map(|v| Values(&*(v as *mut [u64] as *const [AtomicU64])))
    }
    pub(crate) fn get(&self, i: usize) -> f64 {
        f64::from_bits(self.0[i].load(Relaxed))
    }
    pub(crate) fn set(&self, i: usize, value: f64) {
        self.0[i].store(value.to_bits(), Relaxed);
    }
    pub(crate) fn memory(&self) -> *mut c_void {
        self.0.as_ptr() as *mut c_void
    }
}

/** A control's value as the main side sees it: a load's from the moment it is loaded, though the audio side takes it at
 *  its next block (a host reads the values and saves the state right after) - else as the audio side has it. */
pub(crate) unsafe fn value_of(s: &Front, i: usize) -> f64 {
    let loaded = s.shared.loaded.load(Acquire);
    // (the newer load first: the one before it may still be being applied)
    for b in [s.buffer, 1 - s.buffer] {
        let l = &s.shared.loads[b];
        if l.number.load(Relaxed).wrapping_sub(loaded) > 0 && l.given[i].load(Relaxed) != 0 {
            return l.values.get(i);
        }
    }
    s.values.get(i)
}
pub(crate) unsafe fn transport_of(s: &Front) -> (bool, f64, f64) {
    let t = s.shared;
    (t.playing.load(Relaxed) != 0, f64::from_bits(t.bpm.load(Relaxed)), f64::from_bits(t.beat.load(Relaxed)))
}
pub(crate) unsafe fn share_transport(s: &Inst) {
    s.shared.playing.store(s.playing as u32, Relaxed);
    s.shared.bpm.store(s.transport_bpm.to_bits(), Relaxed);
    s.shared.beat.store(s.transport_beat.to_bits(), Relaxed);
}

/** A load begins. One the audio side has not taken yet is taken back and written on (its values stand where the new one
 *  gives none); else the other buffer is free: the audio side was done with it before it took the last one. */
pub(crate) unsafe fn begin_load(s: &mut Front) {
    if s.shared.load.swap(0, AcqRel) == 0 {
        s.buffer = 1 - s.buffer;
        for g in s.shared.loads[s.buffer].given {
            g.store(0, Relaxed);
        }
    }
    s.load = s.load.wrapping_add(1);
    s.shared.loads[s.buffer].number.store(s.load, Relaxed);
}
pub(crate) unsafe fn load(s: &mut Front, i: usize, value: f64) {
    if !is_output(i) {
        let l = &s.shared.loads[s.buffer];
        l.values.set(i, value);
        l.given[i].store(1, Relaxed);
    }
}
pub(crate) unsafe fn end_load(s: &mut Front) {
    s.shared.load.store(s.buffer as u32 + 1, Release);
}
/** The load since the last block, all of it - before anything else of the block, as it came before it. */
pub(crate) unsafe fn take_load(s: &mut Inst) {
    let shared = s.shared;
    if shared.load.load(Relaxed) == 0 {
        return;
    }
    let b = shared.load.swap(0, AcqRel);
    if b == 0 {
        return;
    }
    let l = &shared.loads[b as usize - 1];
    let mut i = 0;
    while i < l.given.len() {
        if l.given[i].load(Relaxed) != 0 {
            apply(s, i, l.values.get(i));
        }
        i += 1;
    }
    shared.loaded.store(l.number.load(Relaxed), Release);
}

pub(crate) unsafe fn pending_full(s: &Front) -> bool {
    s.shared.pending.full()
}
pub(crate) unsafe fn replace_pending(s: &mut Front, index: usize, value: f64) -> bool {
    let q = &s.shared.pending;
    let last = q.at(q.written.load(Relaxed).wrapping_sub(1));
    if last.kind.load(Relaxed) != EV_PARAM_VALUE as u32 || last.index.load(Relaxed) != index as u32 {
        return false;
    }
    // (the audio side may take it meanwhile: then this value is one more)
    let was = last.value.load(Relaxed);
    was != TAKEN && last.value.compare_exchange(was, value.to_bits(), Relaxed, Relaxed).is_ok()
}
pub(crate) unsafe fn add_pending(s: &mut Front, p: Pending) {
    s.shared.pending.add(p.kind as u32, p.index as u32, p.value.to_bits());
}
pub(crate) unsafe fn drop_pending_values(s: &mut Front) {
    let q = &s.shared.pending;
    let (mut k, end) = (q.read.load(Acquire), q.written.load(Relaxed));
    while k != end {
        q.at(k).value.store(TAKEN, Relaxed);
        k = k.wrapping_add(1);
    }
}
/** The next thing the page did (at most a queue of them a block); None: no more. */
pub(crate) unsafe fn next_pending(s: &mut Inst, k: usize) -> Option<Pending> {
    let q = &s.shared.pending;
    let mut at = q.read.load(Relaxed);
    while k < MAX_PENDING && at != q.written.load(Acquire) {
        let slot = q.at(at);
        let p = Pending { kind: slot.kind.load(Relaxed) as u16, index: slot.index.load(Relaxed) as usize, value: 0.0 };
        let value = slot.value.swap(TAKEN, Relaxed);
        at = at.wrapping_add(1);
        q.read.store(at, Release);
        // (a value dropped for a preset is none; a gesture has none)
        if p.kind != EV_PARAM_VALUE || value != TAKEN {
            return Some(Pending { value: f64::from_bits(value), ..p });
        }
    }
    None
}

pub(crate) unsafe fn add_page_note(s: &mut Front, n: PageNote) -> bool {
    if s.shared.notes.full() {
        return false;
    }
    put(&mut s.page_held, n.key, n.on);
    s.shared.notes.add(n.on as u32, n.key as u32, n.velocity.to_bits());
    true
}
pub(crate) unsafe fn add_page_off(s: &mut Front, key: i32) {
    put(&mut s.page_held, key, false);
    s.shared.page_offs[key as usize].fetch_add(1, Release);
}
pub(crate) unsafe fn release_page_held(s: &mut Front) -> bool {
    let held = core::mem::take(&mut s.page_held);
    let mut any = false;
    for (key, offs) in s.shared.page_offs.iter().enumerate() {
        any |= offs.fetch_add(has(&held, key as i32) as u32, Release) != 0;
    }
    any || held != [0; 2]
}
pub(crate) unsafe fn forget_page_notes(s: &mut Inst) {
    s.page_due = [0; 128];
    for offs in &s.shared.page_offs {
        offs.store(0, Relaxed);
    }
    let q = &s.shared.notes;
    q.read.store(q.written.load(Acquire), Release);
}
/** As one_thread.rs's. The releases beside the queue are read before it: a note struck before its release is then in it. */
pub(crate) unsafe fn take_page_notes(s: &mut Inst, each: impl Fn(&mut Inst, PageNote)) {
    let shared = s.shared;
    let mut due = 0;
    for (d, offs) in s.page_due.iter_mut().zip(&shared.page_offs) {
        if offs.load(Relaxed) != 0 {
            *d += offs.swap(0, AcqRel);
        }
        due |= *d;
    }
    let q = &shared.notes;
    let end = q.written.load(Acquire);
    let mut struck = [0u64; 2];
    let mut at = q.read.load(Relaxed);
    while at != end {
        let slot = q.at(at);
        let n = PageNote { key: slot.index.load(Relaxed) as i32, velocity: f64::from_bits(slot.value.load(Relaxed)), on: slot.kind.load(Relaxed) != 0 };
        if !n.on && has(&struck, n.key) {
            return;
        }
        if n.on {
            put(&mut struck, n.key, true);
        }
        each(s, n);
        at = at.wrapping_add(1);
        q.read.store(at, Release);
    }
    if due == 0 {
        return;
    }
    let mut key = 0;
    while key < 128 {
        while s.page_due[key as usize] != 0 && !has(&struck, key) {
            s.page_due[key as usize] -= 1;
            each(s, PageNote { key, velocity: 0.0, on: false });
        }
        key += 1;
    }
}

// ---- the audio instance as a thread of the module ----------------------------------------------------------------------
// A host makes a second instance of the module and lets it be a thread of it (its own stack, thread-local storage and
// pthread_self), without starting one - the thread-attach exports of plugin-circuit's wclap-bridge, ABI 1:
//   wclap_thread_prepare  a pthread created: the host's `wasi thread-spawn` keeps its start argument and starts nothing
//   wclap_thread_attach   on the second instance, with that argument: the first half of wasi-libc's wasi_thread_start
//   wasi_thread_start     (wasi-libc's own) ends it: the thread's main, which returns at once, then its exit
//   wclap_thread_join     cleans up after it
#[link(name = "c")]
extern "C" {
    pub(crate) fn malloc(size: usize) -> *mut c_void;
    pub(crate) fn free(p: *mut c_void);
    fn pthread_attr_init(attr: *mut Attr) -> i32;
    fn pthread_attr_setstacksize(attr: *mut Attr, size: usize) -> i32;
    fn pthread_attr_destroy(attr: *mut Attr) -> i32;
    fn pthread_create(thread: *mut usize, attr: *const Attr, main: extern "C" fn(*mut c_void) -> *mut c_void, arg: *mut c_void) -> i32;
    fn pthread_join(thread: usize, result: *mut *mut c_void) -> i32;
    fn __wasi_init_tp();
    fn __wasm_call_ctors();
}
/** wasi-libc's pthread_attr_t (36 bytes on wasm32), with room. */
#[repr(C, align(16))]
struct Attr([u8; 64]);

/** wasi-libc's crt1-reactor (rustc links none to a cdylib): the main thread's own, then the constructors. */
#[no_mangle]
pub unsafe extern "C" fn _initialize() {
    __wasi_init_tp();
    __wasm_call_ctors();
}
extern "C" fn thread_main(arg: *mut c_void) -> *mut c_void {
    arg
}
#[no_mangle]
pub extern "C" fn wclap_thread_abi_version() -> i32 {
    1
}
#[no_mangle]
pub unsafe extern "C" fn wclap_thread_prepare(stack: usize) -> usize {
    let mut attr = Attr([0; 64]);
    pthread_attr_init(&mut attr);
    if stack != 0 {
        pthread_attr_setstacksize(&mut attr, stack);
    }
    let mut thread = 0;
    let failed = pthread_create(&mut thread, &attr, thread_main, ptr::null_mut()) != 0;
    pthread_attr_destroy(&mut attr);
    if failed { 0 } else { thread }
}
#[no_mangle]
pub unsafe extern "C" fn wclap_thread_join(thread: usize) -> i32 {
    pthread_join(thread, ptr::null_mut())
}
// (wasi-libc's start argument begins { stack, tls_base }: the two globals are the instance's, only its own code sets them)
core::arch::global_asm!(
    ".globaltype __stack_pointer, i32",
    ".globaltype __tls_base, i32",
    ".globl wclap_thread_attach",
    ".export_name wclap_thread_attach, wclap_thread_attach",
    ".type wclap_thread_attach,@function",
    "wclap_thread_attach:",
    ".functype wclap_thread_attach (i32) -> ()",
    "local.get 0",
    "i32.load 0",
    "global.set __stack_pointer",
    "local.get 0",
    "i32.load 4",
    "global.set __tls_base",
    "end_function",
);
