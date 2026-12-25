// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! CLAP, the part used (C ABI, wasm32).
#![allow(unused_imports)]

use crate::*;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct clap_version {
    pub(crate) major: u32,
    pub(crate) minor: u32,
    pub(crate) revision: u32,
}
pub(crate) const VERSION: clap_version = clap_version { major: 1, minor: 2, revision: 7 };

#[repr(C)]
pub struct clap_plugin_entry {
    pub(crate) clap_version: clap_version,
    pub(crate) init: unsafe extern "C" fn(*const c_char) -> bool,
    pub(crate) deinit: unsafe extern "C" fn(),
    pub(crate) get_factory: unsafe extern "C" fn(*const c_char) -> *const c_void,
}
#[repr(C)]
pub struct clap_plugin_factory {
    pub(crate) get_plugin_count: unsafe extern "C" fn(*const clap_plugin_factory) -> u32,
    pub(crate) get_plugin_descriptor: unsafe extern "C" fn(*const clap_plugin_factory, u32) -> *const clap_plugin_descriptor,
    pub(crate) create_plugin: unsafe extern "C" fn(*const clap_plugin_factory, *const c_void, *const c_char) -> *const clap_plugin,
}
#[repr(C)]
pub struct clap_plugin_descriptor {
    pub(crate) clap_version: clap_version,
    pub(crate) id: *const c_char,
    pub(crate) name: *const c_char,
    pub(crate) vendor: *const c_char,
    pub(crate) url: *const c_char,
    pub(crate) manual_url: *const c_char,
    pub(crate) support_url: *const c_char,
    pub(crate) version: *const c_char,
    pub(crate) description: *const c_char,
    pub(crate) features: *const *const c_char,
}
#[repr(C)]
pub struct clap_plugin {
    pub(crate) desc: *const clap_plugin_descriptor,
    pub(crate) plugin_data: *mut c_void,
    pub(crate) init: unsafe extern "C" fn(*const clap_plugin) -> bool,
    pub(crate) destroy: unsafe extern "C" fn(*const clap_plugin),
    pub(crate) activate: unsafe extern "C" fn(*const clap_plugin, f64, u32, u32) -> bool,
    pub(crate) deactivate: unsafe extern "C" fn(*const clap_plugin),
    pub(crate) start_processing: unsafe extern "C" fn(*const clap_plugin) -> bool,
    pub(crate) stop_processing: unsafe extern "C" fn(*const clap_plugin),
    pub(crate) reset: unsafe extern "C" fn(*const clap_plugin),
    pub(crate) process: unsafe extern "C" fn(*const clap_plugin, *const clap_process) -> i32,
    pub(crate) get_extension: unsafe extern "C" fn(*const clap_plugin, *const c_char) -> *const c_void,
    pub(crate) on_main_thread: unsafe extern "C" fn(*const clap_plugin),
}
#[repr(C)]
pub struct clap_audio_buffer {
    pub(crate) data32: *mut *mut f32,
    pub(crate) data64: *mut *mut f64,
    pub(crate) channel_count: u32,
    pub(crate) latency: u32,
    pub(crate) constant_mask: u64,
}
#[repr(C)]
pub struct clap_event_header {
    pub(crate) size: u32,
    pub(crate) time: u32,
    pub(crate) space_id: u16,
    pub(crate) type_: u16,
    pub(crate) flags: u32,
}
pub(crate) const EV_NOTE_ON: u16 = 0;
pub(crate) const EV_NOTE_OFF: u16 = 1;
pub(crate) const EV_NOTE_CHOKE: u16 = 2;
pub(crate) const EV_PARAM_VALUE: u16 = 5;
/** CLAP_EVENT_PARAM_MOD: clap_event_param_mod, laid out as a value's — its last field the amount. */
pub(crate) const EV_PARAM_MOD: u16 = 6;
pub(crate) const EV_PARAM_GESTURE_BEGIN: u16 = 7;
pub(crate) const EV_PARAM_GESTURE_END: u16 = 8;
pub(crate) const EV_TRANSPORT: u16 = 9;
pub(crate) const EV_MIDI: u16 = 10;

#[repr(C)]
pub struct clap_event_note {
    pub(crate) header: clap_event_header,
    pub(crate) note_id: i32,
    pub(crate) port_index: i16,
    pub(crate) channel: i16,
    pub(crate) key: i16,
    pub(crate) velocity: f64,
}
#[repr(C)]
pub struct clap_event_param_value {
    pub(crate) header: clap_event_header,
    pub(crate) param_id: u32,
    pub(crate) cookie: *mut c_void,
    pub(crate) note_id: i32,
    pub(crate) port_index: i16,
    pub(crate) channel: i16,
    pub(crate) key: i16,
    pub(crate) value: f64,
}
#[repr(C)]
pub struct clap_event_param_gesture {
    pub(crate) header: clap_event_header,
    pub(crate) param_id: u32,
}
#[repr(C)]
pub struct clap_output_events {
    pub(crate) ctx: *mut c_void,
    pub(crate) try_push: unsafe extern "C" fn(*const clap_output_events, *const clap_event_header) -> bool,
}
#[repr(C)]
pub struct clap_event_midi {
    pub(crate) header: clap_event_header,
    pub(crate) port_index: u16,
    pub(crate) data: [u8; 3],
}
#[repr(C)]
pub struct clap_event_transport {
    pub(crate) header: clap_event_header,
    pub(crate) flags: u32,
    pub(crate) song_pos_beats: i64,
    pub(crate) song_pos_seconds: i64,
    pub(crate) tempo: f64,
}
pub(crate) const TRANSPORT_HAS_TEMPO: u32 = 1;
pub(crate) const TRANSPORT_HAS_BEATS_TIMELINE: u32 = 1 << 1;
pub(crate) const TRANSPORT_IS_PLAYING: u32 = 1 << 4;

#[repr(C)]
pub struct clap_input_events {
    pub(crate) ctx: *mut c_void,
    pub(crate) size: unsafe extern "C" fn(*const clap_input_events) -> u32,
    pub(crate) get: unsafe extern "C" fn(*const clap_input_events, u32) -> *const clap_event_header,
}
#[repr(C)]
pub struct clap_process {
    pub(crate) steady_time: i64,
    pub(crate) frames_count: u32,
    pub(crate) transport: *const clap_event_transport,
    pub(crate) audio_inputs: *const clap_audio_buffer,
    pub(crate) audio_outputs: *mut clap_audio_buffer,
    pub(crate) audio_inputs_count: u32,
    pub(crate) audio_outputs_count: u32,
    pub(crate) in_events: *const clap_input_events,
    pub(crate) out_events: *const clap_output_events,
}
#[repr(C)]
pub struct clap_audio_port_info {
    pub(crate) id: u32,
    pub(crate) name: [c_char; 256],
    pub(crate) flags: u32,
    pub(crate) channel_count: u32,
    pub(crate) port_type: *const c_char,
    pub(crate) in_place_pair: u32,
}
#[repr(C)]
pub struct clap_plugin_audio_ports {
    pub(crate) count: unsafe extern "C" fn(*const clap_plugin, bool) -> u32,
    pub(crate) get: unsafe extern "C" fn(*const clap_plugin, u32, bool, *mut clap_audio_port_info) -> bool,
}
#[repr(C)]
pub struct clap_note_port_info {
    pub(crate) id: u32,
    pub(crate) supported_dialects: u32,
    pub(crate) preferred_dialect: u32,
    pub(crate) name: [c_char; 256],
}
#[repr(C)]
pub struct clap_plugin_note_ports {
    pub(crate) count: unsafe extern "C" fn(*const clap_plugin, bool) -> u32,
    pub(crate) get: unsafe extern "C" fn(*const clap_plugin, u32, bool, *mut clap_note_port_info) -> bool,
}
#[repr(C)]
pub struct clap_param_info {
    pub(crate) id: u32,
    pub(crate) flags: u32,
    pub(crate) cookie: *mut c_void,
    pub(crate) name: [c_char; 256],
    pub(crate) module: [c_char; 1024],
    pub(crate) min_value: f64,
    pub(crate) max_value: f64,
    pub(crate) default_value: f64,
}
#[repr(C)]
pub struct clap_plugin_params {
    pub(crate) count: unsafe extern "C" fn(*const clap_plugin) -> u32,
    pub(crate) get_info: unsafe extern "C" fn(*const clap_plugin, u32, *mut clap_param_info) -> bool,
    pub(crate) get_value: unsafe extern "C" fn(*const clap_plugin, u32, *mut f64) -> bool,
    pub(crate) value_to_text: unsafe extern "C" fn(*const clap_plugin, u32, f64, *mut c_char, u32) -> bool,
    pub(crate) text_to_value: unsafe extern "C" fn(*const clap_plugin, u32, *const c_char, *mut f64) -> bool,
    pub(crate) flush: unsafe extern "C" fn(*const clap_plugin, *const clap_input_events, *const clap_output_events),
}
#[repr(C)]
pub struct clap_plugin_latency {
    pub(crate) get: unsafe extern "C" fn(*const clap_plugin) -> u32,
}
#[repr(C)]
pub struct clap_plugin_tail {
    pub(crate) get: unsafe extern "C" fn(*const clap_plugin) -> u32,
}
#[repr(C)]
pub struct clap_plugin_gui {
    pub(crate) is_api_supported: unsafe extern "C" fn(*const clap_plugin, *const c_char, bool) -> bool,
    pub(crate) get_preferred_api: unsafe extern "C" fn(*const clap_plugin, *mut *const c_char, *mut bool) -> bool,
    pub(crate) create: unsafe extern "C" fn(*const clap_plugin, *const c_char, bool) -> bool,
    pub(crate) destroy: unsafe extern "C" fn(*const clap_plugin),
    pub(crate) set_scale: unsafe extern "C" fn(*const clap_plugin, f64) -> bool,
    pub(crate) get_size: unsafe extern "C" fn(*const clap_plugin, *mut u32, *mut u32) -> bool,
    pub(crate) can_resize: unsafe extern "C" fn(*const clap_plugin) -> bool,
    pub(crate) get_resize_hints: unsafe extern "C" fn(*const clap_plugin, *mut c_void) -> bool,
    pub(crate) adjust_size: unsafe extern "C" fn(*const clap_plugin, *mut u32, *mut u32) -> bool,
    pub(crate) set_size: unsafe extern "C" fn(*const clap_plugin, u32, u32) -> bool,
    pub(crate) set_parent: unsafe extern "C" fn(*const clap_plugin, *const c_void) -> bool,
    pub(crate) set_transient: unsafe extern "C" fn(*const clap_plugin, *const c_void) -> bool,
    pub(crate) suggest_title: unsafe extern "C" fn(*const clap_plugin, *const c_char),
    pub(crate) show: unsafe extern "C" fn(*const clap_plugin) -> bool,
    pub(crate) hide: unsafe extern "C" fn(*const clap_plugin) -> bool,
}
#[repr(C)]
pub struct clap_plugin_webview {
    pub(crate) get_uri: unsafe extern "C" fn(*const clap_plugin, *mut c_char, u32) -> i32,
    pub(crate) get_resource: unsafe extern "C" fn(*const clap_plugin, *const c_char, *mut c_char, u32, *const clap_ostream) -> bool,
    pub(crate) receive: unsafe extern "C" fn(*const clap_plugin, *const c_void, u32) -> bool,
}
#[repr(C)]
pub struct clap_host {
    pub(crate) clap_version: [u32; 3],
    pub(crate) host_data: *mut c_void,
    pub(crate) name: *const c_char,
    pub(crate) vendor: *const c_char,
    pub(crate) url: *const c_char,
    pub(crate) version: *const c_char,
    pub(crate) get_extension: unsafe extern "C" fn(*const clap_host, *const c_char) -> *const c_void,
    pub(crate) request_restart: unsafe extern "C" fn(*const clap_host),
    pub(crate) request_process: unsafe extern "C" fn(*const clap_host),
    pub(crate) request_callback: unsafe extern "C" fn(*const clap_host),
}
#[repr(C)]
pub struct clap_host_params {
    pub(crate) rescan: unsafe extern "C" fn(*const clap_host, u32),
    pub(crate) clear: unsafe extern "C" fn(*const clap_host, u32, u32),
    pub(crate) request_flush: unsafe extern "C" fn(*const clap_host),
}
#[repr(C)]
pub struct clap_host_gui {
    pub(crate) resize_hints_changed: unsafe extern "C" fn(*const clap_host),
    pub(crate) request_resize: unsafe extern "C" fn(*const clap_host, u32, u32) -> bool,
    pub(crate) request_show: unsafe extern "C" fn(*const clap_host) -> bool,
    pub(crate) request_hide: unsafe extern "C" fn(*const clap_host) -> bool,
    pub(crate) closed: unsafe extern "C" fn(*const clap_host, bool),
}
#[repr(C)]
pub struct clap_host_webview {
    pub(crate) send: unsafe extern "C" fn(*const clap_host, *const c_void, u32) -> bool,
}
#[repr(C)]
pub struct clap_host_log {
    pub(crate) log: unsafe extern "C" fn(*const clap_host, i32, *const c_char),
}
pub(crate) const LOG_WARNING: i32 = 2;
pub(crate) const LOG_ERROR: i32 = 3;
/** Why something failed, told the host (clap.log, ext/log.h: thread-safe, as is the host's get_extension) — what would
 *  otherwise only be a `false` it cannot explain. `msg` ends in a NUL. A host without clap.log hears nothing. */
pub(crate) unsafe fn say(s: &Front, severity: i32, msg: &[u8]) {
    let log = ((*s.host).get_extension)(s.host, b"clap.log\0".as_ptr().cast()) as *const clap_host_log;
    if !log.is_null() {
        ((*log).log)(s.host, severity, msg.as_ptr().cast());
    }
}
#[repr(C)]
pub struct clap_ostream {
    pub(crate) ctx: *mut c_void,
    pub(crate) write: unsafe extern "C" fn(*const clap_ostream, *const c_void, u64) -> i64,
}
#[repr(C)]
pub struct clap_istream {
    pub(crate) ctx: *mut c_void,
    pub(crate) read: unsafe extern "C" fn(*const clap_istream, *mut c_void, u64) -> i64,
}
#[repr(C)]
pub struct clap_plugin_state {
    pub(crate) save: unsafe extern "C" fn(*const clap_plugin, *const clap_ostream) -> bool,
    pub(crate) load: unsafe extern "C" fn(*const clap_plugin, *const clap_istream) -> bool,
}
