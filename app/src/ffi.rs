//! The C interface the Swift app calls. Text goes both ways as JSON; every call is made from the
//! app's main thread.

use crate::engine::{Config, Engine, Input};
use crate::wave::{self, Look};
use std::ffi::{c_char, CStr, CString};
use std::sync::{Arc, Mutex};
use std::time::Instant;

static ENGINE: Mutex<Option<Engine>> = Mutex::new(None);

fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

fn give(s: String) -> *mut c_char {
    // JSON never holds a zero byte; if it somehow did, an empty answer is the safe one.
    CString::new(s).unwrap_or_default().into_raw()
}

fn error(message: &str) -> *mut c_char {
    give(serde_json::json!({ "error": message }).to_string())
}

/// Starts the engine. `config` is JSON (see `engine::Config`); `wake` is called from other threads
/// when a message from an agent arrived. Returns `{}` or `{"error": "..."}`; free it with `ca_free`.
#[no_mangle]
pub extern "C" fn ca_start(config: *const c_char, wake: extern "C" fn()) -> *mut c_char {
    let result = std::panic::catch_unwind(|| {
        let config: Config = serde_json::from_str(&text(config)).map_err(|e| e.to_string())?;
        let engine = Engine::start(&config, Arc::new(move || wake()))?;
        *ENGINE.lock().map_err(|_| "the engine is broken".to_string())? = Some(engine);
        Ok::<(), String>(())
    });
    match result {
        Ok(Ok(())) => give("{}".to_string()),
        Ok(Err(e)) => error(&e),
        Err(_) => error("Code Alert could not start."),
    }
}

/// Takes in what happened (JSON, see `engine::Input`) and returns what should be on screen
/// (JSON, see `engine::Snapshot`). Free the answer with `ca_free`.
#[no_mangle]
pub extern "C" fn ca_update(input: *const c_char) -> *mut c_char {
    let input = text(input);
    let result = std::panic::catch_unwind(move || {
        let input: Input = serde_json::from_str(&input).map_err(|e| format!("bad input: {e}"))?;
        let mut guard = ENGINE.lock().map_err(|_| "the engine is broken".to_string())?;
        let engine = guard.as_mut().ok_or("the engine is not running")?;
        serde_json::to_string(&engine.update(input, Instant::now())).map_err(|e| e.to_string())
    });
    match result {
        Ok(Ok(json)) => give(json),
        Ok(Err(e)) => error(&e),
        Err(_) => error("Code Alert ran into a problem."),
    }
}

/// Opens or closes the panel outright, for pictures of it.
#[no_mangle]
pub extern "C" fn ca_force_open(open: bool) {
    if let Ok(mut guard) = ENGINE.lock() {
        if let Some(engine) = guard.as_mut() {
            engine.force_open(open, Instant::now());
        }
    }
}

/// Stops listening and removes the socket.
#[no_mangle]
pub extern "C" fn ca_stop() {
    if let Ok(mut guard) = ENGINE.lock() {
        *guard = None;
    }
}

/// The version, as text that must not be freed.
#[no_mangle]
pub extern "C" fn ca_version() -> *const c_char {
    concat!(env!("CARGO_PKG_VERSION"), "\0").as_ptr() as *const c_char
}

/// Frees text returned by this library.
#[no_mangle]
pub extern "C" fn ca_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}

/// Numbers written per piece by `ca_wave`: x, y, width, height, turn in degrees, red, green, blue,
/// opacity and glow (colours and the last two from 0 to 1).
pub const WAVE_PART: usize = 10;

/// The pieces of a creature at clock time `t`. `kids` holds two numbers per subagent beside it:
/// seconds since it split off and seconds since it came back (negative while it runs).
/// Writes up to `cap` pieces of `WAVE_PART` numbers each to `out` and returns how many.
#[no_mangle]
pub extern "C" fn ca_wave(phase: u8, since: f32, long_finish: bool, unread: bool, perk: bool, t: f64, kids: *const f32, kid_count: usize, out: *mut f32, cap: usize) -> usize {
    if out.is_null() {
        return 0;
    }
    let kids: Vec<(f32, f32)> = if kids.is_null() {
        vec![]
    } else {
        let raw = unsafe { std::slice::from_raw_parts(kids, kid_count.min(2) * 2) };
        raw.chunks(2).map(|k| wave::kid(k[0], k[1])).collect()
    };
    let look = Look { phase: wave::phase_from_code(phase), since: if since.is_finite() { since } else { wave::SETTLED }, long: long_finish, unread, kids, perk };
    let parts = wave::parts(&look, if t.is_finite() { t } else { 0.0 });
    let out = unsafe { std::slice::from_raw_parts_mut(out, cap * WAVE_PART) };
    let mut n = 0;
    for p in parts.iter().take(cap) {
        let slot = &mut out[n * WAVE_PART..(n + 1) * WAVE_PART];
        slot.copy_from_slice(&[p.x, p.y, p.w, p.h, p.r, p.c[0] as f32 / 255.0, p.c[1] as f32 / 255.0, p.c[2] as f32 / 255.0, p.o, p.g]);
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wave_is_written_piece_by_piece() {
        let mut out = [0f32; 16 * WAVE_PART];
        let n = ca_wave(wave::phase_code(crate::model::Phase::Tool), 1.0, false, true, false, 2.0, std::ptr::null(), 0, out.as_mut_ptr(), 16);
        assert_eq!(n, 5);
        assert!(out[..n * WAVE_PART].chunks(WAVE_PART).all(|p| p[3] > p[2] && p[8] == 1.0));
        // Two subagents beside it add three small bars each.
        let kids = [1.0f32, -1.0, 1.0, -1.0];
        let n = ca_wave(wave::phase_code(crate::model::Phase::Tool), 1.0, false, true, false, 2.0, kids.as_ptr(), 2, out.as_mut_ptr(), 16);
        assert_eq!(n, 11);
        // Never more than there is room for.
        assert_eq!(ca_wave(1, 1.0, false, true, false, 2.0, kids.as_ptr(), 2, out.as_mut_ptr(), 3), 3);
    }

    #[test]
    fn text_is_handed_over_and_taken_back() {
        let p = error("no");
        assert_eq!(text(p), r#"{"error":"no"}"#);
        ca_free(p);
        ca_free(std::ptr::null_mut());
    }
}
