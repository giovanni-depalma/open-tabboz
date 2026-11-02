//! Python bindings (via `pyo3`) for `tabboz-core`, importable as `open_tabboz._core`.
//!
//! This crate only translates data between Python and the engine; it contains
//! no game rules.

use pyo3::prelude::*;

/// Returns the version of the underlying `tabboz-core` engine.
#[pyfunction]
fn version() -> &'static str {
    tabboz_core::version()
}

/// Native module `open_tabboz._core`.
#[pymodule]
fn _core(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(version, m)?)
}
