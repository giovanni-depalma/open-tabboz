"""open-tabboz: a data-driven life-simulation text RPG engine.

The game logic lives in the Rust crate ``tabboz-core``; this package exposes it
through the native module :mod:`open_tabboz._core`.
"""

from open_tabboz._core import version as _engine_version

__all__ = ["__version__"]

__version__: str = _engine_version()
"""Version of the ``tabboz-core`` engine this package was built from."""
