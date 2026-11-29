#!/usr/bin/env bash
# Open the which-key palette popup for one tmux client.
set -euo pipefail

main() {
    parse_args "$@"
    snapshot
    read_meta
    dim
    open_popup
}

parse_args() {
    client=${1:?client}
    window=${2:?window}
    pane=${3:?pane}
    directory=${4:-$PWD}
    config=${5:-}
    dim_option=${6:-}

    tmux_bin=${WKP_TMUX:-tmux}
    binary=${7:-${WKP_BIN:-}}
    if [[ -z $binary ]]; then
        binary=$(command -v tmux-whichkey-palette 2>/dev/null || true)
    fi
    if [[ -z $binary ]]; then
        for candidate in \
            "${CARGO_HOME:-$HOME/.cargo}/bin/tmux-whichkey-palette" \
            "/opt/homebrew/bin/tmux-whichkey-palette" \
            "/usr/local/bin/tmux-whichkey-palette"; do
            if [[ -x $candidate ]]; then
                binary=$candidate
                break
            fi
        done
    fi
    snapshot_file=$(mktemp -t whichkey-palette.XXXXXX)
    dim_window=
    trap cleanup EXIT
    trap 'exit 130' INT
    trap 'exit 143' HUP TERM
}

snapshot() {
    if [[ ! -x $binary ]]; then
        "$tmux_bin" display-message -c "$client" \
            "tmux-whichkey-palette: install with \`just install\`"
        exit 0
    fi

    local format='#{key_table}	#{key_string}	#{key_note}	#{key_command}'
    # A non-whitespace separator keeps an empty height option in place.
    local sep=$'\x1f'
    local meta="__WKP_META__${sep}#{client_width}${sep}#{client_height}${sep}#{status}${sep}#{status-position}${sep}#{@whichkey_palette_height}${sep}#{E:menu-style}${sep}#{E:menu-selected-style}${sep}#{E:menu-border-style}"
    "$tmux_bin" display-message -c "$client" -p "$meta" \
        \; display-message -c "$client" -p '__WKP_BINDINGS__' \
        \; list-keys -a -F "$format" \
        \; display-message -c "$client" -p '__WKP_COMMANDS__' \
        \; list-commands >"$snapshot_file" 2>/dev/null || exit 0
}

read_meta() {
    local output first
    output=$(<"$snapshot_file")
    first=${output%%$'\n'*}
    IFS=$'\x1f' read -r _ width client_height status_value status_position height \
        menu_style selected_style border_style <<< "$first"
    [[ $width =~ ^[0-9]+$ && $client_height =~ ^[0-9]+$ ]] || exit 0
    [[ $height =~ ^[0-9]+$ ]] || height=16
    case "$status_value" in
        off | 0) status_lines=0 ;;
        on | 1 | '') status_lines=1 ;;
        [2-9]) status_lines=$status_value ;;
        *) status_lines=1 ;;
    esac
    [[ $status_position == top ]] || status_lines=0
    if (( height > client_height - status_lines )); then
        height=$((client_height - status_lines))
    fi
    if (( height < 8 )); then
        exit 0
    fi
}

dim() {
    local count

    [[ -n $window && -n $dim_option ]] || return 0
    "$tmux_bin" wait-for -L "dim-$window" 2>/dev/null || true
    count=$("$tmux_bin" show-options -wqv -t "$window" "$dim_option" 2>/dev/null || true)
    count=${count:-0}
    if ! "$tmux_bin" set-option -w -t "$window" "$dim_option" $((count + 1)) 2>/dev/null; then
        "$tmux_bin" wait-for -U "dim-$window" 2>/dev/null || true
        return 0
    fi
    "$tmux_bin" wait-for -U "dim-$window" 2>/dev/null || true
    dim_window=$window
}

release_dim() {
    local count

    [[ -n ${dim_window:-} && -n ${dim_option:-} ]] || return 0
    "$tmux_bin" wait-for -L "dim-$dim_window" 2>/dev/null || true
    count=$("$tmux_bin" show-options -wqv -t "$dim_window" "$dim_option" 2>/dev/null || true)
    count=${count:-0}
    if (( count > 1 )); then
        "$tmux_bin" set-option -w -t "$dim_window" "$dim_option" $((count - 1)) 2>/dev/null || true
    else
        "$tmux_bin" set-option -w -t "$dim_window" -u "$dim_option" 2>/dev/null || true
    fi
    "$tmux_bin" wait-for -U "dim-$dim_window" 2>/dev/null || true
    dim_window=
}

cleanup() {
    release_dim
    rm -f "${snapshot_file:-}"
}

open_popup() {
    local style_args=()
    [[ -n $menu_style ]] && style_args=(-s "$menu_style")

    local env_args=(
        -e "WKP_CLIENT=$client"
        -e "WKP_WINDOW=$window"
        -e "WKP_PANE=$pane"
        -e "WKP_TMUX=$tmux_bin"
        -e "WKP_DATA=$snapshot_file"
        -e "WKP_MENU_STYLE=$menu_style"
        -e "WKP_SELECTED_STYLE=$selected_style"
        -e "WKP_BORDER_STYLE=$border_style"
        -e "WKP_TIMING=${WKP_TIMING:-}"
    )
    [[ -n $config ]] && env_args+=(-e "WKP_CONFIG=$config")

    "$tmux_bin" display-popup -c "$client" -t "$window" -E -B \
        -x 0 -y $((status_lines + height)) -w "$width" -h "$height" -d "$directory" \
        "${style_args[@]}" "${env_args[@]}" "$binary"
}

main "$@"
