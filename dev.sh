#!/bin/bash
trap 'kill 0' EXIT

Xwayland -nocursor -terminate -fullscreen -geometry 1920x1080 :1 >/dev/null 2>&1 &
sleep 0.5
env -u WAYLAND_DISPLAY DISPLAY=:1 WLR_RENDERER=pixman sway -c ~/chatr-ui/sway.conf >/dev/null 2>&1 &
sleep 0.5

export WAYLAND_DISPLAY=$(ls -t /run/user/$(id -u)/wayland-* 2>/dev/null | grep -v '\.lock$' | head -n1 | xargs basename)
export SWAYSOCK=$(ls -t /run/user/$(id -u)/sway-ipc.*.sock 2>/dev/null | head -n1)

bash -c 'while true; do ~/chatr-ui/target/debug/chatr-ui 2>/dev/null; sleep 0.2; done' &
cargo watch -w src -w Cargo.toml -x build -s "pkill -x chatr-ui || true"
