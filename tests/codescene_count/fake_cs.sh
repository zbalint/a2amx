#!/usr/bin/env bash
set -euo pipefail
pinned='cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)'
mode="${FAKE_CS_MODE:-}"
log="${FAKE_CS_ARGS_LOG:-}"
if [[ "$#" -ge 1 && "$1" == version ]]; then
  printf '%s\n' "${FAKE_CS_VERSION:-$pinned}"
  exit 0
fi
if [[ "$#" -ge 3 && "$1" == rules-config && "$2" == validate ]]; then
  if [[ "${FAKE_CS_RULES:-}" == bad ]]; then exit 3; fi
  exit 0
fi
[[ "$#" -ge 1 && "$1" == check ]] || exit 2
if [[ -n "$log" ]]; then
  {
    printf 'cwd=%s\nargs=' "$PWD"
    printf '%q ' "$@"
    printf '\n'
  } >> "$log"
fi
if [[ "$mode" == stderr ]]; then printf 'fake cs stderr\n' >&2; exit 0; fi
if [[ "$mode" == exit ]]; then exit 3; fi
if [[ "$mode" == hang ]]; then [[ -n "${FAKE_CS_PID_FILE:-}" ]] && printf '%s\n%s\n' "$$" "$PPID" > "$FAKE_CS_PID_FILE"; sleep 60; exit 0; fi
list=''
while (($#)); do
  if [[ "$1" == --file-list ]]; then list="$2"; shift 2; else shift; fi
done
[[ -n "$list" ]] || exit 2
if [[ -n "$log" ]]; then cat "$list" >> "$log"; fi
mapfile -d '' -t paths < "$list"
for path in "${paths[@]}"; do
  if [[ ! -f "$path" ]]; then
    printf 'listed path missing from cs cwd: %s\n' "$path" >&2
    exit 4
  fi
done
if [[ -n "$log" ]]; then
  if [[ -f .codescene/code-health-rules.json ]]; then
    printf 'rules=present\n' >> "$log"
  else
    printf 'rules=absent\n' >> "$log"
  fi
  IFS= read -r first_line < "${paths[0]}"
  printf 'content=%s\n' "$first_line" >> "$log"
  for path in "${paths[@]:1}"; do
    IFS= read -r first_line < "$path"
    printf 'content[%s]=%s\n' "$path" "$first_line" >> "$log"
  done
fi
for path in "${paths[@]}"; do
  if [[ "$mode" == missing-info && -z "${printed_missing:-}" ]]; then printed_missing=1; continue; fi
  score=9.50
  if [[ "$mode" == malformed-score ]]; then score=9.5; fi
  if [[ "${FAKE_CS_NA:-}" == "$path" ]]; then score=N/A; fi
  printf 'info: %s:1: Code health score: %s\n' "$path" "$score"
done
while IFS='|' read -r path line message; do
  [[ -n "$path" ]] || continue
  listed=0
  for candidate in "${paths[@]}"; do
    if [[ "$candidate" == "$path" ]]; then listed=1; fi
  done
  [[ "$listed" == 1 ]] || continue
  if [[ -f .codescene/code-health-rules.json && -n "${FAKE_CS_SUPPRESS:-}" && "$message" == "${FAKE_CS_SUPPRESS}"* ]]; then continue; fi
  printf 'warn: %s:%s: %s\n' "$path" "$line" "$message"
done <<< "${FAKE_CS_WARNINGS:-}"
if [[ "$mode" == stray ]]; then printf 'note: x\n'; fi
if [[ "$mode" == foreign ]]; then printf 'warn: other/nope.rs:4: Foreign Rule\n'; fi
if [[ -f .codescene/code-health-rules.json && -n "${FAKE_CS_ADD:-}" ]]; then printf 'warn: %s\n' "$FAKE_CS_ADD"; fi
