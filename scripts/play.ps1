# Windows entry point for scripts/play.sh: runs it under WSL, where the Rust
# toolchain lives, and forwards every argument.
#
# Usage: scripts\play.ps1 [SCENARIO] [OPTIONS...]
#   scripts\play.ps1
#   scripts\play.ps1 outrage_bubble --seed 7
#   scripts\play.ps1 --list
#
# Set $env:TABBOZ_WSL_DISTRO to pick a WSL distribution (default: WSL's own).
# Unless CARGO_TARGET_DIR is already set inside WSL, builds go to
# ~/.cache/open-tabboz-target on the Linux filesystem, which is much faster
# than a target/ directory under /mnt/c.
$root = Split-Path -Parent $PSScriptRoot
$launcher = 'export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$HOME/.cache/open-tabboz-target}; exec bash scripts/play.sh ${1+"$@"}'
$wslArgs = @()
if ($env:TABBOZ_WSL_DISTRO) { $wslArgs += @('-d', $env:TABBOZ_WSL_DISTRO) }
$wslArgs += @('--cd', $root, '-e', 'bash', '-lc', $launcher, 'play.sh') + $args
& wsl.exe @wslArgs
exit $LASTEXITCODE
