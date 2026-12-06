#!/bin/bash
sway -c ~/chatr-ui/sway.conf >/dev/null 2>&1 &
cargo watch -w src -w Cargo.toml -x build -s "pkill -x chatr-ui || true"
