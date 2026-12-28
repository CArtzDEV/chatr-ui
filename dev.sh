#!/bin/bash
Xwayland -terminate -fullscreen -geometry 1920x1080 :1 >/dev/null 2>&1 &
sleep 0.5
env -u WAYLAND_DISPLAY DISPLAY=:1 WLR_RENDERER=pixman sway -c ~/chatr-ui/sway.conf >/dev/null 2>&1 &
cargo watch -w src -w Cargo.toml -x build -s "pkill -x chatr-ui || true"
