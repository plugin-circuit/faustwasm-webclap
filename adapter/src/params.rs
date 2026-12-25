// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The params (ext/params.h): the patch's controls as CLAP params, their values, their text, flush.
#![allow(unused_imports)]

use crate::*;

pub(crate) const PARAM_NAMED: u32 = 1 << 5;
/** A bargraph: an output of the patch — told the page, no CLAP param. */
pub(crate) const PARAM_OUTPUT: u32 = 1 << 7;
/** Faust's `[hidden:1]`: CLAP_PARAM_IS_HIDDEN, a host shows it to no one. */
pub(crate) const PARAM_HIDDEN: u32 = 1 << 26;
pub(crate) unsafe fn menus() -> usize {
    (cfg_u32(48) as usize).min((cfg_end() - CFG_PARAMS) / CFG_MENU)
}
pub(crate) unsafe fn menu(k: usize) -> usize {
    cfg_u32(52) as usize + k * CFG_MENU
}
/** The named value of param `i` nearest to `value` — its entry's place; usize::MAX when the param has none. */
pub(crate) unsafe fn menu_nearest(i: usize, value: f64) -> usize {
    let (mut best, mut least) = (usize::MAX, f64::INFINITY);
    let mut k = 0;
    while k < menus() {
        let e = menu(k);
        let d = libm::fabs(cfg_f64(e + 8) - value);
        if cfg_u32(e) as usize == i && d < least {
            least = d;
            best = e;
        }
        k += 1;
    }
    best
}
/** Whether the text is a name of the config (NUL-ended within `cap`), to the letter. */
pub(crate) unsafe fn text_is(text: *const c_char, name: *const u8, cap: usize) -> bool {
    let mut i = 0;
    while i < cap {
        let c = ptr::read_volatile(name.add(i));
        if *text.add(i) as u8 != c {
            return false;
        }
        if c == 0 {
            return true;
        }
        i += 1;
    }
    false
}

/** The controls (the config's params before its bargraphs — a bargraph is no CLAP param). */
pub(crate) unsafe fn controls() -> usize {
    index().controls.len()
}
/** The config's place of the `k`th control (CLAP's param index `k`), whatever order the bargraphs lie in. */
pub(crate) unsafe fn control_at(k: usize) -> usize {
    index().controls.get(k).map_or(usize::MAX, |&i| i as usize)
}
pub(crate) unsafe extern "C" fn params_count(_p: *const clap_plugin) -> u32 {
    controls() as u32
}
pub(crate) unsafe extern "C" fn params_info(_p: *const clap_plugin, index: u32, info: *mut clap_param_info) -> bool {
    let i = control_at(index as usize);
    if i == usize::MAX {
        return false;
    }
    let at = param(i);
    (*info).id = param_id(i);
    // CLAP_PARAM_IS_AUTOMATABLE, and CLAP_PARAM_IS_STEPPED for a whole-number one (a button, a checkbox, a step of 1);
    // [hidden:1] CLAP_PARAM_IS_HIDDEN; CLAP_PARAM_IS_MODULATABLE unless its values have names (a menu, a radio): the
    // host's modulation comes as CLAP_EVENT_PARAM_MOD beside its value (take_event)
    let flags = cfg_u32(at + 88);
    let hidden = if flags & PARAM_HIDDEN != 0 { 1 << 2 } else { 0 };
    let modulatable = if flags & PARAM_NAMED == 0 { 1 << 10 } else { 0 };
    (*info).flags = 1 << 5 | (flags & 1) | hidden | modulatable | if flags & PARAM_NAMED != 0 { 1 << 16 } else { 0 }; // …, CLAP_PARAM_IS_ENUM
    (*info).cookie = ptr::null_mut();
    copy_text((*info).name.as_mut_ptr(), 256, cfg(at + 40), 32);
    copy_text((*info).module.as_mut_ptr(), 1024, cfg(at + 96), 64);
    (*info).min_value = cfg_f64(at + 8);
    (*info).max_value = cfg_f64(at + 16);
    (*info).default_value = default_of(i);
    true
}
pub(crate) unsafe extern "C" fn params_value(p: *const clap_plugin, id: u32, out: *mut f64) -> bool {
    let s = front(p);
    let i = index_of(id);
    if i == usize::MAX {
        return false;
    }
    *out = value_of(s, i);
    true
}

/** A value as text: a named value's name; else as many decimals as its step asks (none for a step of 1, at most 4), then
 *  its unit. */
pub(crate) unsafe extern "C" fn params_to_text(_p: *const clap_plugin, id: u32, value: f64, out: *mut c_char, cap: u32) -> bool {
    let i = index_of(id);
    if i == usize::MAX || out.is_null() || cap < 2 {
        return false;
    }
    let at = param(i);
    if cfg_u32(at + 88) & PARAM_NAMED != 0 {
        let e = menu_nearest(i, value);
        if e != usize::MAX {
            copy_text(out, cap as usize, cfg(e + 16), 24);
            return true;
        }
    }
    let step = cfg_f64(at + 32);
    let mut decimals = 0usize;
    let mut scaled = if step > 0.0 { step } else { 0.01 };
    while decimals < 4 && libm::fabs(scaled - libm::round(scaled)) > 1e-9 {
        scaled *= 10.0;
        decimals += 1;
    }
    let mut buf = [0u8; 64];
    let mut n = format_number(&mut buf, value, decimals);
    let unit = cfg(at + 72);
    let mut u = 0;
    if ptr::read_volatile(unit) != 0 && n < buf.len() - 1 {
        buf[n] = b' ';
        n += 1;
    }
    while u < 16 && n < buf.len() - 1 {
        let c = ptr::read_volatile(unit.add(u));
        if c == 0 {
            break;
        }
        buf[n] = c;
        n += 1;
        u += 1;
    }
    copy_text(out, cap as usize, buf.as_ptr(), n);
    true
}
/** A number written with `decimals` digits after the point; its length. */
pub(crate) fn format_number(buf: &mut [u8; 64], value: f64, decimals: usize) -> usize {
    let mut n = 0;
    let v = if value < 0.0 { -value } else { value };
    let mut scale = 1.0f64;
    let mut d = 0;
    while d < decimals {
        scale *= 10.0;
        d += 1;
    }
    let whole = libm::round(v * scale) as u64;
    // (the sign only for what is left after rounding: -0.24 at whole steps is "0", not "-0" — read back, "-0" is 0 and
    // says "0", which a host's round trip finds inconsistent: clap-validator's param-conversions)
    if value < 0.0 && whole > 0 {
        buf[n] = b'-';
        n += 1;
    }
    let int = whole / scale as u64;
    let frac = whole % scale as u64;
    let mut digits = [0u8; 20];
    let mut k = 0;
    let mut i = int;
    loop {
        digits[k] = b'0' + (i % 10) as u8;
        k += 1;
        i /= 10;
        if i == 0 {
            break;
        }
    }
    while k > 0 {
        k -= 1;
        buf[n] = digits[k];
        n += 1;
    }
    if decimals > 0 {
        buf[n] = b'.';
        n += 1;
        let mut place = scale as u64 / 10;
        while place > 0 {
            buf[n] = b'0' + ((frac / place) % 10) as u8;
            n += 1;
            place /= 10;
        }
    }
    n
}
/** Text as a value: a named value's name; else a number at its start (a sign, digits, a point), whatever unit follows. */
pub(crate) unsafe extern "C" fn params_from_text(_p: *const clap_plugin, id: u32, text: *const c_char, out: *mut f64) -> bool {
    let index = index_of(id);
    if index == usize::MAX || text.is_null() {
        return false;
    }
    let mut k = 0;
    while k < menus() {
        let e = menu(k);
        if cfg_u32(e) as usize == index && text_is(text, cfg(e + 16), 24) {
            *out = cfg_f64(e + 8);
            return true;
        }
        k += 1;
    }
    let mut i = 0;
    while *text.add(i) as u8 == b' ' {
        i += 1;
    }
    let negative = *text.add(i) as u8 == b'-';
    if negative || *text.add(i) as u8 == b'+' {
        i += 1;
    }
    let (mut v, mut digits, mut place, mut point) = (0.0f64, 0, 1.0f64, false);
    loop {
        let c = *text.add(i) as u8;
        if c.is_ascii_digit() {
            if point {
                place /= 10.0;
                v += (c - b'0') as f64 * place;
            } else {
                v = v * 10.0 + (c - b'0') as f64;
            }
            digits += 1;
        } else if (c == b'.' || c == b',') && !point {
            point = true;
        } else {
            break;
        }
        i += 1;
    }
    if digits == 0 {
        return false;
    }
    *out = if negative { -v } else { v };
    true
}
pub(crate) unsafe extern "C" fn params_flush(p: *const clap_plugin, events: *const clap_input_events, out: *const clap_output_events) {
    let s = inst(p);
    take_load(s);
    if !events.is_null() {
        let n = ((*events).size)(events);
        let mut i = 0;
        while i < n {
            take_event(s, ((*events).get)(events, i));
            i += 1;
        }
    }
    push_pending(s, out);
}

/** What the page did: each value applied, and each value and gesture told to the host (it records automation). */
/** A control MIDI moved: applied, and marked to be told the host (clap params.h: a value the plugin changes itself —
 *  here by a MIDI ctrl, the pitch wheel, a key it listens to — it tells the host with CLAP_EVENT_PARAM_VALUE, or the host
 *  and its automation lane show a value the plugin no longer has). */
pub(crate) unsafe fn apply_moved(s: &mut Inst, i: usize, value: f64) {
    let before = s.values.get(i);
    apply(s, i, value);
    // (one it leaves where it was is no change to tell)
    if s.values.get(i) != before {
        s.moved[i / 64] |= 1 << (i % 64);
    }
}
/** The controls MIDI moved in the block, each told the host once with the value it was left at. */
pub(crate) unsafe fn moved_told(s: &mut Inst, out: *const clap_output_events, time: u32) {
    let mut w = 0;
    while w < s.moved.len() {
        let mut bits = s.moved[w];
        s.moved[w] = 0;
        while bits != 0 && !out.is_null() {
            let b = bits.trailing_zeros() as usize;
            bits &= bits - 1;
            let i = w * 64 + b;
            let e = clap_event_param_value {
                header: clap_event_header { size: 48, time, space_id: 0, type_: EV_PARAM_VALUE, flags: 0 },
                param_id: param_id(i),
                cookie: ptr::null_mut(),
                note_id: -1,
                port_index: -1,
                channel: -1,
                key: -1,
                value: s.values.get(i),
            };
            ((*out).try_push)(out, ptr::addr_of!(e).cast());
        }
        w += 1;
    }
}
pub(crate) unsafe fn push_pending(s: &mut Inst, out: *const clap_output_events) {
    let mut k = 0;
    while let Some(p) = next_pending(s, k) {
        let id = param_id(p.index);
        if p.kind == EV_PARAM_VALUE {
            apply(s, p.index, p.value);
            if !out.is_null() {
                let e = clap_event_param_value {
                    header: clap_event_header { size: 48, time: 0, space_id: 0, type_: EV_PARAM_VALUE, flags: 0 },
                    param_id: id,
                    cookie: ptr::null_mut(),
                    note_id: -1,
                    port_index: -1,
                    channel: -1,
                    key: -1,
                    value: p.value,
                };
                ((*out).try_push)(out, ptr::addr_of!(e).cast());
            }
        } else if !out.is_null() {
            let e = clap_event_param_gesture {
                header: clap_event_header { size: 20, time: 0, space_id: 0, type_: p.kind, flags: 0 },
                param_id: id,
            };
            ((*out).try_push)(out, ptr::addr_of!(e).cast());
        }
        k += 1;
    }
}
pub(crate) static PARAMS: clap_plugin_params = clap_plugin_params {
    count: params_count,
    get_info: params_info,
    get_value: params_value,
    value_to_text: params_to_text,
    text_to_value: params_from_text,
    flush: params_flush,
};
