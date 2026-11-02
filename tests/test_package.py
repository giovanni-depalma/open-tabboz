"""Tests for the installed ``open_tabboz`` package and its native module."""

from importlib.metadata import version

import open_tabboz
from open_tabboz import _core


def test_version_matches_native_module() -> None:
    """``__version__`` is the version reported by the Rust engine."""
    assert open_tabboz.__version__ == _core.version()


def test_version_matches_rust_crate() -> None:
    """The engine version equals the distribution version taken from ``Cargo.toml``."""
    assert _core.version() == version("open-tabboz")
