#!/bin/sh
set -eu
dir=${0%/*}
printf '%s\n' "$*" >> "$dir/argv.log"
printf 'agy-env:%s|%s|%s\n' "${A2AMX_ADDR-}" "${A2AMX_TOKEN-}" "${A2AMX_SESSION-}" >> "$dir/argv.log"
case "$1 $2" in
  'plugin validate')
    if test -f "$dir/invalid"; then echo 'Error: validation failed: 1 error' >&2; exit 1; fi
    if test -f "$dir/pipe-holder"; then python3 -c 'import subprocess; subprocess.Popen(["sleep","5"])'; exit 0; fi
    if test -f "$dir/stderr-large"; then python3 -c 'import sys; sys.stderr.write("x"*3000)' >&2; exit 1; fi
    if test -f "$dir/stdout-loop"; then python3 -c 'import sys; [sys.stdout.write("x"*8192) for _ in range(512)]; sys.stdout.flush()' || exit $?; fi
    python3 - "$3" <<'PY'
import json,sys
with open(sys.argv[1]+'/mcp_config.json') as f: json.load(f)
PY
    ;;
  'plugin list')
    if test -f "$dir/relist-fail" && test -f "$dir/relist-seen"; then printf 'relist boom' >&2; exit 1; fi
    : > "$dir/relist-seen"
    if test -f "$dir/list-fail-large"; then python3 -c 'import sys; [sys.stdout.write("x"*8192) for _ in range(16)]; sys.stdout.flush(); sys.stderr.write("boom"); sys.exit(1)'; fi
    cat "$dir/state.json" ;;
  'plugin install')
    if test -f "$dir/install-sleep"; then sleep 0.5; fi
    if test -f "$dir/install-fail"; then echo 'install boom' >&2; exit 1; fi
    if test -f "$dir/install-noop"; then printf '[]' > "$dir/state.json"; exit 0; fi
    if test -f "$dir/install-stdout-loop"; then python3 -c 'import sys; [sys.stdout.write("x"*8192) for _ in range(512)]; sys.stdout.flush()' || exit $?; fi
    rm -rf "$dir/plugins/a2amx"
    cp -R "$3" "$dir/plugins/a2amx"
    if test -f "$dir/wrong-content"; then printf '{}\n' > "$dir/plugins/a2amx/mcp_config.json"; fi
    version=$(sed -n 's/.*"version":"\([^"]*\)".*/\1/p' "$3/plugin.json")
    if test -f "$dir/wrong-after"; then version=0.0.0; fi
    enabled=true
    if grep -q '"enabled":false' "$dir/state.json"; then enabled=false; fi
    printf '[{"name":"a2amx","enabled":%s,"version":"%s","source":"stub","path":"%s/plugins/a2amx","mcpServers":{"tools":{}}}]' "$enabled" "$version" "$dir" > "$dir/state.json"
    ;;
  *) ;; # any other command succeeds silently, as it always has
esac
