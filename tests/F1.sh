#!/usr/bin/env bash
set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
GUARD="$REPO_ROOT/tests/lib/guard.sh"

# 1. Guard script must exist
if [[ ! -f "$GUARD" ]]; then
    echo "FAIL: $GUARD does not exist" >&2
    exit 1
fi

REAL_HOME="$HOME"
EXPECTED_CARGO="${CARGO_HOME:-$REAL_HOME/.cargo}"
EXPECTED_RUSTUP="${RUSTUP_HOME:-$REAL_HOME/.rustup}"
EXPECTED_GIT_CFG="${GIT_CONFIG_GLOBAL:-$REAL_HOME/.gitconfig}"

# 2. Source guard in a subshell and verify isolation + preserved tool vars
(
    export WAYLAND_DISPLAY="wayland-0"
    export DISPLAY=":0"
    export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/1000/bus"
    export DBUS_SYSTEM_BUS_ADDRESS="unix:path=/run/dbus/system_bus_socket"
    export SSH_AUTH_SOCK="/tmp/ssh-agent.sock"
    export PULSE_SERVER="unix:/run/user/1000/pulse/native"
    export PIPEWIRE_REMOTE="pipewire-0"
    export XAUTHORITY="/tmp/xauth"
    export DBUS_STARTER_ADDRESS="unix:path=/run/user/1000/bus"
    export DBUS_STARTER_BUS_TYPE="session"

    # shellcheck source=tests/lib/guard.sh
    source "$GUARD"

    zohara_guard_check

    [[ "$HOME" != "$REAL_HOME" ]] || { echo "FAIL: HOME not replaced"; exit 1; }
    [[ "$XDG_RUNTIME_DIR" == "$ZOHARA_TEST_ROOT/"* ]] || { echo "FAIL: XDG_RUNTIME_DIR not in temp root"; exit 1; }
    [[ "$XDG_CONFIG_HOME" == "$ZOHARA_TEST_ROOT/"* ]] || { echo "FAIL: XDG_CONFIG_HOME not in temp root"; exit 1; }
    [[ "$XDG_DATA_HOME" == "$ZOHARA_TEST_ROOT/"* ]] || { echo "FAIL: XDG_DATA_HOME not in temp root"; exit 1; }
    [[ "$XDG_STATE_HOME" == "$ZOHARA_TEST_ROOT/"* ]] || { echo "FAIL: XDG_STATE_HOME not in temp root"; exit 1; }
    [[ "$XDG_CACHE_HOME" == "$ZOHARA_TEST_ROOT/"* ]] || { echo "FAIL: XDG_CACHE_HOME not in temp root"; exit 1; }

    [[ "$CARGO_HOME" == "$EXPECTED_CARGO" ]] || { echo "FAIL: CARGO_HOME changed: $CARGO_HOME != $EXPECTED_CARGO"; exit 1; }
    [[ "$RUSTUP_HOME" == "$EXPECTED_RUSTUP" ]] || { echo "FAIL: RUSTUP_HOME changed: $RUSTUP_HOME != $EXPECTED_RUSTUP"; exit 1; }
    [[ "$GIT_CONFIG_GLOBAL" == "$EXPECTED_GIT_CFG" ]] || { echo "FAIL: GIT_CONFIG_GLOBAL changed: $GIT_CONFIG_GLOBAL != $EXPECTED_GIT_CFG"; exit 1; }

    [[ -z "${WAYLAND_DISPLAY:-}" ]] || { echo "FAIL: WAYLAND_DISPLAY should be unset after guard init"; exit 1; }
    [[ -z "${DISPLAY:-}" ]] || { echo "FAIL: DISPLAY should be unset after guard init"; exit 1; }
    [[ -z "${SSH_AUTH_SOCK:-}" ]] || { echo "FAIL: SSH_AUTH_SOCK should be unset"; exit 1; }
    [[ -z "${PULSE_SERVER:-}" ]] || { echo "FAIL: PULSE_SERVER should be unset"; exit 1; }
    [[ -z "${PIPEWIRE_REMOTE:-}" ]] || { echo "FAIL: PIPEWIRE_REMOTE should be unset"; exit 1; }
    [[ -z "${XAUTHORITY:-}" ]] || { echo "FAIL: XAUTHORITY should be unset"; exit 1; }
    [[ -z "${DBUS_STARTER_ADDRESS:-}" ]] || { echo "FAIL: DBUS_STARTER_ADDRESS should be unset"; exit 1; }
    [[ -z "${DBUS_STARTER_BUS_TYPE:-}" ]] || { echo "FAIL: DBUS_STARTER_BUS_TYPE should be unset"; exit 1; }

    # Private D-Bus must not point to host bus
    if [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" && "$DBUS_SESSION_BUS_ADDRESS" != *"$ZOHARA_TEST_ROOT"* ]]; then
        echo "FAIL: DBUS_SESSION_BUS_ADDRESS points outside test root: $DBUS_SESSION_BUS_ADDRESS"
        exit 1
    fi
    if [[ -z "${DBUS_SYSTEM_BUS_ADDRESS:-}" || "$DBUS_SYSTEM_BUS_ADDRESS" != *"$ZOHARA_TEST_ROOT"* ]]; then
        echo "FAIL: DBUS_SYSTEM_BUS_ADDRESS points outside test root: ${DBUS_SYSTEM_BUS_ADDRESS:-}"
        exit 1
    fi

    # Private D-Bus must have NO activatable host session services (no portal/gvfs/kded)
    if command -v dbus-send >/dev/null 2>&1 && [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
        activatable="$(dbus-send --session --dest=org.freedesktop.DBus --type=method_call --print-reply \
            /org/freedesktop/DBus org.freedesktop.DBus.ListActivatableNames 2>/dev/null || true)"
        if echo "$activatable" | grep -qE "portal|gvfs|kded"; then
            echo "FAIL: private D-Bus exposes host activatable services:" >&2
            echo "$activatable" >&2
            exit 1
        fi
    fi
)

# 3. Negative tests: zohara_guard_check must fail on bad display / home / dbus values
(
    # shellcheck source=tests/lib/guard.sh
    source "$GUARD"

    if (WAYLAND_DISPLAY="wayland-0" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted WAYLAND_DISPLAY without socket in temp runtime"
        exit 1
    fi

    if (WAYLAND_DISPLAY="/tmp/evil-wayland" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted absolute WAYLAND_DISPLAY outside temp runtime"
        exit 1
    fi

    if (DISPLAY=":0" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted host DISPLAY"
        exit 1
    fi

    if (HOME="$REAL_HOME" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted real HOME"
        exit 1
    fi

    if (DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/1000/bus" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted host DBUS_SESSION_BUS_ADDRESS"
        exit 1
    fi

    if (DBUS_SYSTEM_BUS_ADDRESS="unix:path=/run/dbus/system_bus_socket" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted host DBUS_SYSTEM_BUS_ADDRESS"
        exit 1
    fi

    if (SSH_AUTH_SOCK="/tmp/ssh.sock" zohara_guard_check) 2>/dev/null; then
        echo "FAIL: zohara_guard_check accepted SSH_AUTH_SOCK"
        exit 1
    fi

    # Positive test: WAYLAND_DISPLAY pointing to a socket inside XDG_RUNTIME_DIR should pass
    touch "$XDG_RUNTIME_DIR/zohara-test-wayland-0"
    WAYLAND_DISPLAY="zohara-test-wayland-0" zohara_guard_check
)

# 4. Bypass attempt: pre-setting ZOHARA_GUARD_INITIALIZED=1 must NOT skip isolation
(
    export ZOHARA_GUARD_INITIALIZED=1
    export WAYLAND_DISPLAY="wayland-0"
    export DISPLAY=":0"
    export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/1000/bus"

    # shellcheck source=tests/lib/guard.sh
    source "$GUARD"

    [[ "$HOME" != "$REAL_HOME" ]] || { echo "FAIL: ZOHARA_GUARD_INITIALIZED=1 bypassed HOME isolation"; exit 1; }
    [[ -z "${WAYLAND_DISPLAY:-}" ]] || { echo "FAIL: ZOHARA_GUARD_INITIALIZED=1 bypassed WAYLAND_DISPLAY unset"; exit 1; }
    [[ -z "${DISPLAY:-}" ]] || { echo "FAIL: ZOHARA_GUARD_INITIALIZED=1 bypassed DISPLAY unset"; exit 1; }
    if [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" && "$DBUS_SESSION_BUS_ADDRESS" != *"$ZOHARA_TEST_ROOT"* ]]; then
        echo "FAIL: ZOHARA_GUARD_INITIALIZED=1 bypassed DBUS isolation"
        exit 1
    fi
)

# 5. zohara_cleanup must kill the private dbus-daemon and remove ZOHARA_TEST_ROOT
(
    # shellcheck source=tests/lib/guard.sh
    source "$GUARD"
    pid="${ZOHARA_DBUS_PID:-}"
    root="$ZOHARA_TEST_ROOT"
    [[ -n "$pid" ]] || { echo "FAIL: ZOHARA_DBUS_PID empty"; exit 1; }
    kill -0 "$pid" || { echo "FAIL: ZOHARA_DBUS_PID $pid not running"; exit 1; }
    zohara_cleanup
    if kill -0 "$pid" 2>/dev/null; then
        echo "FAIL: zohara_cleanup did not kill private dbus-daemon $pid"
        exit 1
    fi
    if [[ -d "$root" ]]; then
        echo "FAIL: zohara_cleanup did not remove $root"
        exit 1
    fi
)

# 6. No new dbus-daemon naming a test folder may survive a run of tests/A1.sh
if [[ -x "$REPO_ROOT/tests/A1.sh" ]]; then
    before_pids="$(pgrep -f 'dbus-daemon.*zohara-test' | sort || true)"
    timeout 900 "$REPO_ROOT/tests/A1.sh" >/dev/null
    after_pids="$(pgrep -f 'dbus-daemon.*zohara-test' | sort || true)"
    new_pids="$(comm -13 <(printf '%s\n' "$before_pids") <(printf '%s\n' "$after_pids") || true)"
    if [[ -n "$new_pids" ]]; then
        echo "FAIL: dbus-daemon(s) survived tests/A1.sh: $new_pids" >&2
        exit 1
    fi
fi

echo "PASS: F1 guard isolation checks passed"

