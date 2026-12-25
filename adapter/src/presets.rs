// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! Presets (factory/preset-discovery.h, ext/preset-load.h).
#![allow(unused_imports)]

use crate::*;

// The plugin's own presets, written in the config: 276 presets u32 | 280 their table u32 (from the block's start):
// presets × { 0 name[32], 32 a value f64 for each control, in the params' order — the bargraphs, after the controls,
// have none: an output keeps no value }. A host finds them
// through the preset-discovery factory — one provider, its presets "in the plugin" (CLAP_PRESET_DISCOVERY_LOCATION_PLUGIN,
// no path), each its number as its load key — and loads one through clap.preset-load: the values set as a state's are.
pub(crate) const PRESET_NAME: usize = 32;
pub(crate) const LOCATION_PLUGIN: u32 = 1;
pub(crate) const PRESET_IS_FACTORY_CONTENT: u32 = 1 << 0;
/** The params a preset holds a value for: the controls — the params before the first bargraph (the config lists the
 *  controls, then the bargraphs). */
pub(crate) unsafe fn preset_params() -> usize {
    let mut i = 0;
    while i < params() && !is_output(i) {
        i += 1;
    }
    i
}
pub(crate) unsafe fn presets() -> usize {
    let n = cfg_u32(276) as usize;
    let at = cfg_u32(280) as usize;
    // (a table that would reach past the config is none)
    if n == 0 || at < CFG_PARAMS || at + n * (PRESET_NAME + preset_params() * 8) > cfg_end() { 0 } else { n }
}
pub(crate) unsafe fn preset_at(k: usize) -> usize {
    cfg_u32(280) as usize + k * (PRESET_NAME + preset_params() * 8)
}

#[repr(C)]
pub struct clap_preset_discovery_provider_descriptor {
    pub(crate) clap_version: clap_version,
    pub(crate) id: *const c_char,
    pub(crate) name: *const c_char,
    pub(crate) vendor: *const c_char,
}
#[repr(C)]
pub struct clap_preset_discovery_location {
    pub(crate) flags: u32,
    pub(crate) name: *const c_char,
    pub(crate) kind: u32,
    pub(crate) location: *const c_char,
}
#[repr(C)]
pub struct clap_preset_discovery_indexer {
    pub(crate) clap_version: clap_version,
    pub(crate) name: *const c_char,
    pub(crate) vendor: *const c_char,
    pub(crate) url: *const c_char,
    pub(crate) version: *const c_char,
    pub(crate) indexer_data: *mut c_void,
    pub(crate) declare_filetype: unsafe extern "C" fn(*const clap_preset_discovery_indexer, *const c_void) -> bool,
    pub(crate) declare_location: unsafe extern "C" fn(*const clap_preset_discovery_indexer, *const clap_preset_discovery_location) -> bool,
    pub(crate) declare_soundpack: unsafe extern "C" fn(*const clap_preset_discovery_indexer, *const c_void) -> bool,
    pub(crate) get_extension: unsafe extern "C" fn(*const clap_preset_discovery_indexer, *const c_char) -> *const c_void,
}
#[repr(C)]
pub struct clap_universal_plugin_id {
    pub(crate) abi: *const c_char,
    pub(crate) id: *const c_char,
}
#[repr(C)]
pub struct clap_preset_discovery_metadata_receiver {
    pub(crate) receiver_data: *mut c_void,
    pub(crate) on_error: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, i32, *const c_char),
    pub(crate) begin_preset: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const c_char, *const c_char) -> bool,
    pub(crate) add_plugin_id: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const clap_universal_plugin_id),
    pub(crate) set_soundpack_id: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const c_char),
    pub(crate) set_flags: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, u32),
    pub(crate) add_creator: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const c_char),
    pub(crate) set_description: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const c_char),
    pub(crate) set_timestamps: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, u64, u64),
    pub(crate) add_feature: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const c_char),
    pub(crate) add_extra_info: unsafe extern "C" fn(*const clap_preset_discovery_metadata_receiver, *const c_char, *const c_char),
}
#[repr(C)]
pub struct clap_preset_discovery_provider {
    pub(crate) desc: *const clap_preset_discovery_provider_descriptor,
    pub(crate) provider_data: *mut c_void,
    pub(crate) init: unsafe extern "C" fn(*const clap_preset_discovery_provider) -> bool,
    pub(crate) destroy: unsafe extern "C" fn(*const clap_preset_discovery_provider),
    pub(crate) get_metadata: unsafe extern "C" fn(*const clap_preset_discovery_provider, u32, *const c_char, *const clap_preset_discovery_metadata_receiver) -> bool,
    pub(crate) get_extension: unsafe extern "C" fn(*const clap_preset_discovery_provider, *const c_char) -> *const c_void,
}
#[repr(C)]
pub struct clap_preset_discovery_factory {
    pub(crate) count: unsafe extern "C" fn(*const clap_preset_discovery_factory) -> u32,
    pub(crate) get_descriptor: unsafe extern "C" fn(*const clap_preset_discovery_factory, u32) -> *const clap_preset_discovery_provider_descriptor,
    pub(crate) create: unsafe extern "C" fn(*const clap_preset_discovery_factory, *const clap_preset_discovery_indexer, *const c_char) -> *const clap_preset_discovery_provider,
}
#[repr(C)]
pub struct clap_plugin_preset_load {
    pub(crate) from_location: unsafe extern "C" fn(*const clap_plugin, u32, *const c_char, *const c_char) -> bool,
}
#[repr(C)]
pub struct clap_host_preset_load {
    pub(crate) on_error: unsafe extern "C" fn(*const clap_host, u32, *const c_char, *const c_char, i32, *const c_char),
    pub(crate) loaded: unsafe extern "C" fn(*const clap_host, u32, *const c_char, *const c_char),
}

/** The provider's id: the plugin's, ".presets" after it (written at entry init). */
pub(crate) static mut PROVIDER_ID: [u8; 80] = [0; 80];
pub(crate) static mut PROVIDER_DESC: clap_preset_discovery_provider_descriptor =
    clap_preset_discovery_provider_descriptor { clap_version: VERSION, id: ptr::null(), name: ptr::null(), vendor: ptr::null() };
/** The one provider: the indexer it tells its location (one at a time — a host crawls a factory's providers in turn). */
pub(crate) static mut PROVIDER: clap_preset_discovery_provider = clap_preset_discovery_provider {
    desc: ptr::null(),
    provider_data: ptr::null_mut(),
    init: provider_init,
    destroy: provider_destroy,
    get_metadata: provider_metadata,
    get_extension: provider_extension,
};
pub(crate) static mut INDEXER: *const clap_preset_discovery_indexer = ptr::null();
/** A preset's number as text: its load key. */
pub(crate) static mut PRESET_KEY: [u8; 12] = [0; 12];
pub(crate) const CLAP_ABI: &[u8] = b"clap\0";

pub(crate) unsafe extern "C" fn presets_count(_f: *const clap_preset_discovery_factory) -> u32 {
    1
}
pub(crate) unsafe extern "C" fn presets_descriptor(_f: *const clap_preset_discovery_factory, index: u32) -> *const clap_preset_discovery_provider_descriptor {
    if index == 0 { ptr::addr_of!(PROVIDER_DESC) } else { ptr::null() }
}
pub(crate) unsafe extern "C" fn presets_create(_f: *const clap_preset_discovery_factory, indexer: *const clap_preset_discovery_indexer, id: *const c_char) -> *const clap_preset_discovery_provider {
    // (its id to its end, the NUL included: the buffer after it is none of the id)
    let own = &*ptr::addr_of!(PROVIDER_ID);
    let end = own.iter().position(|&c| c == 0).unwrap_or(own.len() - 1);
    if indexer.is_null() || !streq(id, &own[..=end]) {
        return ptr::null();
    }
    INDEXER = indexer;
    PROVIDER.desc = ptr::addr_of!(PROVIDER_DESC);
    ptr::addr_of!(PROVIDER)
}
pub(crate) unsafe extern "C" fn provider_init(_p: *const clap_preset_discovery_provider) -> bool {
    if INDEXER.is_null() {
        return false;
    }
    // its presets lie in the plugin: no path, the plugin's name, factory content
    let location = clap_preset_discovery_location { flags: PRESET_IS_FACTORY_CONTENT, name: cfg(132).cast(), kind: LOCATION_PLUGIN, location: ptr::null() };
    ((*INDEXER).declare_location)(INDEXER, &location)
}
pub(crate) unsafe extern "C" fn provider_destroy(_p: *const clap_preset_discovery_provider) {
    INDEXER = ptr::null();
}
/** A number as decimal text into PRESET_KEY, NUL-terminated. */
pub(crate) unsafe fn key_of(n: usize) -> *const c_char {
    let mut digits = [0u8; 10];
    let mut k = 0;
    let mut v = n;
    loop {
        digits[k] = b'0' + (v % 10) as u8;
        k += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    let key = &mut *ptr::addr_of_mut!(PRESET_KEY);
    let mut i = 0;
    while i < k {
        key[i] = digits[k - 1 - i];
        i += 1;
    }
    key[k] = 0;
    key.as_ptr().cast()
}
/** A load key as the preset's number, or none. */
pub(crate) unsafe fn preset_of(key: *const c_char) -> Option<usize> {
    if key.is_null() {
        return None;
    }
    let mut n: usize = 0;
    let mut i = 0;
    loop {
        let c = *key.add(i) as u8;
        if c == 0 {
            break;
        }
        if !c.is_ascii_digit() || i > 8 {
            return None;
        }
        n = n * 10 + (c - b'0') as usize;
        i += 1;
    }
    if i > 0 && n < presets() { Some(n) } else { None }
}
pub(crate) unsafe extern "C" fn provider_metadata(_p: *const clap_preset_discovery_provider, kind: u32, location: *const c_char, receiver: *const clap_preset_discovery_metadata_receiver) -> bool {
    if kind != LOCATION_PLUGIN || !location.is_null() || receiver.is_null() {
        return false;
    }
    let plugin = clap_universal_plugin_id { abi: CLAP_ABI.as_ptr().cast(), id: cfg(68).cast() };
    let mut k = 0;
    while k < presets() {
        if !((*receiver).begin_preset)(receiver, cfg(preset_at(k)).cast(), key_of(k)) {
            break;
        }
        ((*receiver).add_plugin_id)(receiver, &plugin);
        ((*receiver).set_flags)(receiver, PRESET_IS_FACTORY_CONTENT);
        k += 1;
    }
    true
}
pub(crate) unsafe extern "C" fn provider_extension(_p: *const clap_preset_discovery_provider, _id: *const c_char) -> *const c_void {
    ptr::null()
}
pub(crate) static PRESET_FACTORY: clap_preset_discovery_factory = clap_preset_discovery_factory { count: presets_count, get_descriptor: presets_descriptor, create: presets_create };

/** clap.preset-load: one of its own presets (in the plugin, by its number) — its values set as a state's are, the host
 *  told (rescan, then loaded); anything else is said to the host and refused. */
pub(crate) unsafe extern "C" fn preset_load(p: *const clap_plugin, kind: u32, location: *const c_char, key: *const c_char) -> bool {
    let s = front(p);
    let host = if s.host.is_null() { ptr::null() } else { ((*s.host).get_extension)(s.host, b"clap.preset-load/2\0".as_ptr().cast()) as *const clap_host_preset_load };
    let k = if kind == LOCATION_PLUGIN && location.is_null() { preset_of(key) } else { None };
    let Some(k) = k else {
        if !host.is_null() {
            ((*host).on_error)(s.host, kind, location, key, 0, b"faustwasm-webclap: no such preset of this plugin\0".as_ptr().cast());
        }
        return false;
    };
    load_preset(s, k);
    if !host.is_null() {
        ((*host).loaded)(s.host, kind, location, key);
    }
    true
}
/** One of its own presets loaded, by its number — for the host's preset-load and its page's preset bar alike: its values
 *  set as a state's are, the host told every value may have changed (rescan). */
pub(crate) unsafe fn load_preset(s: &mut Front, k: usize) {
    set_preset(s, k);
    rescan_values(s);
}
/** The preset a new instance starts with (a presets file's `"start": true`, config 8 bits 8..23), if there is one. */
pub(crate) unsafe fn start_preset() -> Option<usize> {
    let k = ((cfg_u32(8) >> 8) & 0xFFFF) as usize;
    if k == 0 || k > presets() { None } else { Some(k - 1) }
}
/** Whether a preset sets control `i`: what the transport plays — [midi:start], clock … — is the transport's, what a
 *  key plays — [midi:key N] — the keys': a preset leaves them as they stand; a key held stays held. */
unsafe fn preset_sets(i: usize) -> bool {
    let flags = cfg_u32(param(i) + 88);
    let keyed = (flags >> 24) & 3 == KEY && (flags >> 8) & 0xFF != 0;
    flags & (SYNC_START | SYNC_STOP | SYNC_CLOCK | SYNC_SONGPOS) == 0 && !keyed
}
/** A control's default, where a new instance stands (clap_param_info's default_value; clap-validator's
 *  param-default-values): the start preset's value where it sets one, else the patch's own start. */
pub(crate) unsafe fn default_of(i: usize) -> f64 {
    let at = index().start;
    if at != 0 && !is_output(i) && preset_sets(i) { cfg_f64(at + i * 8) } else { cfg_f64(param(i) + 24) }
}
/** A preset's values set, the host not told (load_preset tells it). */
pub(crate) unsafe fn set_preset(s: &mut Front, k: usize) {
    let at = preset_at(k) + PRESET_NAME;
    // (counted once: preset_params walks the params — in the loop's test it made a load quadratic, a sequencer's ten
    // thousand controls a second and more)
    let n = preset_params();
    begin_load(s);
    let mut i = 0;
    while i < n {
        if preset_sets(i) {
            load(s, i, cfg_f64(at + i * 8));
        }
        i += 1;
    }
    end_load(s);
}
pub(crate) static PRESET_LOAD: clap_plugin_preset_load = clap_plugin_preset_load { from_location: preset_load };

pub(crate) unsafe extern "C" fn entry_init(path: *const c_char) -> bool {
    if !path.is_null() {
        copy_text(ptr::addr_of_mut!(BUNDLE).cast(), 1024, path.cast(), 1023);
    }
    // a note effect: a patch whose bargraphs send notes (plugin-features.h: "a note effect or a note generator/sequencer");
    // an instrument: a patch with voices (a synthesizer), or one that takes no sound in — as faust2clap tells a host
    if sends_notes() {
        FEATURES[0] = FEATURE_NOTE_EFFECT.as_ptr().cast();
    } else if instrument() {
        FEATURES[0] = FEATURE_INSTRUMENT.as_ptr().cast();
        FEATURES[1] = FEATURE_SYNTH.as_ptr().cast();
        // (one that hears the host: it listens to it — plugin-features.h "add this feature if your plugin is an analyzer")
        if faust_in() > 0 {
            FEATURES[2] = FEATURE_ANALYZER.as_ptr().cast();
        }
    } else if faust_in() == 0 {
        FEATURES[0] = FEATURE_INSTRUMENT.as_ptr().cast();
    } else {
        FEATURES[0] = FEATURE_EFFECT.as_ptr().cast();
    }
    DESCRIPTOR.id = cfg(68).cast();
    DESCRIPTOR.name = cfg(132).cast();
    DESCRIPTOR.vendor = cfg(196).cast();
    DESCRIPTOR.url = EMPTY.as_ptr().cast();
    DESCRIPTOR.manual_url = EMPTY.as_ptr().cast();
    DESCRIPTOR.support_url = EMPTY.as_ptr().cast();
    DESCRIPTOR.version = cfg(260).cast();
    // (what the patch declares: a text in the config at 304's offset, NUL-terminated; 0: it declares none)
    let at = cfg_u32(304) as usize;
    DESCRIPTOR.description = if at != 0 && at < cfg_end() { cfg(at).cast() } else { EMPTY.as_ptr().cast() };
    DESCRIPTOR.features = ptr::addr_of!(FEATURES).cast();
    // its presets' provider: the plugin's id with ".presets" after it, its name and vendor
    let pid = ptr::addr_of_mut!(PROVIDER_ID).cast::<c_char>();
    copy_text(pid, 64, cfg(68), 63);
    let mut n = 0;
    while *pid.add(n) != 0 {
        n += 1;
    }
    copy_text(pid.add(n), 80 - n, b".presets\0".as_ptr(), 9);
    PROVIDER_DESC.id = pid;
    PROVIDER_DESC.name = cfg(132).cast();
    PROVIDER_DESC.vendor = cfg(196).cast();
    true
}
pub(crate) unsafe extern "C" fn entry_deinit() {}
pub(crate) unsafe extern "C" fn entry_factory(id: *const c_char) -> *const c_void {
    if streq(id, b"clap.plugin-factory\0") {
        ptr::addr_of!(FACTORY).cast()
    } else if presets() > 0 && streq(id, b"clap.preset-discovery-factory/2\0") {
        // (a plugin without presets offers no factory: a host has nothing to crawl)
        ptr::addr_of!(PRESET_FACTORY).cast()
    } else {
        ptr::null()
    }
}

#[no_mangle]
pub static clap_entry: clap_plugin_entry = clap_plugin_entry {
    clap_version: VERSION,
    init: entry_init,
    deinit: entry_deinit,
    get_factory: entry_factory,
};
