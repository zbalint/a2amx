#!/usr/bin/env bash
# Fast pre-push checks: secrets, dependency policy, workflow audit, repository Semgrep rules and an
# advisory CodeScene report.
# Run before scripts/prepush-sonar.sh. CI runs this same script in its hygiene job, so a local
# pass means the same checks pass there. Needs gitleaks, cargo-deny, actionlint, zizmor, semgrep,
# cs (CodeScene) and jq on PATH; a missing tool is an error, not a skip. The CodeScene step at the
# end is advisory on findings (they never fail the script), while a tool or output failure is an error.
set -euo pipefail
cd "$(dirname "$0")/.."

for tool in gitleaks cargo-deny actionlint zizmor semgrep cs jq; do
  command -v "$tool" >/dev/null || { echo "missing tool: $tool" >&2; exit 2; }
done

# Locally only the commits about to be pushed. In CI the whole history: actions/checkout sets the
# branch to track origin/<branch>, so upstream..HEAD would be empty on a push and scan nothing.
if [[ -z "${GITHUB_ACTIONS:-}" ]] && upstream="$(git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>/dev/null)"; then
  gitleaks git --redact --no-banner --log-opts="${upstream}..HEAD" .
else
  gitleaks git --redact --no-banner .
fi
cargo deny --locked check --hide-inclusion-graph
actionlint
zizmor --no-progress .github
semgrep scan --config .semgrep/rules --metrics=off --disable-version-check --oss-only --error --strict --quiet \
  --include '*.rs' src
test_output="$(semgrep scan --test --config .semgrep/rules .semgrep/tests \
  --metrics=off --disable-version-check --oss-only --include '*.rs' 2>&1)" || {
  printf '%s\n' "$test_output" >&2
  exit 1
}
printf '%s\n' "$test_output"
test_count=0
if [[ "$test_output" =~ ([0-9]+)/[0-9]+: ]]; then
  test_count="${BASH_REMATCH[1]}"
fi
rule_files=(.semgrep/rules/*.yml)
if [[ "$test_count" -eq 0 || "$test_count" -ne "${#rule_files[@]}" ]]; then
  echo "Semgrep fixture count does not match rule count" >&2
  exit 1
fi

resolve_initial_commit() {
  local roots=()
  mapfile -t roots < <(git rev-list --max-parents=0 HEAD)
  if (( ${#roots[@]} != 1 )); then
    echo "CodeScene failed: expected exactly one initial commit, found ${#roots[@]}" >&2
    exit 1
  fi
  printf '%s\n' "${roots[0]}"
}

resolve_codescene_base() {
  local candidate
  if [[ -n "${CODESCENE_BASE:-}" ]]; then
    if [[ "$CODESCENE_BASE" =~ ^0+$ ]]; then
      resolve_initial_commit
      return
    fi
    if candidate="$(git rev-parse --verify --quiet "${CODESCENE_BASE}^{commit}")"; then
      printf '%s\n' "$candidate"
      return
    fi
    echo "CodeScene failed: CODESCENE_BASE does not resolve to a commit: ${CODESCENE_BASE}" >&2
    exit 1
  fi

  if git rev-parse --verify --quiet "origin/master^{commit}" >/dev/null; then
    if candidate="$(git merge-base HEAD origin/master 2>/dev/null)" && [[ -n "$candidate" ]]; then
      printf '%s\n' "$candidate"
      return
    fi
    echo "CodeScene failed: no merge-base of HEAD and origin/master" >&2
    exit 1
  fi

  resolve_initial_commit
}

# CodeScene code health: the base is the released baseline (merge-base with origin/master) so a
# pushed finding stays visible until it is fixed. Findings are advisory by the owner's decision
# until the triage spec; tool or output failures still fail the script.
base="$(resolve_codescene_base)"
if [[ -n "${GITHUB_ACTIONS:-}" && -z "${CS_ACCESS_TOKEN:-}" ]]; then
  summary="CodeScene skipped: no CS_ACCESS_TOKEN in this CI run"
  printf '%s\n' "$summary"
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '%s\n' "$summary" >> "$GITHUB_STEP_SUMMARY"
  fi
  exit 0
fi
status=0
# A stalled licence or network call times out after 300s and fails the script and CI job.
report="$(CS_DISABLE_VERSION_CHECK=1 timeout 300 cs delta "$base" HEAD --output-format json --include-metadata)" || status=$?
if (( status != 0 )); then
  echo "CodeScene failed: cs delta against ${base} exited with status ${status}" >&2
  exit 1
fi
if ! jq -e 'type == "object" and (.metadata.status | type == "string") and (.results | type == "array")' >/dev/null 2>&1 <<<"$report"; then
  echo "CodeScene failed: cs delta output against ${base} is not a valid metadata/results JSON object" >&2
  exit 1
fi
if ! cs_status="$(jq -r '.metadata.status' <<<"$report")" \
  || ! findings="$(jq -r '
    .results[] | .name as $file | .findings[]
    | select(.["change-type"] == "introduced" or .["change-type"] == "degraded")
    | "\($file): \(.["change-type"]) \(.category): \(.["change-details"][0].description // "")"' <<<"$report")" \
  || ! finding_count="$(jq -r '
    [ .results[] | .findings[]
      | select(.["change-type"] == "introduced" or .["change-type"] == "degraded")
    ] | length' <<<"$report")"; then
  echo "CodeScene failed: could not parse cs delta findings against ${base}" >&2
  exit 1
fi
if [[ -n "$findings" ]]; then
  printf '%s\n' "$findings"
  if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf '%s\n' "$findings" >> "$GITHUB_STEP_SUMMARY"
  fi
fi
summary="CodeScene (advisory) since ${base}: ${finding_count} introduced or degraded findings (status ${cs_status})"
printf '%s\n' "$summary"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  printf '%s\n' "$summary" >> "$GITHUB_STEP_SUMMARY"
fi
