# Spec 3j47: `AcceptedGrants` owns the accepted-grants file; `confirm_new_grants` takes it

## 0. Status

LOCKED. Context id `a2amx-codescene-refactor-3j47-2026-12-10`. Location: main checkout, branch `develop`, from the commit
that holds this spec (6f1ce3c or later).

Scope (edit): `src/commands/grants.rs`, `src/commands/team.rs`, `docs/cs-false-positive-candidates.md` (candidate 15 only),
the spec's own review record. Does not touch: `src/grant.rs` (`Accepted`, `parse_accepted`, `render_accepted` stay),
`src/commands/team/dry_run.rs`, `src/layout.rs`, any test, `AGENTS.md`. Behaviour-preserving: the prompt text, the order of
reads, notices and prompt, the file content, its mode and every error message are unchanged. Public seam: the real
`a2amx team up` command in `tests/auto_confine/` and `tests/team/dry_run.rs`.

## 1. Why

CodeScene flags `confirm_new_grants(home, project, accepted, new_grants, yes)` (`src/commands/grants.rs:77`, 5
arguments). `home` and `accepted` are not a consent request: `accepted` is the whole accepted-grants map that the
caller loaded with `load_accepted_grants(home)` (`team.rs:680`), and the callee clones it, merges the new project grants
and saves it back through `home` (`grants.rs:94-100`). That is a load-modify-save of one file split across two modules
with `home` and the map passed separately. `AcceptedGrants { path, projects }` names the file's contents with its
location, owns the load and the save, and lets the confirmation consume it, so the clone goes away too. The non-auto
path holds `None`, not an empty placeholder: a value that was never loaded cannot reach the save and overwrite the file
with one project (today that is safe only because `team::new_auto_grants`, `src/team.rs:103-120`, returns nothing when no
started session is auto).

Rejected: reusing `AutoGrantConsent` (it is `team.rs`-private with a private `TeamOrigin`, the callee needs only
`origin.dir` and never reads `dry_run`; moving it would put team-file origin into the grants module); a new
`ConsentRequest { project, new_grants, yes }` (three values used once, a bundle for the metric); leaving the finding
(a senior would keep it if the type read worse, see the fallback in section 3). The sibling finding
`dry_run_report(home, origin, actions, existing, accepted)` has five distinct inputs of one report; it is recorded as
false-positive candidate 15, not changed. The `(home, TeamOrigin)` pair travels through seven functions in `commands/team`
and the duplicated "already running" report line in `dry_run.rs:77-82` and `team.rs:724-731` are separate follow-ups, not
this spec.

## 2. Claims

| Claim | Where | How verified |
| --- | --- | --- |
| `confirm_new_grants` has 5 arguments, one caller, flagged | `grants.rs:77-83`, `team.rs:699-705`; `cs check` shows `grants.rs:77` Arguments = 5 | read, probed |
| `load_accepted_grants` has one caller (`confirm_team_auto_grants`); `save_accepted_grants` has one (`confirm_new_grants`); `read_accepted_grants` is private to grants.rs | `team.rs:680`, `grants.rs:100`, `:11`; `rg 'load_accepted_grants\|save_accepted_grants\|read_accepted_grants' src tests` | probed |
| `crate::grant::Accepted = BTreeMap<String, BTreeSet<String>>`; no other module names it outside `src/grant.rs` and `grants.rs` | `src/grant.rs:679`; `rg 'Accepted\b' src` (the other hits are `Response::Accepted`) | read, probed |
| The non-auto path never loads the file | `team.rs:679-683` (`has_auto` guard); `tests/auto_confine/consent_prompts.rs:503 non_auto_team_skips_loading_accepted_grants` | read |
| Order today: load (only if `has_auto`), `project_key`, per-project subset, `new_auto_grants`, escape notices, then the non-dry-run confirmation | `team.rs:679-706` | read |
| `--yes` prints the consent lines to stderr and writes nothing; a refusal bails with `auto grants not accepted; nothing started`; acceptance merges into the full map and saves | `grants.rs:84-100` | read |
| Tests pin the file content, mode 0600, merging a second project, refusal, EOF, dedup, seeded subtraction and the load errors | `consent_prompts.rs:4,111,222,284,342`; `tests/auto_confine/dry_run_reports.rs:119,233` | read (names) |

## 3. Change

In `src/commands/grants.rs`:

```rust
/// The accepted auto grants as read from `auto-grants.toml` under `home`, keyed by project directory.
pub(super) struct AcceptedGrants {
    path: PathBuf,
    projects: crate::grant::Accepted,
}

impl AcceptedGrants {
    pub(super) async fn load(home: &Path) -> anyhow::Result<Self> { /* body of load_accepted_grants; path = Layout::auto_grants() computed once */ }
    pub(super) fn for_project(&self, key: &str) -> BTreeSet<String> { /* get(key).cloned().unwrap_or_default() */ }
    async fn save(&self) -> anyhow::Result<()> { /* body of save_accepted_grants, over self.path and self.projects */ }
}
```

`load_accepted_grants` and `save_accepted_grants` are replaced by `AcceptedGrants::load` and `save`;
`read_accepted_grants` stays as it is. `grants.rs` adds `BTreeSet` to its `std::collections` import (`BTreeMap` stays, it is still used). `confirm_new_grants(accepted: AcceptedGrants, project: &Path, new_grants:
&[(String, String)], yes: bool)` (4 arguments) keeps its body: the `--yes` doc comment, the consent lines, the prompt,
the refusal, the `shortcut:` comment word for word. It takes `mut accepted`, extends
`accepted.projects.entry(project_key(project)?.to_owned()).or_default()`, calls `accepted.save().await`, and no longer
clones the map.

In `src/commands/team.rs` (`confirm_team_auto_grants`), the two `if has_auto` blocks fold into one `Option`:

```rust
let accepted_all = if has_auto { Some(AcceptedGrants::load(consent.home).await?) } else { None };
let accepted = match &accepted_all {
    Some(all) => all.for_project(project_key(consent.origin.dir)?),
    None => BTreeSet::new(),
};
```

and the confirmation becomes `if let Some(all) = accepted_all && !consent.dry_run && !new_grants.is_empty() {
confirm_new_grants(all, consent.origin.dir, &new_grants, consent.yes).await?; }` (edition 2024 let-chains). The order of load,
`project_key`, notices and prompt is unchanged: the `project_key` call stays after the load and before the notices.
The `use` line swaps `load_accepted_grants` for `AcceptedGrants`, and the `std::collections` import drops `BTreeMap`
(its only use in `team.rs` is the removed `BTreeMap::new()`; leaving it fails `clippy -D warnings`).

Behaviour constraints: do not reload the file before saving (the lost-acceptance window and its `shortcut:` comment are
unchanged); the load error still precedes every notice; the non-auto path still never reads the file.

Unpinned constraint, kept by the shape: a load error still precedes every notice (`dry_run_reports.rs:119` checks only
that stderr names the path).

## 4. Out of scope

`dry_run_report` and `dry_run_start`; a `TeamContext { home, origin }` across `commands/team`; sharing the "already running"
line; the lost-acceptance race; `src/grant.rs`; tests.

## 5. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass under the memory guard; the
   architect runs the full suite fresh. No test file changes; the pins in section 2 run unchanged (contract tests).
2. `CS_DISABLE_VERSION_CHECK=1 cs check src/commands/grants.rs src/commands/team.rs`: the `grants.rs:77` finding is gone,
   no new finding; the architect reads the output.
3. `rg -n 'load_accepted_grants|save_accepted_grants' src` matches nothing; `rg -n 'confirm_new_grants\(' src` shows the
   definition and one call.
4. Mutation (tester, scratch snapshot, bounded): in `confirm_new_grants` drop the merge of the new grants; save only the
   new project (drop the other projects); skip the save; `for_project` returning an empty set; `None` on the auto
   path; `load` called on the non-auto path (the test `non_auto_team_skips_loading_accepted_grants` must fail); `yes`
   path saving. The tester names the failing test per mutant.
5. `git diff --stat` lists `grants.rs`, `team.rs`, the candidates doc and the spec only.

## Amendment 1 (BLOCKED — SPEC ADJUDICATION REQUIRED, developer, `cs check`)

The section 3 let-chain `if let Some(all) = accepted_all && !consent.dry_run && !new_grants.is_empty()` has two `&&`
and CodeScene reports `team.rs:692 Complex Conditional (2 complex conditional expressions)`; acceptance 2 forbids a new
finding, and the old guard (`!consent.dry_run && !new_grants.is_empty()`, one `&&`) was not flagged. The conflict is real
(the developer's report and `cs check` agree). Ruling: keep the semantics, use one `&&`. Replace the confirmation with

```rust
let confirmable = if consent.dry_run { None } else { accepted_all };
if let Some(all) = confirmable
    && !new_grants.is_empty()
{
    confirm_new_grants(all, consent.origin.dir, &new_grants, consent.yes).await?;
}
```

The same three conditions hold (not a dry run, something was loaded, there are new grants), in the same place, after the
escape notices and before `write_auto_summaries`. Everything else in section 3 stands. The developer's other results
(clippy, fmt, `auto_confine` 36, `team` 154) were produced with the old form and are rerun after this change.

## Amendment 2 (tester M9, consent-path gap closed by a test)

The tester's mutant M9 (drop `&& !new_grants.is_empty()` from the confirmation guard) survived `auto_confine` (36) and
`team` (154); with the mutant binary a real PTY run of `team up --detach` in a project whose auto grants were all already
seeded still printed `Accept these for auto mode in this project (...) ? [y/N]`. The guard line is spec-owned, the old
code had the same condition (`!consent.dry_run && !new_grants.is_empty()`) and no test pinned it, so this is a gap on a
consent path and may not stay open without the owner's approval. It is closed here, not ledgered.

Scope grows by `tests/auto_confine/consent_prompts.rs` (one new test; the file has 551 lines). Add after
`pty_subtracts_seeded_auto_grants_from_consent` a test `pty_no_new_grants_skips_the_consent_prompt`, copied in shape from
that test (same bubblewrap skip, same fixtures): one session whose `cwd` is a directory containing `Cargo.toml`, the
accepted file seeded with both auto grants for that project (`grants = ["cache", "cargo"]`, the pair the sibling test shows
the project yields), `team up --detach` on the PTY without `--yes`; assert the PTY exits with status 0 within 10 s, the
screen never contains `Accept these for auto mode`, and `state/auto-grants.toml` is byte-for-byte the seeded text. The test
is a contract test: it passes on the current code, so there is no red phase; the proof is M9 (the tester reruns M9 and
the test must fail on it, and runs the new test five times for flakes). No `src/` change, no new helper.

Everything else in the spec stands. Acceptance gains: `cargo test --test auto_confine pty_no_new_grants` shows 1 passed.

## Review record

Models: architect Claude Sonnet 5.5; consultant claude-opus-5-5; developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash. BLOCKED/amend cycles: 1 BLOCKED (amendment 1) and one tester-driven amendment (amendment 2).

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | Findings F1 to F4 (Option and path shape, load/modify/save split across modules, placeholder `empty` constructor reaching save, orphaned std import under `-D warnings`) | spec redesigned to `AcceptedGrants` with `Option` on the auto path | engineering |
| Lock | architect | First lock commit 22f24d9 held the unedited draft: the edit script raised AssertionError (anchor wrapped across two lines) but `git commit` ran as a separate statement | corrective commit ca1667e, local only, never pushed; rule: chain commit behind the edit with `&&` and require "written" | process |
| Implementation | developer (BLOCKED) | The locked let-chain with two `&&` raised a new CodeScene Complex Conditional at `team.rs:692`, against acceptance 2 | verified real; amendment 1 (f1356d8): `confirmable` intermediate with one `&&`; the pre-lock review had not run `cs` on the guard shape | engineering |
| Tester pass | tester | M9 (drop `&& !new_grants.is_empty()`) survived: a real PTY run showed the consent prompt with every grant already accepted; no test pinned it on the old code either | closed by a test, not ledgered (amendment 2): `pty_no_new_grants_skips_the_consent_prompt`; M9 now killed by it | gap |
| Implementation | developer | New test left unformatted (one `assert!` over three lines); the developer's clippy runs were killed twice by memguard at 1,998 and 1,974 MB with two analyzer processes resident | architect ran `cargo fmt` check, clippy (guard floor 1800 MB, a lower floor than the usual 2000; clean) and the full `cargo test` itself | process |
| Tester pass | tester | The new test has no positive control that the auto path was reached (an auto-confinement-off change would still pass it) | accepted: the sibling auto tests pin that the path is reached; M9 and the prompt-text assertion are what this test is for | accepted |
| Tester pass | tester | After a memguard kill the retry reused a fingerprint from the killed run | fresh rebuild forced per mutant (touch, remove binaries, require `Compiling a2amx`) | process |

Mutants: M1 to M8, M10, M11 killed on the first pass; M9 survived, killed after amendment 2 by the new test; extra M12 (unconditional save at the top of `confirm_new_grants`) killed by `pty_no_and_eof_refuse_without_starting_or_writing` and `refusal_blocks_auto_start_and_yes_is_one_run_only`. Unpinned and accepted, as section 3 says: the load-error-before-notice order and the no-reload-before-save shortcut. Tag note: the refactor is `engineering` (it replaces a load/clone/merge/save split with one owner of the file); amendment 1 is `engineering` (one `&&` reads the same as before). CodeScene: `grants.rs` and `team.rs` both 10.00, no warnings. Architect fresh checks: `cargo test` exit 0, clippy `--all-targets -D warnings` and `cargo fmt --check` clean, `git diff --check` clean, the two acceptance greps as specified.
