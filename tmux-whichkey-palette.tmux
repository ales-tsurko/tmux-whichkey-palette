#!/usr/bin/env bash
# TPM runs .tmux files as executable shell scripts, not tmux config.
set -euo pipefail

current_dir=$(CDPATH= cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
tmux run-shell -b "bash '$current_dir/scripts/setup.sh'"
