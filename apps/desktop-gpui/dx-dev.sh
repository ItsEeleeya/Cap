#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"

find_dx() {
	if [ -n "${DX_BIN:-}" ] && [ -x "$DX_BIN" ]; then
		echo "$DX_BIN"
		return 0
	fi
	local cargo_dx="${CARGO_HOME:-$HOME/.cargo}/bin/dx"
	if [ -x "$cargo_dx" ] && "$cargo_dx" --version 2>/dev/null | grep -qi "dioxus"; then
		echo "$cargo_dx"
		return 0
	fi
	local path_dx
	path_dx="$(command -v dx 2>/dev/null || true)"
	if [ -n "$path_dx" ] && "$path_dx" --version 2>/dev/null | grep -qi "dioxus"; then
		echo "$path_dx"
		return 0
	fi
	return 1
}

if ! DX="$(find_dx)"; then
	echo "error: Dioxus CLI (dx) not found (note: Homebrew's Deno 'dx' is not Dioxus CLI)." >&2
	echo "Install it with: curl -sSL http://dioxus.dev/install.sh | sh" >&2
	exit 1
fi

has_features=0
for arg in "$@"; do
	case "$arg" in
		--features|--features=*) has_features=1 ;;
	esac
done

args=(serve --hot-patch --bin cap-gpui)
if [ "$has_features" -eq 0 ]; then
	args+=(--features "${CAP_GPUI_DX_FEATURES:-hot-reload}")
fi

exec "$DX" "${args[@]}" "$@"
