#!/bin/sh
# Builds the helper and installs it to ~/.local/bin/quick-cli-term
set -e
dir=$(cd "$(dirname "$0")" && pwd)
[ -f "$dir/helper/Cargo.toml" ] || { echo "helper/ is missing: reinstall the plugin" >&2; exit 1; }
export CARGO_TARGET_DIR="${XDG_CACHE_HOME:-$HOME/.cache}/quick-cli-build"
build="cargo build --release --locked --manifest-path '$dir/helper/Cargo.toml'"
if command -v cargo >/dev/null && command -v cc >/dev/null; then
    sh -c "$build"
elif command -v nix-shell >/dev/null; then
    nix-shell -p cargo rustc gcc --run "$build"
else
    echo "Install cargo and a C compiler, then run this again." >&2
    exit 1
fi
install -Dm755 "$CARGO_TARGET_DIR/release/quick-cli-term" "$HOME/.local/bin/quick-cli-term"
echo "Installed. Press Restart in the CLI tab."
