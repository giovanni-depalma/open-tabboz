//! WebAssembly bindings for `tabboz-core`.
//!
//! This crate only translates data between JavaScript and the engine; it
//! contains no game rules.

use wasm_bindgen::prelude::wasm_bindgen;

/// Returns the version of the underlying `tabboz-core` engine.
#[wasm_bindgen]
#[must_use]
pub fn version() -> String {
    tabboz_core::version().to_owned()
}

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn version_matches_core() {
        assert_eq!(version(), tabboz_core::version());
    }
}
