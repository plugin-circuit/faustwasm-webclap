// Copyright (c) 2026 Mani Weber
// SPDX-License-Identifier: MIT

//! The state (ext/state.h): the controls' values saved and loaded by their CLAP ids.
#![allow(unused_imports)]

use crate::*;

// the state: "FCS1", how many controls, each its CLAP id and its value — the controls where the hand left them, found
// again by their id when the patch changed (a control added, removed or moved keeps or drops its own value)
pub(crate) unsafe extern "C" fn state_save(p: *const clap_plugin, stream: *const clap_ostream) -> bool {
    let s = front(p);
    // (the controls: a bargraph is the patch's to tell, not a setting)
    let n = controls();
    let mut head = [0u8; 8];
    head[..4].copy_from_slice(b"FCS1");
    head[4..].copy_from_slice(&(n as u32).to_le_bytes());
    if !write_all(stream, head.as_ptr(), 8) {
        return false;
    }
    let mut i = 0;
    while i < params() {
        if is_output(i) {
            i += 1;
            continue;
        }
        let mut b = [0u8; 12];
        b[..4].copy_from_slice(&param_id(i).to_le_bytes());
        b[4..].copy_from_slice(&value_of(s, i).to_le_bytes());
        if !write_all(stream, b.as_ptr(), 12) {
            return false;
        }
        i += 1;
    }
    true
}
pub(crate) unsafe fn write_all(stream: *const clap_ostream, from: *const u8, len: usize) -> bool {
    let mut done = 0;
    while done < len {
        let w = ((*stream).write)(stream, from.add(done).cast(), (len - done) as u64);
        if w <= 0 {
            return false;
        }
        done += w as usize;
    }
    true
}
pub(crate) unsafe fn read_all(stream: *const clap_istream, to: *mut u8, len: usize) -> bool {
    let mut done = 0;
    while done < len {
        let r = ((*stream).read)(stream, to.add(done).cast(), (len - done) as u64);
        if r <= 0 {
            return false;
        }
        done += r as usize;
    }
    true
}
pub(crate) unsafe extern "C" fn state_load(p: *const clap_plugin, stream: *const clap_istream) -> bool {
    let s = front(p);
    let mut head = [0u8; 8];
    if !read_all(stream, head.as_mut_ptr(), 8) || &head[..4] != b"FCS1" {
        say(s, LOG_ERROR, b"faustwasm-webclap: state: not a state of this plugin (no FCS1 head) - the settings stay as they are\0");
        return false;
    }
    let n = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
    // read whole, then taken whole: a stream cut short changes nothing (it took the values before the cut, and the host
    // was not told — its knobs showed the old ones; review 2026-11-20, R1)
    // (as many as the patch has, taken for the load and given back)
    let (Some(next), Some(given)) = (zeroed::<f64>(params()), zeroed::<u8>(params())) else {
        say(s, LOG_ERROR, b"faustwasm-webclap: state: no memory to read it into - the settings stay as they are\0");
        return false;
    };
    let taken = |next: &mut [f64], given: &mut [u8]| {
        free(next.as_mut_ptr().cast());
        free(given.as_mut_ptr().cast());
    };
    let mut k = 0;
    while k < n {
        let mut b = [0u8; 12];
        if !read_all(stream, b.as_mut_ptr(), 12) {
            say(s, LOG_ERROR, b"faustwasm-webclap: state: cut short - nothing of it is taken, the settings stay as they are\0");
            taken(next, given);
            return false;
        }
        // (a saved value of a control this build has no more is read and dropped)
        let i = index_of(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if i != usize::MAX {
            let mut v = [0u8; 8];
            v.copy_from_slice(&b[4..]);
            next[i] = f64::from_le_bytes(v);
            given[i] = 1;
        }
        k += 1;
    }
    begin_load(s);
    let mut i = 0;
    while i < params() {
        if given[i] != 0 {
            load(s, i, next[i]);
        }
        i += 1;
    }
    end_load(s);
    taken(next, given);
    // (the values changed without the host's doing: it reads them again — its lanes and its knobs show the state's)
    rescan_values(s);
    true
}
pub(crate) static STATE: clap_plugin_state = clap_plugin_state { save: state_save, load: state_load };
