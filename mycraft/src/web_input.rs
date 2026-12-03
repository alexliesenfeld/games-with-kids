//! Browser input plumbing (wasm-only).
//!
//! Right-drag camera orbit: when the right button goes down we capture the
//! pointer on the game canvas (`setPointerCapture`). The browser then keeps
//! delivering mousemove events to the canvas even when the cursor travels
//! outside the window, so the camera turn never cuts out mid-drag — and
//! unlike Pointer Lock there is no "mouse pointer is hidden" banner and the
//! OS cursor keeps working normally.
//!
//! The JS lives in `mycraft-web.js` (plain script, `window` global — Safari
//! rejects wasm-bindgen's inline ES-module imports).

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = window)]
    fn setupRightDragCapture();

    #[wasm_bindgen(js_namespace = window)]
    fn setFullscreen(on: bool);
}

/// Install once at startup (wasm only).
pub fn setup() {
    setupRightDragCapture();
}

/// Enter/leave browser fullscreen (mycraft-web.js `setFullscreen`).
pub fn set_fullscreen(on: bool) {
    setFullscreen(on);
}
