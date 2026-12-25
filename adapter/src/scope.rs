// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The output's levels and waveform for the page (the threaded build only: message 12, tell_sound).
//!
//! The audio side writes what it gave the host into a ring of atomics, a counter after it, and each block's peaks; the
//! main side copies the newest samples out and takes the peaks. Neither waits: a sample written meanwhile is a newer one in
//! the picture, never half of one. Only while a page asks: an answer keeps it going for LISTEN seconds of sound, else a
//! block costs two loads.

use crate::*;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::*};

/** The samples an answer has, and the ring's: the audio side is this much ahead before it writes where one is read. */
const WAVE: usize = 2048;
const RING: usize = 4096;
/** The answer: 0 kind u8 (12) | 1 the main output's channels u8 (0: none, then no samples) | 2 0 u16 | 4 how many samples u32 |
 *  8 the sample rate f64 | 16, 20 the peaks left and right f32, since the last answer (mono: the same) | 24 the newest
 *  samples f32, the oldest of them first, the mean of the channels. Little endian. */
const HEAD: usize = 24;
const LISTEN: f64 = 2.0;

pub(crate) struct Scope {
    rate: AtomicU64,
    /** Set by each question, taken by the next block. */
    asked: AtomicU32,
    /** The largest |sample| since the last answer, its bits: of numbers not below 0 they are in the numbers' order. */
    peaks: [AtomicU32; 2],
    /** How many samples were written since it began: what is older is silence. */
    written: AtomicU64,
    /** Empty: no audio output. */
    ring: &'static [AtomicU32],
}
impl Scope {
    pub(crate) unsafe fn new() -> Option<Scope> {
        let n = if ports_count(ptr::null(), false) > 0 { RING } else { 0 };
        Some(Scope {
            rate: AtomicU64::new(0),
            asked: AtomicU32::new(0),
            peaks: [AtomicU32::new(0), AtomicU32::new(0)],
            written: AtomicU64::new(0),
            ring: &*(zeroed::<u32>(n)? as *mut [u32] as *const [AtomicU32]),
        })
    }
    pub(crate) fn memory(&self) -> *mut c_void {
        self.ring.as_ptr() as *mut c_void
    }
    /** The bytes of an answer. */
    pub(crate) fn told(&self) -> usize {
        HEAD + if self.ring.is_empty() { 0 } else { WAVE * 4 }
    }
    /** Nothing heard yet: activated, or reset. */
    pub(crate) fn begin(&self, rate: f64) {
        self.rate.store(rate.to_bits(), Relaxed);
        self.written.store(0, Release);
        for p in &self.peaks {
            p.store(0, Relaxed);
        }
    }
    /** A block as the host has it. `left`: the frames it still listens for, the audio side's own. */
    pub(crate) unsafe fn hear(&self, left: &mut f64, out: &clap_audio_buffer, frames: usize) {
        if self.asked.load(Relaxed) != 0 {
            self.asked.store(0, Relaxed);
            if *left <= 0.0 {
                // (what the ring still has is from before a pause)
                self.written.store(0, Release);
            }
            *left = LISTEN * f64::from_bits(self.rate.load(Relaxed));
        }
        let channels = out.channel_count as usize;
        if *left <= 0.0 || self.ring.is_empty() || channels == 0 {
            return;
        }
        *left -= frames as f64;
        let share = 1.0 / channels as f32;
        let written = self.written.load(Relaxed);
        let mut peaks = [0f32; 2];
        for i in 0..frames {
            let mut mean = 0.0;
            for c in 0..channels {
                let x = finite(*(*out.data32.add(c)).add(i));
                if c < 2 {
                    peaks[c] = peaks[c].max(x.abs());
                }
                mean += x * share;
            }
            self.ring[(written as usize).wrapping_add(i) % RING].store(finite(mean).to_bits(), Relaxed);
        }
        if channels == 1 {
            peaks[1] = peaks[0];
        }
        for (p, x) in self.peaks.iter().zip(peaks) {
            p.fetch_max(x.to_bits(), Relaxed);
        }
        self.written.store(written + frames as u64, Release);
    }
}
fn finite(x: f32) -> f32 {
    if x.is_finite() { x } else { 0.0 }
}

/** What sounds, to the page that asks (a message of kind 12). The first answer after a pause is silence: it begins to
 *  listen with it. */
pub(crate) unsafe fn tell_sound(s: &mut Front) -> bool {
    if s.host.is_null() {
        return false;
    }
    let view = ((*s.host).get_extension)(s.host, b"clap.webview/3\0".as_ptr().cast()) as *const clap_host_webview;
    if view.is_null() {
        return false;
    }
    let host = s.host;
    let (scope, told) = scope_of(s);
    scope.asked.store(1, Relaxed);
    let samples = (told.len() - HEAD) / 4;
    told[0] = 12;
    told[1] = if samples > 0 { out_channels() as u8 } else { 0 };
    told[4..8].copy_from_slice(&(samples as u32).to_le_bytes());
    told[8..16].copy_from_slice(&scope.rate.load(Relaxed).to_le_bytes());
    for (p, to) in scope.peaks.iter().zip(told[16..HEAD].chunks_exact_mut(4)) {
        to.copy_from_slice(&p.swap(0, Relaxed).to_le_bytes());
    }
    let written = scope.written.load(Acquire);
    for (i, to) in told[HEAD..].chunks_exact_mut(4).enumerate() {
        let back = (samples - i) as u64;
        let x = if back > written { 0 } else { scope.ring[(written - back) as usize % RING].load(Relaxed) };
        to.copy_from_slice(&x.to_le_bytes());
    }
    ((*view).send)(host, told.as_ptr().cast(), told.len() as u32)
}
