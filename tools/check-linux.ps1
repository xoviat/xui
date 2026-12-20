# Type-checks the Linux-only code (the GTK backend and
# tests/ui_linux.rs) from a machine without GTK development
# packages, so Linux-only compile errors surface before CI.
#
# `cargo clippy` never links, so the sys crates' pkg-config probes
# only need plausible answers: tools/pkg-config.rs is a tiny shim
# that satisfies them. The walk-free equivalent of CI's Linux build:
#
#   powershell -File tools/check-linux.ps1
#
# Artifacts (.tmp/bin/pkg-config.exe, the target's std) are local
# scratch; .tmp/ is gitignored.
$ErrorActionPreference = "Stop"

$root = Split-Path $PSScriptRoot -Parent
$bin = Join-Path $root ".tmp/bin"
New-Item -ItemType Directory -Force -Path $bin | Out-Null

# The shim itself: a plain rustc build, no dependencies.
rustc -O (Join-Path $PSScriptRoot "pkg-config.rs") -o (Join-Path $bin "pkg-config.exe")
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# The GTK sys crates probe pkg-config at build time; point them at
# the shim and allow the cross-target probe.
$env:PKG_CONFIG = Join-Path $bin "pkg-config.exe"
$env:PKG_CONFIG_ALLOW_CROSS = "1"

# Match CI exactly: clippy over all targets with denied warnings,
# including the Linux-only test targets.
$env:RUSTFLAGS = "-D warnings"
$env:RUSTDOCFLAGS = "-D warnings"

rustup target add x86_64-unknown-linux-gnu
if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

Push-Location $root
$code = 0
try {
    cargo clippy --target x86_64-unknown-linux-gnu --all-targets -- -D warnings @args
    $code = $LASTEXITCODE
} finally {
    Pop-Location
}
# `powershell -File` reports the script's own exit code, which
# defaults to 0 — propagate cargo's (a swallowed failure here
# let a broken Linux target pass as "check-linux OK").
exit $code
