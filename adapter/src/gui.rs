// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The page: clap.gui with the webview API, clap.webview/3 (only when the package carries one).
#![allow(unused_imports)]

use crate::*;

pub(crate) static WEBVIEW_API: &[u8] = b"webview\0";
pub(crate) static PAGE: &[u8] = b"index.html";
pub(crate) unsafe extern "C" fn gui_api(_p: *const clap_plugin, api: *const c_char, _floating: bool) -> bool {
    streq(api, WEBVIEW_API)
}
pub(crate) unsafe extern "C" fn gui_preferred(_p: *const clap_plugin, api: *mut *const c_char, floating: *mut bool) -> bool {
    if !api.is_null() {
        *api = WEBVIEW_API.as_ptr().cast();
    }
    if !floating.is_null() {
        *floating = false;
    }
    true
}
pub(crate) unsafe extern "C" fn gui_true(_p: *const clap_plugin) -> bool {
    true
}
pub(crate) unsafe extern "C" fn gui_create(_p: *const clap_plugin, api: *const c_char, _floating: bool) -> bool {
    streq(api, WEBVIEW_API)
}
pub(crate) unsafe extern "C" fn gui_scale(_p: *const clap_plugin, _scale: f64) -> bool {
    false
}
/** The smallest page (clap.gui adjust_size, set_size, a resize the page asks for): a row of controls and its title. */
pub(crate) const GUI_MIN_W: u32 = 240;
pub(crate) const GUI_MIN_H: u32 = 120;
/** Its page's size now: what the host set or took, else what it was built with (the layout's size). */
pub(crate) unsafe extern "C" fn gui_size(p: *const clap_plugin, w: *mut u32, h: *mut u32) -> bool {
    if w.is_null() || h.is_null() {
        return false;
    }
    let s = front(p);
    *w = if s.gui_w > 0 { s.gui_w } else { cfg_u32(296) };
    *h = if s.gui_h > 0 { s.gui_h } else { cfg_u32(300) };
    true
}
/** clap_gui_resize_hints: resizable both ways, no aspect ratio kept (the page lays itself out at any size). */
pub(crate) unsafe extern "C" fn gui_hints(_p: *const clap_plugin, hints: *mut c_void) -> bool {
    if hints.is_null() {
        return false;
    }
    let h = hints as *mut u8;
    *h = 1; // can_resize_horizontally
    *h.add(1) = 1; // can_resize_vertically
    *h.add(2) = 0; // preserve_aspect_ratio
    ptr::write_unaligned(h.add(4) as *mut u32, 0); // aspect_ratio_width
    ptr::write_unaligned(h.add(8) as *mut u32, 0); // aspect_ratio_height
    true
}
/** The nearest size it takes: at least the smallest. */
pub(crate) unsafe extern "C" fn gui_adjust(_p: *const clap_plugin, w: *mut u32, h: *mut u32) -> bool {
    if w.is_null() || h.is_null() {
        return false;
    }
    *w = (*w).max(GUI_MIN_W);
    *h = (*h).max(GUI_MIN_H);
    true
}
pub(crate) unsafe extern "C" fn gui_set_size(p: *const clap_plugin, w: u32, h: u32) -> bool {
    if w < GUI_MIN_W || h < GUI_MIN_H {
        return false;
    }
    let s = front(p);
    s.gui_w = w;
    s.gui_h = h;
    true
}
/** The page asks for a size (its content's): the host asked to resize (clap.gui request_resize, host side) — taken, it
 *  is the size now (gui.h: the host need not call set_size). False: the host has no gui extension or refused. */
pub(crate) unsafe fn page_resize(s: &mut Front, w: u32, h: u32) -> bool {
    let (w, h) = (w.max(GUI_MIN_W), h.max(GUI_MIN_H));
    if s.host.is_null() {
        return false;
    }
    let gui = ((*s.host).get_extension)(s.host, b"clap.gui\0".as_ptr().cast()) as *const clap_host_gui;
    if gui.is_null() || !((*gui).request_resize)(s.host, w, h) {
        return false;
    }
    s.gui_w = w;
    s.gui_h = h;
    true
}
pub(crate) unsafe extern "C" fn gui_window(_p: *const clap_plugin, _window: *const c_void) -> bool {
    true
}
pub(crate) unsafe extern "C" fn gui_title(_p: *const clap_plugin, _title: *const c_char) {}
pub(crate) static GUI: clap_plugin_gui = clap_plugin_gui {
    is_api_supported: gui_api,
    get_preferred_api: gui_preferred,
    create: gui_create,
    destroy: page_gone,
    set_scale: gui_scale,
    get_size: gui_size,
    can_resize: gui_true,
    get_resize_hints: gui_hints,
    adjust_size: gui_adjust,
    set_size: gui_set_size,
    set_parent: gui_window,
    set_transient: gui_window,
    suggest_title: gui_title,
    show: gui_true,
    hide: gui_true,
};

/** Where the host found the plugin (clap_entry.init): its bundle's folder, as the host's file system names it. */
pub(crate) static mut BUNDLE: [u8; 1024] = [0; 1024];

/** The page: `index.html` beside `module.wasm` in the bundle, as a `file:` URI under the path the host gave at init — a
 *  host maps such a URI to wherever it keeps the bundle's files (clap.webview/3). Returns the length of the URI with its
 *  NUL, written as far as there is room; 0 when the host gave no path (a module without a bundle has no page). */
pub(crate) unsafe extern "C" fn webview_uri(_p: *const clap_plugin, uri: *mut c_char, cap: u32) -> i32 {
    if BUNDLE[0] == 0 {
        return 0;
    }
    let mut buf = [0u8; 1100];
    let mut n = 0;
    for &c in b"file://" {
        buf[n] = c;
        n += 1;
    }
    if BUNDLE[0] != b'/' {
        buf[n] = b'/';
        n += 1;
    }
    let mut i = 0;
    while BUNDLE[i] != 0 {
        buf[n] = BUNDLE[i];
        n += 1;
        i += 1;
    }
    if buf[n - 1] != b'/' {
        buf[n] = b'/';
        n += 1;
    }
    for &c in PAGE {
        buf[n] = c;
        n += 1;
    }
    if !uri.is_null() && cap > 0 {
        copy_text(uri, cap as usize, buf.as_ptr(), n);
    }
    n as i32 + 1
}
pub(crate) unsafe extern "C" fn webview_resource(_p: *const clap_plugin, _path: *const c_char, _mime: *mut c_char, _cap: u32, _stream: *const clap_ostream) -> bool {
    false
}
