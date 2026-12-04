# Spec 3ix: the CodeScene step compares against the released baseline (advisory, step 1)

## 0. Status

LOCKED. Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`. Context: `a2amx-codescene-gate`.
Developer: senior (a bash script and a workflow edit that decide what the owner sees; no open design left).

**Scope (may be edited):** `scripts/prepush-fast.sh` (the header comment, lines 1 to 7, whose last sentence says the step never fails the script, and the CodeScene step, from the comment above
`base=` to the end), `.github/workflows/ci.yml` (the `Run fast checks` step env and the comments that name
the base or say a fork or Dependabot run is skipped), `AGENTS.md` (the `## CodeScene` section only).
**Does not touch:** the other steps of `prepush-fast.sh` (gitleaks, deny, actionlint, zizmor, semgrep), `CHANGELOG.md`
(developer tooling, not user-visible), `docs/how-this-is-built.md`, `.codescene/`, any Rust file, `scripts/prepush-sonar.sh`.
Public test seam: the script's exit status and its last output line, driven with a stub `cs` first on `PATH`.

## 1. Why

The step reports findings that the pushed commits introduced or made worse, against a base. The base is the
upstream branch locally (`@{u}`) and `github.event.before` (a push) or `origin/<base_ref>` (a pull request) in CI.
Each of these is the previous push, so a finding that was introduced and pushed is in the base of the next push and is
never printed again. The pre-push run for spec 3iv and 3iw showed this: it printed only that push's own findings.
The aoast repository fixed the same flaw (its commits `b0c0add` and `447af5f`): the base is the merge-base with
`origin/master`, the released baseline, so a pushed finding stays visible until it is fixed.

The owner approved this as step 1 of two (2026-12-04): the step stays advisory, so a finding never fails the script or
CI; step 2, its own later spec, makes it blocking, and only after the findings introduced since the last release are
triaged (the 2026-11-25 goal: remove every finding, then make the gate mandatory). Rejected: copying aoast's
blocking behavior now, because the baseline probe below lists 80 findings that would fail every push.

What changes: (a) the base; (b) `CODESCENE_BASE` is validated, not trusted; (c) the output is checked, because `cs delta`
without `--include-metadata` prints nothing when no file changed, which the current script reads as "no findings",
the same as an empty or broken report; (d) a failure of the tool or of its output is an error (exit 1), while a finding
still never is.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| The base is `CODESCENE_BASE`, else `@{u}`, else `origin/develop` | `scripts/prepush-fast.sh:47` | read |
| CI sets `CODESCENE_BASE` to `origin/<base_ref>` or `github.event.before` | `.github/workflows/ci.yml:103` | read |
| The hygiene job checks out with `fetch-depth: 0`, so `origin/master` and the merge-base resolve in CI | `ci.yml:57` | read |
| A fork pull request has no `CS_ACCESS_TOKEN`; the comment says the step then reports itself skipped without failing | `ci.yml:98-99` | read (consultant: comment is at lines 98-99) |
| `cs delta <a> <b> --output-format json` prints `[]`-shaped results, and prints nothing at all when no file changed | probe `cs delta HEAD HEAD`, 2026-12-04 | probed |
| `--include-metadata` prints `{"metadata":{"status":...},"results":[...]}`; with no change `status` is `no-files-modified` and `results` is `[]` | same probe | probed |
| Against the merge-base with `origin/master` (`adf95fdc`, 200 commits behind `34a8b6f`) it exits 0 in about 10 s with `status: issues-found`, 101 result files and 80 introduced or degraded findings | probe, 2026-12-04 | probed |
| The repository has exactly one root commit | `git rev-list --max-parents=0 HEAD` | probed |
| `.[]` in the current jq reads the plain array; with metadata the array is `.results[]` | read of both scripts (aoast `prepush-fast.sh:158-172`) | read |
| aoast's resolution logic (`resolve_initial_commit`, `resolve_codescene_base`) is the reference | `/home/zbalint/workspace/aoast/scripts/prepush-fast.sh:117-180` | read |
| No test or doc pins the `CodeScene (advisory)` or `CodeScene skipped` wording; only the script itself prints it | `rg -n "CodeScene \(advisory\)\|CodeScene skipped\|since origin/develop" . --glob '!target' --glob '!.git'` | probed (matches only `scripts/prepush-fast.sh:55,57`, before this spec was added) |

## 3. `scripts/prepush-fast.sh`

Replace the CodeScene step (the comment block and the code from `base=` to the end) so that it does this, in order:

1. Resolve the base, with one function each for the root commit and the base as aoast has them, adapted to this script's style:
   - `CODESCENE_BASE` set and all zeros: the repository's one root commit (error if there is not exactly one).
   - `CODESCENE_BASE` set otherwise: it must resolve with `git rev-parse --verify --quiet "${CODESCENE_BASE}^{commit}"`; if not, print
     `CodeScene failed: CODESCENE_BASE does not resolve to a commit: <value>` to stderr and exit 1.
   - Not set: `git merge-base HEAD origin/master` when `origin/master` resolves, else the root commit. When `origin/master` resolves and `git merge-base` fails (a shallow
     or unrelated history), print `CodeScene failed: no merge-base of HEAD and origin/master` and exit 1; never fall back to the root commit there, which would list the whole history.
     When there is not exactly one root commit print `CodeScene failed: expected exactly one initial commit, found <n>` and exit 1.
   - The base used from here on, and printed in the last line, is always the resolved 40-hex sha (the output of `git rev-parse --verify "<value>^{commit}"`, of `git merge-base`, or of the
     root lookup), never the raw override text.
2. Run `CS_DISABLE_VERSION_CHECK=1 timeout 300 cs delta "$base" HEAD --output-format json --include-metadata`. A non-zero status prints
   `CodeScene failed: cs delta against <base> exited with status <n>` and exits 1.
3. Check the output with `jq -e 'type == "object" and (.metadata.status | type == "string") and (.results | type == "array")'`; if it fails print
   `CodeScene failed: cs delta output against <base> is not a valid metadata/results JSON object` and exit 1.
4. List the findings as today (`introduced` or `degraded`, one line per finding, from `.results[]`). A failing `jq` here is an error
   (`CodeScene failed: could not parse cs delta findings against <base>`, exit 1). Print the finding lines on stdout, never fail on them, then print as the
   last line `CodeScene (advisory) since <base>: <n> introduced or degraded findings (status <metadata status>)`, where `<n>` is the count of findings computed in `jq` (`[...] | length`), not `wc -l` of a possibly empty string (that prints 1 for none); 0 findings print `0`. The last line is one line, so the acceptance cases below can match it.
5. The one skip: when `GITHUB_ACTIONS` is set and `CS_ACCESS_TOKEN` is empty (a pull request run without the secret: a fork, or Dependabot), print
   `CodeScene skipped: no CS_ACCESS_TOKEN in this CI run` and exit 0 for this step before step 2. Every other failure is step 2 to 4's error.
6. Keep the `GITHUB_STEP_SUMMARY` append, and append the finding lines as well as the last line, as today (the summary embeds the findings); with the new base that is the triage input.

Rewrite the comment above `timeout 300` (it says a stalled call must not fail the CI job; now a timeout is an error and fails the job). The step comment says why: the base is the released baseline so a pushed finding stays visible, and
findings are advisory by the owner's decision until the triage spec.

Order of effects: the base is resolved and validated before `cs` runs; nothing is written but stdout, stderr and the step summary.

## 4. `.github/workflows/ci.yml`

In the `Run fast checks` step remove the `CODESCENE_BASE:` line (both the push and the pull request values are previous-push bases), so the script
uses the merge-base with `origin/master`. Update the comment above the step: a pull request from a fork, and a Dependabot pull request (which reads Dependabot secrets, not Actions secrets; documented behavior, not probed), gets no token and the CodeScene part reports itself
skipped; any other CodeScene failure now fails the job. Update the comment above the `hygiene` job only if it still says the report never fails.

## 5. `AGENTS.md` (`## CodeScene` section only)

Say: the step runs `cs delta` from the merge-base with `origin/master` (the released baseline) to `HEAD`, so a finding pushed earlier stays listed until fixed;
`CODESCENE_BASE` overrides it (all zeros means the root commit; a value that does not resolve is an error); findings are advisory and never fail the script or CI; a
failure of `cs` or of its output is an error, except a CI run without `CS_ACCESS_TOKEN`; say that `CODESCENE_BASE=@{u}` (or a commit sha) restores the view of only the commits about to be pushed, which the baseline's findings otherwise bury; keep the code-health goal sentence. Do not name the 80 findings.

## 6. Out of scope

Making findings blocking (step 2, a later spec after triage); triaging the 80 findings; the `.codescene` rules file; `prepush-sonar.sh`; Sonar; changing the
gitleaks base (it uses `@{u}` on purpose, for the commits about to be pushed); any change to cs version or the CI install steps.
Expected noise: with the new base the step prints one line per finding introduced since the last release (80 at the probe), on every push, until they are
fixed. That list is the triage input for step 2.

## 7. Acceptance

All on the final tree, driven with the real script (the whole script runs, gitleaks, cargo deny and semgrep included; only `cs` is stubbed, and case 6 accepts gitleaks' full-history scan that `GITHUB_ACTIONS=1` selects); the tester uses a stub `cs` earlier on `PATH` for the failure cases (scratch directory, deleted before the report).

1. `scripts/prepush-fast.sh` exits 0 and its last line starts with `CodeScene (advisory) since <40-hex merge-base of HEAD and origin/master>`. Judge: tester and architect, by running it.
2. `CODESCENE_BASE=0000000000000000000000000000000000000000` uses the root commit (`git rev-list --max-parents=0 HEAD`) in the last line and exits 0.
3. `CODESCENE_BASE=HEAD` exits 0 and the last line is `CodeScene (advisory) since <sha of HEAD>: 0 introduced or degraded findings (status no-files-modified)`.
4. `CODESCENE_BASE=not-a-ref` exits 1 with the `does not resolve` text and `cs` is not run (the stub records that it was not called).
5. Stub `cs` exiting 3: exit 1 with the `exited with status 3` text. Stub `cs` printing `[]` or nothing: exit 1 with the `not a valid metadata/results` text.
6. `GITHUB_ACTIONS=1` with `CS_ACCESS_TOKEN` empty: the skipped line, exit 0, `cs` not run. With the token set (or `GITHUB_ACTIONS` unset) the stub is run.
7. With a stub `cs` that prints one `introduced` finding, the finding is on stdout, the last line says `1 introduced or degraded findings`, and the script exits 0 (advisory). With `GITHUB_STEP_SUMMARY` set to a scratch file, the file gets the finding line and the last line.
7b. Stub `cs` printing `{"metadata":{"status":"x"},"results":[{"name":"a"}]}` (valid shape, `.findings` missing): exit 1 with the `could not parse` text. Stub printing `{"metadata":{"status":"x"}}` and one printing `{"results":[]}`: each exit 1 with the `not a valid` text.
7c. Scratch clone without `origin/master` (remove the remote ref): the base is the root commit. Scratch clone made shallow: exit 1 with the `no merge-base` text.
8. `actionlint` and `zizmor --no-progress .github` pass (the script runs them); `git diff --stat` shows only the three scoped files.
9. Mutation check (tester, scratch copy): each of these changes to the script is killed by one of the cases above: base `@{u}` again, drop the zeros branch, drop the metadata check or either half of its predicate, ignore a failing findings `jq`, treat a non-zero `cs` status as skipped, fail the script on a finding, skip when the token is missing outside CI, drop the root-commit fallback, drop the step-summary append, count with `wc -l` of an empty string, skip validating `CODESCENE_BASE`. Name the case that kills each; `timeout 300` removal is unobservable and is recorded as such.
10. After the push, the first CI run of the hygiene job (the architect reads it): green, and its step summary shows the merge-base line.

Contract tests: none of these exist as Rust tests; the stub-driven cases are run by the tester and are the contract. No test in the repository pins the changed texts (claims table, last row).

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not confirmed); developer (senior) Gemini via agy (planning, working and advisor Gemini 4 Hydrogen, Medium); tester opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 0; no amendment after the lock.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant | the script header comment (lines 1 to 7) says the step never fails, false after the spec, and was outside the edit scope; the comment above `timeout 300` also becomes false | scope widened, rewrite named (F1) |
| draft review | consultant | acceptance case 3 not derivable: the spec did not say the printed base is the resolved sha; merge-base failure and the root-commit count had no stated behavior; the finding count could be computed with `wc -l` (prints 1 for none); the CI step summary would lose the finding list; the skip rule named forks only (Dependabot gets no Actions secrets either); the mutation list left six mutants unkilled; acceptance runs the whole script | all applied before lock (F2 to F9) |
| draft review | consultant | the new base buries the "what did this push introduce" view that specs 3iv and 3iw used | `CODESCENE_BASE=@{u}` restores it, said in AGENTS.md (F7) |
| tester pass | tester | no findings; 17 mutants: 14 killed, two equivalent (the `type == "object"` conjunct; a bare merge-base assignment, since bash clears errexit in a command substitution), one unobservable (`timeout 300`) | none needed |
| architect review | architect | none; one transient full-script exit 1 in the tester's probe battery (stderr lost) is unconfirmed; two fresh full runs by the architect exited 0 | recorded as unexplained |

Remaining: the first CI run of the hygiene job after the push is the only check of acceptance case 10 (that `origin/master` and the merge-base resolve in CI's checkout and that the token reaches `cs`). With the new base the step prints one line per finding introduced since the last release, 80 at the probe and 392 from the root commit; that list is the input for the triage spec before the gate can become blocking. Tags: no change was made only to satisfy a threshold; all `engineering`.

