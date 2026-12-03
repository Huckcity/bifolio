//! Browser WebAssembly bindings for Bifolio Studio (stub — implemented in WS-7).

use wasm_bindgen::prelude::*;

/// Return the Bifolio WASM engine version string.
#[wasm_bindgen]
pub fn bifolio_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Return the free-tier browser segment cap defined in `bifolio-core`.
#[wasm_bindgen]
pub fn free_segment_limit() -> usize {
    bifolio_core::LicenceTier::FREE_MAX_SEGMENTS
}
