// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The WebCLAP adapter: a Faust patch as one CLAP plugin module.
//!
//! Two Faust modules are merged into it (the wasm backend, external memory; single precision, or `-double` in the
//! double build — the cargo feature "single" chooses): "faust" — the patch itself (an
//! effect) or its voice (an instrument) — and "effect" — an instrument's effect over the voices' sum, or a module that
//! passes its input through. Their memory and their maths are ours. What it must know of a patch lies in
//! FAUSTWASM_WEBCLAP_CONFIG, filled before the merge.
//!
//! An instrument plays as faustwasm's poly-dsp does, sample for sample: a free voice takes a note at once; with none free
//! the oldest released voice, else the oldest playing one, is stolen — from the top of the next block its old note fades
//! out with the gate down over 10 ms, then the new one in over as long, a raised cosine each (faustwasm fades over half a
//! block, linearly — here it differs, and only here); a released voice whose RMS over a block
//! falls below -90 dB is free again. Notes and parameter changes fall on their sample; the host's transport plays the
//! patch's MIDI sync controls.
#![no_std]
#![allow(non_camel_case_types, static_mut_refs)]
// (wclap_thread_attach is assembly: two_threads.rs - scripts/build-adapter.mjs lets this crate have it)
#![cfg_attr(feature = "threads", feature(asm_experimental_arch))]

pub(crate) use core::ffi::{c_char, c_void};
pub(crate) use core::ptr;

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

// ---- the modules, in the order the plugin is built of (each its own section before the split) ----
mod faust;
pub(crate) use faust::*;
// (the maths the Faust modules import: exported, never called here)
mod maths;
mod config;
pub(crate) use config::*;
// (the threaded build has wasi-libc's malloc: both threads may call it)
#[cfg(not(feature = "threads"))]
mod alloc;
#[cfg(not(feature = "threads"))]
pub(crate) use alloc::*;
mod clap;
pub(crate) use clap::*;
mod state;
pub(crate) use state::*;
#[cfg_attr(feature = "threads", path = "two_threads.rs")]
#[cfg_attr(not(feature = "threads"), path = "one_thread.rs")]
mod sides;
pub(crate) use sides::*;
#[cfg(feature = "threads")]
mod scope;
#[cfg(feature = "threads")]
pub(crate) use scope::*;
mod samples;
pub(crate) use samples::*;
mod notes;
pub(crate) use notes::*;
mod midi;
pub(crate) use midi::*;
mod sound;
pub(crate) use sound::*;
mod transport;
pub(crate) use transport::*;
mod ports;
pub(crate) use ports::*;
mod params;
pub(crate) use params::*;
mod save;
pub(crate) use save::*;
mod info;
pub(crate) use info::*;
mod remote_controls;
pub(crate) use remote_controls::*;
mod gui;
pub(crate) use gui::*;
mod page;
pub(crate) use page::*;
mod entry;
pub(crate) use entry::*;
mod presets;
pub(crate) use presets::*;
