#!/usr/bin/env bash
# Isolation guard for Zohara Desktop test scripts.
# Ensures tests never touch the owner's real HOME, XDG dirs, D-Bus, or running Wayland/X11 desktop.
# No environment variable may disable or skip this guard.

_zohara_orig_home="${HOME:-}"
if [[ -n "$_zohara_orig_home" ]]; then
    export CARGO_HOME="${CARGO_HOME:-$_zohara_orig_home/.cargo}"
    export RUSTUP_HOME="${RUSTUP_HOME:-$_zohara_orig_home/.rustup}"
    export GIT_CONFIG_GLOBAL="${GIT_CONFIG_GLOBAL:-$_zohara_orig_home/.gitconfig}"
fi

ZOHARA_TEST_ROOT="$(mktemp -d "${TMPDIR:-/tmp}/zohara-test.XXXXXX")"
export ZOHARA_TEST_ROOT

mkdir -p \
    "$ZOHARA_TEST_ROOT/home" \
    "$ZOHARA_TEST_ROOT/runtime" \
    "$ZOHARA_TEST_ROOT/config" \
    "$ZOHARA_TEST_ROOT/data" \
    "$ZOHARA_TEST_ROOT/state" \
    "$ZOHARA_TEST_ROOT/cache"
chmod 700 "$ZOHARA_TEST_ROOT/runtime"

export HOME="$ZOHARA_TEST_ROOT/home"
export XDG_RUNTIME_DIR="$ZOHARA_TEST_ROOT/runtime"
export XDG_CONFIG_HOME="$ZOHARA_TEST_ROOT/config"
export XDG_DATA_HOME="$ZOHARA_TEST_ROOT/data"
export XDG_STATE_HOME="$ZOHARA_TEST_ROOT/state"
export XDG_CACHE_HOME="$ZOHARA_TEST_ROOT/cache"

export DBUS_SYSTEM_BUS_ADDRESS="unix:path=$ZOHARA_TEST_ROOT/runtime/system-bus"

unset WAYLAND_DISPLAY DISPLAY DBUS_SESSION_BUS_ADDRESS \
      XDG_SESSION_ID XDG_CURRENT_DESKTOP KDE_SESSION_VERSION KDE_FULL_SESSION \
      SSH_AUTH_SOCK PULSE_SERVER PIPEWIRE_REMOTE XAUTHORITY \
      DBUS_STARTER_ADDRESS DBUS_STARTER_BUS_TYPE

ZOHARA_DBUS_PID=""
if command -v dbus-daemon >/dev/null 2>&1; then
    _dbus_conf="$ZOHARA_TEST_ROOT/runtime/dbus-session.conf"
    cat > "$_dbus_conf" <<EOF
<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <keep_umask/>
  <listen>unix:path=$ZOHARA_TEST_ROOT/runtime/bus</listen>
  <auth>EXTERNAL</auth>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
EOF
    _dbus_addr_file="$ZOHARA_TEST_ROOT/runtime/dbus-addr"
    _dbus_pid_file="$ZOHARA_TEST_ROOT/runtime/dbus-pid"
    if dbus-daemon --config-file="$_dbus_conf" --fork --nopidfile \
        --print-address=3 --print-pid=4 \
        3>"$_dbus_addr_file" 4>"$_dbus_pid_file" 2>/dev/null; then
        DBUS_SESSION_BUS_ADDRESS="$(cat "$_dbus_addr_file")"
        ZOHARA_DBUS_PID="$(cat "$_dbus_pid_file")"
        export DBUS_SESSION_BUS_ADDRESS ZOHARA_DBUS_PID
    fi
fi

zohara_cleanup() {
    if [[ -n "${ZOHARA_DBUS_PID:-}" ]]; then
        kill "$ZOHARA_DBUS_PID" 2>/dev/null || true
        wait "$ZOHARA_DBUS_PID" 2>/dev/null || true
        ZOHARA_DBUS_PID=""
    fi
    if [[ -n "${ZOHARA_TEST_ROOT:-}" && -d "$ZOHARA_TEST_ROOT" ]]; then
        if command -v findmnt >/dev/null 2>&1 && \
           findmnt -rno TARGET 2>/dev/null | grep -qF "$ZOHARA_TEST_ROOT"; then
            echo "GUARD WARN: mount still active under $ZOHARA_TEST_ROOT; not removing" >&2
        else
            rm -rf "$ZOHARA_TEST_ROOT"
        fi
    fi
}
trap zohara_cleanup EXIT

zohara_guard_check() {
    if [[ -z "${ZOHARA_TEST_ROOT:-}" || ! -d "$ZOHARA_TEST_ROOT" ]]; then
        echo "GUARD FAIL: ZOHARA_TEST_ROOT is missing" >&2
        return 1
    fi

    local var
    for var in HOME XDG_RUNTIME_DIR XDG_CONFIG_HOME XDG_DATA_HOME XDG_STATE_HOME XDG_CACHE_HOME; do
        local val="${!var:-}"
        if [[ -z "$val" || "$val" != "$ZOHARA_TEST_ROOT/"* ]]; then
            echo "GUARD FAIL: $var ($val) is not inside ZOHARA_TEST_ROOT ($ZOHARA_TEST_ROOT)" >&2
            return 1
        fi
    done

    for var in DISPLAY SSH_AUTH_SOCK PULSE_SERVER PIPEWIRE_REMOTE XAUTHORITY DBUS_STARTER_ADDRESS DBUS_STARTER_BUS_TYPE; do
        if [[ -n "${!var:-}" ]]; then
            echo "GUARD FAIL: $var must be unset (got '${!var}')" >&2
            return 1
        fi
    done

    if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        if [[ "$WAYLAND_DISPLAY" == */* ]]; then
            echo "GUARD FAIL: WAYLAND_DISPLAY must not contain '/' (got '$WAYLAND_DISPLAY')" >&2
            return 1
        fi
        if [[ ! -e "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ]]; then
            echo "GUARD FAIL: WAYLAND_DISPLAY '$WAYLAND_DISPLAY' has no socket inside XDG_RUNTIME_DIR" >&2
            return 1
        fi
    fi

    if [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" && "$DBUS_SESSION_BUS_ADDRESS" != *"$ZOHARA_TEST_ROOT"* ]]; then
        echo "GUARD FAIL: DBUS_SESSION_BUS_ADDRESS points outside ZOHARA_TEST_ROOT" >&2
        return 1
    fi

    if [[ -z "${DBUS_SYSTEM_BUS_ADDRESS:-}" || "$DBUS_SYSTEM_BUS_ADDRESS" != *"$ZOHARA_TEST_ROOT"* ]]; then
        echo "GUARD FAIL: DBUS_SYSTEM_BUS_ADDRESS must point inside ZOHARA_TEST_ROOT (got '${DBUS_SYSTEM_BUS_ADDRESS:-}')" >&2
        return 1
    fi

    return 0
}

zohara_guard_check || exit 1
