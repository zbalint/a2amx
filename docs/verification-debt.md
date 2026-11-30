# Verification debt

Surviving mutants and unchecked paths that a spec accepted without closing, so they are not lost. The rules are in `AGENTS.md` ("Verification standard"). Add a row when a review record names a no-seam or gap survivor; delete it when a test closes it. Equivalent and unobservable survivors stay in the review record only.

| Where | What is not checked | Class | What would close it | Source |
| --- | --- | --- | --- | --- |
| `Runtime::post_system` (`src/daemon/notices.rs`) | The activity loop calls `tracker.announced` only when the post succeeded. A mutant that returns `true` after an internal insert error would lose a notice, and no test fails | gap on a message-delivery path (owner approval needed to stay open) | a narrow failure seam on `Store::insert_message`, or a test store that fails once | spec 3hx, mutant 9 |
| `Runtime::post_system` (`src/daemon/notices.rs`) | Removing `notify_one` after a successful insert only slows delivery | no seam | a test that reads the delivery latency, which is not worth a seam | spec 3hx, mutant 6 |
| `src/daemon/launch.rs` (`ensure_data_dirs`, `ensure_data_files` before `plan_with_preflight`) | A missing data directory under a symlinked parent is created through the link before the plan refuses it. No mode is changed (spec 3hg) | security residual, owner follow-up | split planning into a pure resolve-and-refuse step that runs before directories are created | spec 3hg, section 4 |
| picker mapping of the Agy `waiting` activity to `Working` | no public seam | no seam | a picker rendering test | spec 3gz amendment 1 |
| `begin_delivery refused` fallback in `submit_step` (`src/session/reset.rs`) | The fallback code (`held`) cannot be reached: it needs the gate to pass, `begin_delivery` to refuse and the second gate call to pass in one state epoch, and `begin_delivery` checks a subset of the gate | no seam | a seam that lets a test refuse `begin_delivery` once | spec 3ib, mutant 15 |
| `wait_until_ready` exited branch (`src/session/reset.rs`) | The step position of the `exited` error feeds only the audit log; only the message text is asserted | gap | a daemon_cli test that resets a session that exits during the step and reads `step=Some((1, 1))` from `log/daemon.log` | spec 3ic, tester F3 |
