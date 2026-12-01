#!/usr/bin/env bash
# Private test host helper for Zohara Desktop checks.
# Requires tests/lib/guard.sh to be sourced first.

ZOHARA_HOST_PID=""
ZOHARA_HOST_KIND=""
ZOHARA_HOST_LIB_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

host_start() {
    local kind="${1:-kwin}"
    local output_count="${2:-1}"
    zohara_guard_check || return 1

    ZOHARA_HOST_KIND="$kind"
    local socket="zohara-test-wayland-$$"

    case "$kind" in
        kwin)
            export KWIN_WAYLAND_NO_PERMISSION_CHECKS=1
            kwin_wayland --virtual --output-count "$output_count" --socket "$socket" >"$ZOHARA_TEST_ROOT/kwin.log" 2>&1 &
            ZOHARA_HOST_PID=$!
            ;;
        zohara)
            echo "host_start zohara: C0 headless compositor not built yet" >&2
            return 1
            ;;
        *)
            echo "host_start: unknown host kind '$kind'" >&2
            return 1
            ;;
    esac

    local i
    for i in $(seq 1 50); do
        if [[ -S "$XDG_RUNTIME_DIR/$socket" ]]; then
            export WAYLAND_DISPLAY="$socket"
            zohara_guard_check || return 1
            return 0
        fi
        if ! kill -0 "$ZOHARA_HOST_PID" 2>/dev/null; then
            echo "host_start: compositor exited early" >&2
            cat "$ZOHARA_TEST_ROOT/kwin.log" >&2 || true
            return 1
        fi
        sleep 0.2
    done

    echo "host_start: timed out waiting for $XDG_RUNTIME_DIR/$socket" >&2
    host_stop
    return 1
}

host_stop() {
    if [[ -n "${ZOHARA_HOST_PID:-}" ]]; then
        kill "$ZOHARA_HOST_PID" 2>/dev/null || true
        wait "$ZOHARA_HOST_PID" 2>/dev/null || true
        ZOHARA_HOST_PID=""
    fi
    unset WAYLAND_DISPLAY
}

host_screenshot() {
    local out_path="$1"
    zohara_guard_check || return 1
    case "$ZOHARA_HOST_KIND" in
        kwin)
            spectacle -b -n -f -o "$out_path" >/dev/null 2>&1
            ;;
        *)
            echo "host_screenshot: unsupported host '$ZOHARA_HOST_KIND'" >&2
            return 1
            ;;
    esac
}

_host_fake_input_bin() {
    local manifest="$ZOHARA_HOST_LIB_DIR/fake-input/Cargo.toml"
    local bin="$ZOHARA_HOST_LIB_DIR/fake-input/target/debug/zohara-test-fake-input"
    if [[ ! -x "$bin" ]]; then
        cargo build --manifest-path "$manifest" >/dev/null
    fi
    echo "$bin"
}

host_click() {
    local x="$1"
    local y="$2"
    zohara_guard_check || return 1
    local bin
    bin="$(_host_fake_input_bin)"
    "$bin" click "$x" "$y"
}

host_move() {
    local x="$1"
    local y="$2"
    zohara_guard_check || return 1
    local bin
    bin="$(_host_fake_input_bin)"
    "$bin" move "$x" "$y"
}

host_key() {
    local keycode="$1"
    zohara_guard_check || return 1
    local bin
    bin="$(_host_fake_input_bin)"
    "$bin" key "$keycode"
}
