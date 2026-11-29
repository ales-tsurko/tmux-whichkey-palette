#!/usr/bin/env bash
# Bind the palette key after TPM has sourced the plugin.
set -euo pipefail

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
tmux_bin=${WKP_TMUX:-tmux}
key=$("$tmux_bin" show-options -gqv @whichkey_palette_key 2>/dev/null || true)
key=${key:-e}
config=$("$tmux_bin" show-options -gqv @whichkey_palette_config 2>/dev/null || true)
if [[ -z $config ]]; then
    config=${XDG_CONFIG_HOME:-$HOME/.config}/tmux/whichkey-palette.toml
fi
config=${config/#\~/$HOME}
dim_option=$("$tmux_bin" show-options -gqv @whichkey_palette_dim_option 2>/dev/null || true)

binary=${WKP_BIN:-$(command -v tmux-whichkey-palette 2>/dev/null || true)}
if [[ -z $binary ]]; then
    binary=${CARGO_HOME:-$HOME/.cargo}/bin/tmux-whichkey-palette
fi

"$tmux_bin" bind-key -T prefix "$key" run-shell \
    "$root/scripts/open.sh '#{q:client_name}' '#{q:window_id}' '#{q:pane_id}' '#{q:pane_current_path}' '$config' '$dim_option' '$binary'"

if [[ ! -x $binary ]]; then
    if [[ -n ${WKP_BIN:-} ]]; then
        "$tmux_bin" display-message "tmux-whichkey-palette: WKP_BIN is not executable"
    elif ! command -v cargo >/dev/null 2>&1; then
        "$tmux_bin" display-message "tmux-whichkey-palette: install Rust and run just install"
    else
        "$tmux_bin" display-message "tmux-whichkey-palette: installing binary..."
        if cargo install --path "$root" --locked --force >/dev/null 2>&1; then
            "$tmux_bin" display-message "tmux-whichkey-palette: binary installed"
        else
            "$tmux_bin" display-message "tmux-whichkey-palette: install failed, run just install"
        fi
    fi
fi
