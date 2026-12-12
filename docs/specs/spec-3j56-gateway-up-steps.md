# Spec 3j56: `gateway_launch::up` becomes a preparation step and three named launch modes

## 0. Status

LOCKED after the consultant's pre-lock review (m_12744); every finding is dispositioned in sections 2 to 6. Context id `a2amx-gateway-up-3j56-2026-12-12`. Base: `develop` at the commit that holds this spec.
Branch: `develop` (no new branch). Scope (edit): `src/gateway_launch.rs`, and `tests/gateway_up.rs` plus `tests/gateway_background.rs` for the pins (written first, passing on the unchanged code) and for one test-helper extraction (section 5). No other `src/` file, no `docs/` except a `docs/verification-debt.md` row for each
mutant that survives with no seam, no `AGENTS.md`, no `Cargo.toml`. Behavior-preserving: the bwrap argument vectors, the order of checks, the
error texts, the lock, the pid file and the exit code stay identical on every path. Not a public-interface change.

## 1. Why

CodeScene flags `src/gateway_launch.rs:98` (`up`): Complex Method (cc 9) and Large Method (78 lines), both in the whole-tree count of
798 at `f283809` (the 3j55 review record; the line-98 findings are unchanged from `base-3j55`). `up` does four jobs in one body: validate and prepare the launch (layout, gateway file, pairing, link files, bubblewrap,
`resolv.conf`, executable), acquire the lock, build the inner command line, and run one of three modes (pair then background,
foreground or pair in the foreground, plain background). Two of the three modes each build a `LaunchPlan` by hand with the same five
copied fields and two differing ones (`rust_log`, `die_with_parent`), so a reader cannot see which differences are intended.
`engineering`: a senior would extract the preparation and the shared plan without the finding. If a finding remains, the review record
says why.

## 2. Target shape

- `struct Prepared { root: PathBuf, bwrap: PathBuf, exe: PathBuf, resolv_target: Option<PathBuf>, provider: Provider }`: the launch inputs, all
  validated before the lock and read-only afterwards. `root` is the canonical a2amx directory (the layout is built from it where needed).
  `fn prepare(home: &Path, pair: bool) -> Result<Prepared>` holds, in today's order: `Layout::ensure`, `ensure_gateway_file`,
  `relay_files::load` (the "not paired; run with --pair" refusal stays here, the only reason `pair` is a parameter), `canonicalize`,
  `check_link_files`, `resolve_bwrap` and `preflight`, `resolve_resolv_target`, `canonicalize(current_exe)`.
- Two plan kinds exist today and no mode mixes them, so the type says so: `impl Prepared { fn attached_plan(&self) -> LaunchPlan }`
  (`rust_log` = `RUST_LOG` only if set, `die_with_parent` true; the pair step and the foreground exec) and
  `fn detached_plan(&self) -> LaunchPlan` (`rust_log` = `RUST_LOG` or `"warn"`, `die_with_parent` false; both background starts). Both
  build through one private constructor or struct-update syntax. There is no `rust_log` parameter and no separate default helper (its only
  caller would be `detached_plan`, so the `"warn"` stays inline there).
- `fn pair_then_background(lock: GatewayLock, prepared: &Prepared, inner: &[String]) -> Result<()>` (use the lock type `acquire_or_explain`
  returns): builds a separate pair vector (`inner` plus `--pair-only`; no `push`/`pop` on a shared vector), runs `run_pair_step`, removes the
  pid file, then `start_background` with the same lock value, and rewrites only the error of `start_background` with the "the pairing is
  saved; run a2amx gateway up (without --pair) to start the gateway" sentence, byte for byte as today. A failed `run_pair_step` returns its own error
  without that sentence.
- `up(home, pair, foreground)`: `prepare`, the inner vector (as today), `acquire_or_explain`, then one `match (pair, foreground)`:
  `(true, false)` is `pair_then_background`; `(pair, true)` pushes `--pair` onto `inner` when `pair` is set and runs `exec_gateway` with the
  attached plan; `(false, false)` is `start_background` with the detached plan. The real rule is "foreground execs", not "foreground or
  pair", because pair without foreground has already returned. `up` stays the only public entry.

Names are the architect's decision after the consultant's attack; the developer does not rename them.

## 3. Order of effects (unchanged)

1. `Layout::ensure` and `ensure_gateway_file` write first; then pairing is loaded (the "not paired" refusal comes here and leaves the same
   state), link files are checked, bubblewrap is resolved and preflighted, `resolv.conf` and the executable are resolved; only then the lock is
   acquired (`gateway_proc::acquire` creates `run/gateway.lock`, nothing removes it on a refusal). A refused launch before the lock leaves the
   layout and the gateway template, and no lock file. A refusal from `acquire` itself (already running) leaves the existing lock and holder
   untouched.
2. Pair then background: one lock value is held from the acquire through the pair step into `start_background`, never released and
   reacquired in between (a refactor that reacquires would open a race). The pair step does not inherit the lock descriptor (CLOEXEC is
   still set); `start_background` clears it. A failed pair step removes its pid file, releases the lock on return and carries no "pairing is
   saved" sentence ("pairing did not complete; the gateway was not started").
3. The rewrite covers every `start_background` error (log open, CLOEXEC, spawn, pid file, readiness). After an early failure the pid file is
   removed; after a slow start ("did not become ready") the pid file and possibly a running gateway remain. `pairing.json` stays saved.

## 4. Claims about existing code

| Claim | Basis |
| --- | --- |
| `up` is 78 lines, cc 9; whole tree 798 | `target/scratch/base-3j55/findings.tsv` (line-98 rows), 3j55 review record |
| pair step plan: `RUST_LOG` or `None`, die-with-parent true; background plans: `RUST_LOG` or `"warn"`, false; foreground and `--pair` plan: `RUST_LOG` or `None`, true | read (consultant and architect), `src/gateway_launch.rs:123-167` |
| mode: `pair && !foreground` returns after the pair-then-background block; the remaining `foreground || pair` equals `foreground`; otherwise background | read (consultant), `src/gateway_launch.rs:121,146,152-154,170` |
| the lock is acquired after every preflight; `gateway_proc::acquire` creates the lock file and nothing removes it | read (consultant), `src/gateway_launch.rs:99-120`, `src/gateway_proc.rs:50-60` |
| the pid file holds the bwrap pid in every mode (`run_pair_step`, `start_background`, `exec_gateway` before the exec) | read (consultant), `src/gateway_launch.rs:182,221,252` |
| `/proc/<pid>/cmdline` of that process holds `--die-with-parent` and `--setenv RUST_LOG <v>` literally and needs no ptrace access | read for the argv (`sandbox_argv`); the cmdline read is shown by pin P1 (`pair_only_pids`, `tests/gateway_background.rs:629`, already reads cmdline) |
| existing pins: `die_with_parent` for background (`gateway_background.rs:714`) and for the pair step (`:650`); the argv vectors (`gateway_up.rs:15-140`); the refusals (`:547-640`); handover, decline, stop, foreground, failed background start (`gateway_background.rs:277-843`) | read, test names and bodies |
| NOT pinned: `RUST_LOG` in any mode, `die_with_parent` for foreground and `--pair --foreground`, the "pairing is saved" text (no test contains it), the absence of a lock file after a refused preflight | read (rg for the text, no hit); pins below |
| the existing tests and spawns inherit the ambient `RUST_LOG` (`gateway_command`, `gateway_background.rs:240`) | read (consultant); new pins call `env_remove("RUST_LOG")` |
| `tests/gateway_background.rs` is 873 lines and `tests/gateway_up.rs` 883; the goal is no file over 1,000 | read, `wc -l` |

## 5. Pins (written first, shown passing on the unchanged code)

Each uses the real binary and the existing helpers (`prepare_real_gateway`, `FakeDiscord`, `common::eventually`, `prepare_state`,
`run_gateway_up`). First, one engineering change in tests: extract the existing "spawn `up --pair`, wait for the code, confirm through the
control channel, return (child, stdin, stderr, pair pid)" sequence from the handover tests into one helper used by those tests and the new
ones, so `tests/gateway_background.rs` stays under 1,000 lines. Then:

- P1 flags per mode, read from the bwrap process's `/proc/<pid>/cmdline` (a `cmdline(pid)` helper, split on NUL) with `RUST_LOG` removed from
  the launcher's environment: (a) background: `--setenv RUST_LOG warn`, no `--die-with-parent`; (b) foreground: no `RUST_LOG` setenv,
  `--die-with-parent`; (b2) `--pair --foreground`: no `RUST_LOG` setenv, `--die-with-parent`, and `--pair` (not `--pair-only`) in the inner
  command; (c) the pair step: no `RUST_LOG`, `--die-with-parent`, `--pair-only`, and after the confirmation the background process has
  `RUST_LOG warn` and no `--die-with-parent`; (d) with `RUST_LOG=debug` in the launcher, one background or pair-step run shows
  `--setenv RUST_LOG debug`.
- P2 "the pairing is saved": run the handover to the confirmation prompt, then (before confirming) rewrite `gateway.toml` with unreachable
  `api_base` and `gateway_url` (the config of `background_gateway_failed_start_is_bounded_and_releases_lock`), confirm, and assert failure,
  stderr ending with "; the pairing is saved; run a2amx gateway up (without --pair) to start the gateway", `pairing.json` kept, status not
  running. The developer first probes that the pair step does not re-read `gateway.toml` after the confirmation; if the failed start cannot
  be forced this way, P2 becomes a no-seam row in `docs/verification-debt.md` and the developer says so.
- P3 lock after preflight: with the failing-bubblewrap setup of `gateway_up_refuses_a_bubblewrap_that_fails_preflight` and with the
  link-file refusal, assert that `run/gateway.lock` does not exist.

## 6. Acceptance

1. `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `git diff --check` pass.
2. `git status --short` shows only `src/gateway_launch.rs`, `tests/gateway_up.rs`, `tests/gateway_background.rs`, `docs/verification-debt.md`
   (only for no-seam rows) and this spec; neither test file exceeds 1,000 lines.
3. CodeScene compare against `target/scratch/base-3j56` (`scripts/codescene-count.sh scan --out target/scratch/base-3j56 HEAD` on the base
   commit; compare with `--index` scan): `src/gateway_launch.rs` never rises, total at most 798, no added key; expected: both line-98
   findings gone. A new finding in a test file is explained in the review record.
4. Mutation pass (tester, scratch snapshot, bounded: `ulimit -u` at the current count plus 300, `timeout`, stop if `pgrep -c -x a2amx`
   passes its starting count plus 40; narrow-then-full). No mutant touches `foreground`, `--foreground` or `current_exe` code; since every
   plan field reaches the re-executed argv, the protection is the bound, and the tester kills leaked gateways (its own pids) before it
   deletes the scratch. Mutants, each marked isolated: attached and detached plans swapped at each of the four call sites; `"warn"`
   changed; `die_with_parent` flipped inside each method; the `match` arms swapped; `--pair` dropped from the foreground arm; the lock
   acquired before `check_link_files` and before the bubblewrap preflight; the "not paired" check moved after the lock; the pair-step
   `--pair-only` dropped; the "pairing is saved" rewrite dropped, and moved onto `run_pair_step`. Expected equivalent or no seam, named in
   advance: the lock moved between `resolve_resolv_target` and the executable (neither is injectable); the pid-file removal after the pair
   step dropped (the tester shows whether `start_background`'s `write_pid` overwrites it); the lock released and reacquired between the
   pair step and the background start (no seam). Each survivor is classed equivalent, unobservable, no seam or gap.
5. The installed a2amx binary is not rebuilt from this tree.

Baseline at lock (base `f283809`): `cargo test --test gateway_up --test gateway_background` 18 passed and 23 passed, 0 failed; the scan `base-3j56` is taken at the commit that holds this spec (code identical to `f283809`). No grilling record exists for this spec; the architect decided the open points above.

## 7. Out of scope

`sandbox_argv`, `run_pair_step`, `start_background`, `exec_gateway`, `acquire_or_explain`, `check_link_files`, `resolve_resolv_target`,
`gateway_proc`, `relay_files`, `confine`, every behavior and error text (the rewrite sentence moves byte for byte).

## Amendment 1 (architect, 2026-12-12, after the tester's BLOCKED m_12755)

Section 2 says "There is no `rust_log` parameter and no separate default helper" and also "Both build through one private constructor or
struct-update syntax". The two sentences conflict if read about the same function: a private constructor that serves two plan kinds has
to take the fields that differ. The first sentence means the two named methods, `attached_plan` and `detached_plan`, take no argument, and
the `"warn"` default stays inline in `detached_plan` (no helper). The private constructor `Prepared::launch_plan(&self, rust_log:
Option<String>, die_with_parent: bool)` is the permitted "one private constructor": its two callers are exactly those two methods, and no
other code calls it. The developer's diff conforms. Nothing else in the spec changes; section 6's mutation list applies to the diff as it
stands (mutants on `launch_plan`'s `die_with_parent` argument at each of the two call sites replace "flipped inside each method"). Cause of the
contradiction: the architect's draft wording, not the developer's diff; recorded in the review record.

## Review record

Models: architect Claude Sonnet 5.5; consultant Claude (model not recorded); the developer and tester state theirs in their reports (m_12750, m_12765). BLOCKED/amend cycles: 1 (Amendment 1).

| Where found | By | Problem | Resolution |
| --- | --- | --- | --- |
| draft review | consultant (m_12744) | the first draft's `plan(rust_log, die_with_parent)` plus `background_rust_log()` allowed flag combinations no mode uses | the spec has `attached_plan` and `detached_plan` |
| draft review | consultant | the lock must be one value held across the pair step and the background start; the "pairing is saved" sentence must wrap only `start_background` errors | stated in section 2 and section 3 |
| draft review | consultant | pins must read each mode's flags from the bwrap process's `/proc/<pid>/cmdline` (the pid file holds the bwrap pid in every mode; `environ` needs ptrace access), and gateway tests inherit the ambient `RUST_LOG` | pins use `cmdline` and call `env_remove("RUST_LOG")` |
| draft review | consultant | both test files would pass the 1,000-line goal | a test-helper extraction put in scope; files end at 977 and 908 lines |
| implementation | tester (m_12755, withdrawn as m_12756) | section 2 contradicted itself: "no `rust_log` parameter" against "one private constructor" | architect miss; Amendment 1 (`7030c6e`) allows the private `Prepared::launch_plan(rust_log, die_with_parent)` with exactly two callers |
| tester pass | tester | gap: appending "the pairing is saved" to `run_pair_step` errors survived | architect added an `assert!(!stderr_text.contains("the pairing is saved"))` to `pair_handover_decline_releases_lock_without_starting_gateway`; it passes unmutated and fails with the mutant |
| tester pass | tester | own mutant: reacquiring the lock between the pair step and the background start survives | no seam, row added to `docs/verification-debt.md` |
| tester pass | tester | own mutant: removing the pid file is equivalent | equivalent, no action |

Tester pass: 15 of 19 mutants killed; the match-arm swap hung and was killed by the outer timeout (counts as killed); one gap closed by the architect, one no seam, one equivalent; five unmutated runs showed no flake. Architect: `A2AMX_REQUIRE_BWRAP=1 cargo test` 2,070 passed, 0 failed, 3 ignored; own mutants (appended "pairing is saved" sentence, `"warn"` changed to `"error"`) killed; `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `git diff --check` clean; whole-tree CodeScene 798 to 791 (`src/gateway_launch.rs` Complex Method and Large Method gone, `tests/gateway_background.rs` Bumpy Road 4 to 1 and Complex Method 2 to 0, no added key). Tag: `engineering` (a senior would split `up` into preparation and three named launch modes without the finding). Changelog: none, internal refactor.
