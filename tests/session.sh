#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
d=$(mktemp -d)
export XDG_RUNTIME_DIR="$d" XDG_CONFIG_HOME="$d/config" NIDO_PROJECTS_DIRS="$d/demo" PATH="$d:$PATH"
mkdir "$d/demo"
cp examples/nixos.toml "$d/demo/.workspacerc.toml"
cat > "$d/mmsg" <<'EOF'
#!/bin/sh
case "$2" in
all-tags) echo '{"all_tags":[{"monitor":"eDP-1","tags":[{"index":1,"client_count":0}]}]}' ;;
all-clients) jq -nR '[inputs|{pid:tonumber,monitor:"eDP-1",tags:[1],is_focused:true}]|{clients:.}' < "$XDG_RUNTIME_DIR/pids";;
*) echo "$2" >> "$XDG_RUNTIME_DIR/calls";;
esac
EOF
cat > "$d/alacritty" <<'EOF'
#!/bin/sh
echo $$ >> "$XDG_RUNTIME_DIR/pids"
EOF
touch "$d/pids"
chmod +x "$d/mmsg" "$d/alacritty"
n=target/debug/nido
$n daemon & daemonpid=$!
trap 'kill "$daemonpid" || true; rm -rf "$d"' EXIT
sleep .15
$n allow "$d/demo"
$n open "$d/demo" & one=$!
$n open "$d/demo"
wait "$one"
cat "$d/calls"; test "$(wc -l < "$d/pids")" = 3
timeout .5 "$n" watch --json | jq -e '.active.name=="nixOS"'
echo '# changed' >> "$d/demo/.workspacerc.toml"
if "$n" open "$d/demo"; then exit 1; fi
echo OK
