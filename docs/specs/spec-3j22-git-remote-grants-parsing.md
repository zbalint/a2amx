# Spec 3j22: `git_remote_grants` separates reading remote URLs from choosing grants

## 0. Status

ACCEPTED (consultant review absorbed, section 8; review record section 9). Location: main checkout `/home/zbalint/workspace/a2amx`, branch `develop`, clean tree at the commit that locks this spec. Context: `a2amx-codescene-refactor-3j22-2026-12-07`. Developer plan file: `target/scratch/3j22/plan.md`.
Developer: junior (one pure file, no I/O, no safety path; the tests already pin the behaviour).

**Scope (may be edited):** `src/suggest.rs` only.
**Does not touch:** `tests/suggest.rs` (or any test), `src/commands/grants.rs`, `src/grant.rs`, `docs/` (except the review record the architect adds), `CHANGELOG.md` (no user-visible change), `Cargo.toml`.
Test seam: the public functions of `suggest`, through `tests/suggest.rs` and the `confine suggest` and auto-confine suites.

## 1. Why

Owner goal (standing): zero CodeScene findings. `src/suggest.rs` scores 9.09 with three findings, all in `git_remote_grants`: Complex Method (cc = 15), Bumpy Road (2 bumps) and Complex Conditional. The function does three things in one loop: track whether the line is inside a `[remote ...]` section and pick out its `url` and `pushurl` values (unquoting them), decide from one URL which grants it asks for, and collect them in table order. A senior developer would name the first two. The cs number is the acceptance check, not the instruction.

## 2. Claims about existing code

| Claim | Where | Verified |
| --- | --- | --- |
| `git_remote_grants` is called by `grants` and `explain` in this file and by `tests/suggest.rs`; its signature `pub fn git_remote_grants(config: &str, has_host_path: impl Fn(&str) -> bool) -> Vec<&'static str>` is public interface of the crate and stays. | `src/suggest.rs`, `tests/suggest.rs` | read (the architect re-greps at lock) |
| Behaviour today: a line starting with `[` sets `in_remote` to whether it starts with `[remote `; other lines count only when `in_remote`, contain `=`, and the key (trimmed) equals `url` or `pushurl` ignoring ASCII case; the value is trimmed and one pair of surrounding double quotes is removed; an ssh URL (`ssh://`, `git+ssh://`, or no `://` and a `:`) adds `ssh`; else an `https://` URL adds `gh` when `~/.config/gh` exists and `git-credentials` when `~/.git-credentials` or `~/.config/git/credentials` exists; the result goes through `table_order` (dedup, grant-table order). | `src/suggest.rs:19-60` | read |
| The behaviour above is pinned by `tests/suggest.rs`: every ssh form (`ssh_remote_forms_are_detected_once`), the four https credential combinations (`https_remote_grants_follow_available_credentials`), `pushurl`, other sections, `http://`, `file://` and a path (`git_remote_parser_counts_pushurl_and_ignores_other_sections`), mixed-case keys (`git_remote_parser_accepts_mixed_case_url_keys`). The consultant showed that the only non-remote section in any fixture (`[url "https://example.invalid/"]` with `insteadOf`) is dropped by the key check, not by `in_remote`, so the section state, the `[remote ` header prefix, the header trim and the lone-quote case were NOT pinned. The architect added three tests to `tests/suggest.rs` before the lock (`url_keys_outside_remote_sections_are_ignored`, `an_indented_remote_header_still_opens_the_section`, `a_value_with_only_one_quote_is_not_unquoted`) and showed each failing under its mutant on the unchanged code (ignore `in_remote`; `[remote` without the space; a lone leading quote accepted; trim reduced to `trim_end`) and passing on the baseline. Still not pinned: a `url` with no value, a header with no closing bracket, a value containing `=`. | `tests/suggest.rs` | read, consultant grep of every git-config fixture under `tests/` |
| The architect's probe of the target shape (scratchpad, nothing in the tree) scores 10.00 over `cs check --file-name suggest.rs`; the first probe, with a `url_grants` that kept the ssh and https branches in one function, scored 9.24 (cc 9, Complex Conditional), which is why `is_ssh_url` is its own function. | stdin probe | probed |

The architect re-checks every row at lock time.

## 3. Target shape

`git_remote_grants` keeps its signature and becomes
`table_order(remote_urls(config).flat_map(|url| url_grants(url, &has_host_path)))`.

Three new private functions, in this order after `git_remote_grants`:

1. `fn remote_urls(config: &str) -> impl Iterator<Item = &str>`: the lines of the config; owns the `in_remote` state in a `filter_map` closure (`move`); returns the unquoted value of each `url` or `pushurl` line inside a `[remote ...]` section, and nothing for any other line. Same trimming, same one-pair unquote, same ASCII case-insensitive key match.
2. `fn url_grants(url: &str, has_host_path: &impl Fn(&str) -> bool) -> Vec<&'static str>`: `["ssh"]` when `is_ssh_url(url)`; for a URL that is not ssh and does not start with `https://`, an empty vec; for https, `gh` when `has_host_path("~/.config/gh")` and `git-credentials` when either credentials path exists. The order inside the vec does not matter: `table_order` collects into a set and re-reads the grant table.
3. `fn is_ssh_url(url: &str) -> bool`: the existing three-way test (`ssh://`, `git+ssh://`, or no `://` and a `:`, the scp form `host:path`), with a one-line comment naming the scp form.

No other type, parameter object or trait. The doc comments are one line each, saying what the function returns. No behaviour change, including for a malformed config (a line without `=`, a header without `]`, an empty value). `grants`, `explain`, `detect`, `table_order`, `render` and `remote_reason` are untouched.

## 4. Pins

The three tests of section 2 are already in the tree at the lock commit, passing on the unchanged code; they are the pins for the security path (a url key outside a remote section would over-grant host credentials). The developer lists, before editing, the test that reaches each of `remote_urls`' three outcomes and each branch of `url_grants` and `is_ssh_url`, and reports a branch no test reaches. The developer does not edit tests.

## 5. Mutation plan (tester)

Scratch snapshot `target/scratch/3j22-tester/`, `CARGO_TARGET_DIR=/home/zbalint/workspace/a2amx/target`. Follow the AGENTS.md rule "A mutant run is bounded". Every mutant is isolated: the module is pure and re-executes nothing, and the tests spawn no daemon. Run each against `cargo test --test suggest` (and the full `suggest`-related tests if more than one binary names it).

Mutants, each to be killed by a named test or classified: (1) `remote_urls` ignores `in_remote` (killed by `url_keys_outside_remote_sections_are_ignored`); (2) the header test `starts_with("[remote")` without the space (same test); (3) key match case-sensitive (`git_remote_parser_accepts_mixed_case_url_keys`); (4) `pushurl` dropped (`git_remote_parser_counts_pushurl_and_ignores_other_sections`); (5) the quote strip removed (`https_remote_grants_follow_available_credentials`); (6) the strip accepts a lone leading quote (`a_value_with_only_one_quote_is_not_unquoted`); (7) `is_ssh_url` drops `git+ssh://`; (8) `is_ssh_url` drops the scp clause; (9) `is_ssh_url` drops `!url.contains("://")` from the scp clause (expected kills: the https and `http://` cases); (10) `url_grants` returns `ssh` also for https; (11) the https test becomes `starts_with("http")`; (12) `gh` and `git-credentials` swapped inside `url_grants`: EQUIVALENT (`table_order` erases the order); (13) `~/.config/git/credentials` dropped; (14) `remote_urls(config).take(1)` (first URL only; killed by the url plus pushurl test); (15) the line trim removed (`an_indented_remote_header_still_opens_the_section`). Header lines falling through to the key check is equivalent (a header has no `=` unless it holds one). What the spec does not say: a `url` with no value, a header with no `]`, a value containing `=`; classify any survivor there.

## 6. Order of work and acceptance

1. Baseline: `cargo test --no-fail-fast --test suggest` and the suites the developer lists. Then the edit.
2. Same suites, then `cargo test --no-fail-fast` alone, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` (never clippy and the suite together).
3. `CS_DISABLE_VERSION_CHECK=1 cs check src/suggest.rs`: 10.00, no warn.
4. `git status --short` shows only `src/suggest.rs`; scratch deleted.

## 7. Out of scope

`explain` (it is not flagged), `grants`, any rename, moving the git-config parsing out of `suggest`, a typed `RemoteUrl`.

## 8. Review record (pre-lock)

Consultant findings: F1 (high, security path: a url key outside a remote section would over-grant host credentials) the "other sections" fixture was dropped by the key check, so mutant 1 survived (accepted: the architect added three pins before the lock and showed them failing under mutants 1, 2, 6 and 15); F2 mutant 2 unpinned (same pins); F3 mutant 6 unpinned (pin); F4 mutant 12 is equivalent, so the grant order inside `url_grants` is not a requirement (accepted); F5 mutant 14 as worded did not compile (reworded to `take(1)`); F6 mutant 9 vague (reworded); F7 line trim and header fall-through (trim pinned, fall-through classified equivalent); F8 design read: all three functions are real responsibilities, `is_ssh_url` is `engineering` (scp form worth a name, a comment added); F9 the `found`-no-longer-a-Vec requirement dropped.

## 9. Review record

Models: architect Claude Sonnet 5.5; consultant Claude Opus 5.5 (pre-lock review only); developer (junior, omp) openai-codex/gpt-5.6-luna; tester (omp) opencode-go/deepseek-v4.1-flash (advisor model not exposed). BLOCKED/amend cycles: 0.

| Where found | By | Problem | Resolution | Tag |
| --- | --- | --- | --- | --- |
| Draft review | consultant | F1 (high, security path): the claim that tests pin every branch was false; the "other sections" fixture is dropped by the key check, so ignoring `in_remote` (which would grant host credentials from any section's `url` key) survived | three pins added by the architect before the lock, each shown failing under its mutant on the unchanged code | engineering |
| Draft review | consultant | F2, F3, F7: the `[remote ` header prefix, the lone quote and the line trim were unpinned | the same pins | engineering |
| Draft review | consultant | F4: mutant 12 (grant order inside `url_grants`) is equivalent, not observable | reclassified; the order is not a requirement | engineering |
| Draft review | consultant | F5, F6: mutant 14 did not compile as worded, mutant 9 was vague | reworded | engineering |
| Draft review | consultant | F8: `is_ssh_url` is a real responsibility (the scp form is non-obvious) | tagged `engineering`, one-line scp comment | engineering |
| Implementation | developer | first version failed clippy (`let ... else` that only returns, `question_mark`) | replaced by `split_once(...)?` | engineering |
| Tester pass | tester (advisor) | Two mutants the tester's 18 did not include survived the 28 tests: dropping the `url`/`pushurl` key filter (a real `fetch = +refs/heads/*:refs/remotes/origin/*` line has a `:` and no `://`, so it would grant `ssh`) and a sticky `in_remote` (a later `[submodule]` `url` would over-grant). Both are over-grants of host credentials, present in the code before this spec | two pins added by the architect (`other_keys_of_a_remote_section_grant_nothing`, `a_url_key_after_a_remote_section_in_another_section_is_ignored`), each shown failing under its mutant | engineering |

Tester pass: 18 mutants run by the tester (the spec's 15 plus `.flat_map(...).next()`, `gh` also when only credentials exist, and removing the non-ssh/non-https guard), 17 killed, 1 equivalent (12); 10 spec-silent malformed configs gave identical output on the old and new code; no problem in the diff. Two more mutants, raised by the tester's advisor afterwards and run by the architect in the checkout (pure file, restored by checksum), are in the table above. Result: cs `suggest.rs` 9.09 to 10.00.
