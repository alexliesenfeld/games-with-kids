//! Browser audio backend (wasm-only).
//!
//! Bevy's default audio (rodio/cpal) has no working output backend on
//! wasm32 — it compiles but plays nothing. On the web we route every one-shot
//! through the Web Audio API instead. The JS side lives in `mycraft-web.js`
//! (loaded as a plain script in index.html, exposing `window.playSound`) —
//! Safari rejects wasm-bindgen's inline ES-module imports, so the glue is a
//! regular global instead.
//!
//! - sounds are fetched from `assets/<handle path>`, decoded once, cached
//! - one-shots = BufferSource + Gain at the pre-baked volume/pitch
//! - music = looping BufferSource; starting a new track stops the old one
//! - the AudioContext resumes on the first user gesture (browser autoplay
//!   policy — the PLAY button click releases it)

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window)]
    fn playSound(path: &str, volume: f32, speed: f32, music: bool);
}

/// Play one sound (or switch the looping music bed) through Web Audio.
/// `path` is the asset handle path (e.g. "sounds/coins.wav" or
/// "music/menu_loop.wav"); volume is the already-mixed linear volume.
pub fn play(path: &str, volume: f32, speed: f32, music: bool) {
    playSound(path, volume.max(0.0), speed.max(0.05), music);
}
