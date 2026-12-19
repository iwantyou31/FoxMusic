#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cc scripts/mini-test.c -o "$work/check" $(pkg-config --cflags --libs webkit2gtk-4.1 ayatana-appindicator3-0.1 json-glib-1.0 sqlite3 fftw3f libpipewire-0.3 xcb) -lm
export XDG_RUNTIME_DIR="$work" XDG_CONFIG_HOME="$work/config" XDG_DATA_HOME="$work/data"
export XDG_CACHE_HOME="$work/cache" HOME="$work" GSETTINGS_BACKEND=memory NO_AT_BRIDGE=1
unset DISPLAY WAYLAND_DISPLAY SESSION_MANAGER
ulimit -c 0
dbus-run-session -- bash -eu -c '
  QT_QPA_PLATFORM=offscreen kwin_wayland --virtual --width 1366 --height 900 --socket fox-test --no-lockscreen --no-global-shortcuts >"$HOME/kwin.log" 2>&1 &
  pid=$!
  trap "kill $pid 2>/dev/null || true; wait $pid || true" EXIT
  for i in {1..100}; do
    [[ -S "$HOME/fox-test" ]] && break
    sleep .05
  done
  [[ -S "$HOME/fox-test" ]] || { tail "$HOME/kwin.log"; exit 1; }
  GDK_BACKEND=wayland WAYLAND_DISPLAY=fox-test timeout 22 "$HOME/check" || { tail "$HOME/kwin.log"; exit 1; }
'
