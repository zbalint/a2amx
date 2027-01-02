# CodeScene closeout review of the 84 remaining findings (2027-01-01)

Read-only review of the raw scan of `c2e8967` (cs 1.0.58, no rules file, `findings-sha256 a8f4f05418c89c1d88360faaaa3fd8d2382d28e1ca5c6045a88c024b94ce1eac`). It asks of every finding: would this exact design be accepted in a new project with a zero-new-finding rule, if the finding appeared alone? Earlier acceptances in [cs-false-positive-candidates.md](cs-false-positive-candidates.md) were not an input. No code changed and no spec is locked.

The architect classified all 84; the consultant classified them independently without reading earlier dispositions.

## Classes

| Class | Meaning | Count | Consultant |
| --- | --- | --- | --- |
| DEBT | A design change that keeps behaviour is worth making | 49 | 48 |
| TRADE | The measured property is real and the current form is better than the alternatives found. Needs the owner's waiver | 32 | 32 |
| FP | The property the rule claims is not there | 3 | 4 |
| BEHAVIOR | Only an observable behaviour change could remove it | 0 | 0 |

The two reviews differ on 3 findings (F22, F27, F72); the architect's class is listed and the other is in the row. Neither found a finding that needs a behaviour change.

## Limits of this review

- Designs come from reading the source. Except for F52, no alternative was built or scanned, so nothing here shows that a proposed change clears its finding or adds no new one. Each spec probes that before it is locked.
- The consultant did not audit all callers; call-site counts are estimates.
- Large Assertion Blocks depends on the rest of the file (F52). Some TRADE findings in `rest.rs`, `emulator_roundtrip.rs` and `scan.rs` may disappear when their DEBT neighbours change. That is not assumed.

## Proposed grouped specs

Each is behaviour-preserving, starts with pins, and takes the usual developer, independent tester, CI, Sonar and CodeScene path. Order: S1 to S5 (production), then T1 to T4; T1 may go first if the owner prefers the low-risk work early.

| Spec | Subject | Files | Findings |
| --- | --- | --- | --- |
| S1 | Store recipient identity and scopes | `src/store.rs` and callers | F10, F11, F12, F13 |
| S2 | Typed Slack Web API stages | `src/slack.rs` | F09 |
| S3 | Daemon report admission | `src/daemon/reports.rs` | F04 |
| S4 | Grant modules and confine list fields | `src/grant.rs`, `src/team/confine_table.rs` | F06, F16 |
| S5 | OMP extension state owners | `extension/omp.ts`, `src/omp.rs` | F01, F02 |
| T1 | Shared test fixtures: agents, PTY, messages, gateway | `tests/common`, gateway, delivery and hook tests | F31, F32, F38, F53, F54, F55, F56, F57, F58 |
| T2 | Chat client test helpers | Discord and Slack tests | F39, F41, F76, F77, F78, F79, F80 |
| T3 | Process and CLI test structure | bridge, daemon CLI, viewer, confine, privilege, quota, status, docs tests | F22, F25, F35, F37, F44, F72, F73, F81, F84 |
| T4 | Assertion and table reshaping | the remaining test modules | F23, F24, F28, F30, F34, F47, F49, F61, F62, F63, F64, F65, F67, F68 |

## Progress

- S1 (spec 3j261): F10-F13 fixed, and with them F14 and F15, which the inventory classed TRADE.
- S2 (spec 3j262): F09 fixed.
- S3 (spec 3j263): F04 fixed.
- S4 (spec 3j264): F06 and F16 fixed; F08 reclassified TRADE.
- S5 (spec 3j265): F01, F02 and F03 fixed.
- T1, first half (spec 3j267): F31 and F32 fixed. Of F54 to F56 one is fixed; two duplication findings
  stay as a recorded trade-off (spec 3j267, Amendment 1), not waived.

## Inventory

| Id | Source | Rule | Class | Alternative and effect, or why it stays |
| --- | --- | --- | --- | --- |
| F01 | [`extension/omp.ts`](https://github.com/zbalint/a2amx/blob/c2e8967/extension/omp.ts) | Overall Code Complexity | DEBT | One closure shares about 20 mutable bindings between all handlers. Give the receipt tracker and the bridge child lifecycle their own state owners, as source components still rendered into the one installed extension. Must keep the reentry points, stale-child guards, selective reset and ack/forced-report/drain order; test the rendered file through host events. |
| F02 | [`extension/omp.ts:285`](https://github.com/zbalint/a2amx/blob/c2e8967/extension/omp.ts#L285) | Complex Method (cc = 9) | DEBT | Recording an observed pending receipt and expiring old ones are two steps. Keep the strict >120000 boundary, one head at a time, re-read after each drain. |
| F03 | [`extension/omp.ts:625`](https://github.com/zbalint/a2amx/blob/c2e8967/extension/omp.ts#L625) | Complex Method (cc = 9) | TRADE | An ordered one-shot startup: guard, environment check, start. A helper would exist only to lower the count. The component work for F01 will move it. |
| F04 | [`src/daemon/reports.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/src/daemon/reports.rs) | Overall Code Complexity | DEBT | Give quota reports their own checked-window admission; separate a pure paste outcome (human, exact, corrupt) from its ordered effects. Keep note_corrupted before the sequential rejection before notify. |
| F05 | [`src/daemon/session_request.rs:40`](https://github.com/zbalint/a2amx/blob/c2e8967/src/daemon/session_request.rs#L40) | Complex Conditional (2 complex conditional expressions) | TRADE | Empty argv or a zero dimension share one error text and one check order. A predicate method would wrap the same condition. |
| F06 | [`src/grant.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/src/grant.rs) | String Heavy Function Arguments | DEBT | One 930-line module holds the grant table, help, the accepted-grants file, consent text and lookup, and passes (grant, reason) as two strings. Split by those jobs and name the proposed grant type. Texts, order and unknown-name fallback unchanged. |
| F07 | [`src/messaging/validation.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/src/messaging/validation.rs) | String Heavy Function Arguments | TRADE | Validators whose input is the raw text. Prevalidated string types risk changing which error comes first. |
| F08 | [`src/prefix.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/src/prefix.rs) | Primitive Obsession | TRADE | A Prefix type must keep every byte representable (tests/prefix.rs pins a hex fallback), so it would guarantee nothing; the status hint and the viewer need their own notations, and no two byte parameters are confused today. Reclassified from DEBT when spec 3j264 was reviewed, agreeing with the consultant. |
| F09 | [`src/slack.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/src/slack.rs) | String Heavy Function Arguments | DEBT | Typed Web API method choosing its token, channel ids through the blocking stages, a post built by a plain or a tagged policy. Keep their asymmetric validation and escaping. |
| F10 | [`src/store.rs:281`](https://github.com/zbalint/a2amx/blob/c2e8967/src/store.rs#L281) | Code Duplication | DEBT | A recipient identity type (boot, session) for the queries that now take two strings. Fail scope (whole boot or one recipient) and list scope (all history or one recipient) stay distinct types, since None means different things in each. |
| F11 | [`src/store.rs:302`](https://github.com/zbalint/a2amx/blob/c2e8967/src/store.rs#L302) | Code Duplication | DEBT | As F10. A cross-boot test pins the scopes first. |
| F12 | [`src/store.rs:320`](https://github.com/zbalint/a2amx/blob/c2e8967/src/store.rs#L320) | Code Duplication | DEBT | As F10. |
| F13 | [`src/store.rs:340`](https://github.com/zbalint/a2amx/blob/c2e8967/src/store.rs#L340) | Code Duplication | DEBT | As F10. No generic job macro. |
| F14 | [`src/store.rs:827`](https://github.com/zbalint/a2amx/blob/c2e8967/src/store.rs#L827) | Code Duplication | TRADE | Two different EXISTS queries; the changing open-state rule is already one macro. |
| F15 | [`src/store.rs:866`](https://github.com/zbalint/a2amx/blob/c2e8967/src/store.rs#L866) | Code Duplication | TRADE | As F14. |
| F16 | [`src/team/confine_table.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/src/team/confine_table.rs) | String Heavy Function Arguments | DEBT | Labels and accessors are paired twice. A field enum carrying both drives merge and validation; dedup and precedence order unchanged, crossed invalid fields tested. |
| F17 | [`tests/activity.rs:41`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/activity.rs#L41) | Code Duplication | TRADE | Five independent literal state traces with different asymmetries. A step interpreter would state them less directly. |
| F18 | [`tests/activity.rs:54`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/activity.rs#L54) | Code Duplication | TRADE | As F17. The test name overstates what it repeats. |
| F19 | [`tests/activity.rs:67`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/activity.rs#L67) | Code Duplication | TRADE | As F17. |
| F20 | [`tests/activity.rs:79`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/activity.rs#L79) | Code Duplication | TRADE | As F17. |
| F21 | [`tests/activity.rs:91`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/activity.rs#L91) | Code Duplication | TRADE | As F17. |
| F22 | [`tests/attach_cli/viewer.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/attach_cli/viewer.rs) | Low Cohesion | DEBT (consultant TRADE) | Idle auto-switch tests (five of them) are a separate behaviour from input blocking and resize; move them to their own module. Low value. The consultant prefers one viewer contract in one file. |
| F23 | [`tests/attach_model/input.rs:74`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/attach_model/input.rs#L74) | Code Duplication | DEBT | A timed viewer fixture replaces the repeated clock and model setup. Times and expected intents stay literal in each test. |
| F24 | [`tests/attach_model/input.rs:104`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/attach_model/input.rs#L104) | Code Duplication | DEBT | As F23. |
| F25 | [`tests/bridge/main.rs:749`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/bridge/main.rs#L749) | Large Method (LoC = 79 lines) | DEBT | A tools/call helper on the bridge process removes the repeated JSON-RPC encode and decode; one live process through the journey stays. The title says three tools and lists four. |
| F26 | [`tests/codescene_count/scan.rs:82`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/codescene_count/scan.rs#L82) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | One invocation contract checked on the raw argument log. |
| F27 | [`tests/codescene_count/scan.rs:98`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/codescene_count/scan.rs#L98) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE (consultant DEBT) | One claim: edits and untracked files change nothing. A logged-scan helper is worthwhile dedup but does not split that claim. The consultant counts the helper as the fix. |
| F28 | [`tests/codescene_count/scan.rs:130`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/codescene_count/scan.rs#L130) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Two claims (staged tree identity, content handed to the tool) become two named tests over one staged fixture. |
| F29 | [`tests/codescene_count/scan.rs:184`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/codescene_count/scan.rs#L184) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | One relational test comparing a commit scan with a tree scan. |
| F30 | [`tests/codescene_count/scan.rs:383`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/codescene_count/scan.rs#L383) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Report files and rule-run invocation are two claims over one scenario; give each a named test. Golden values stay literal. |
| F31 | [`tests/common/mod.rs:452`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/common/mod.rs#L452) | Excess Number of Function Arguments (Arguments = 5) | DEBT | One creation entry point on the existing TeamAgent fixture, returning a named agent (id, token, address) instead of a positional triple. About 70 call sites. |
| F32 | [`tests/common/pty.rs:83`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/common/pty.rs#L83) | Excess Number of Function Arguments (Arguments = 5) | DEBT | Build the tty options (program, cwd, env) separately from starting the PTY, replacing the five-argument funnel. |
| F33 | [`tests/confine/grants_links_and_env.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/confine/grants_links_and_env.rs) | String Heavy Function Arguments | TRADE | Raw argument windows are the oracle, including the asymmetric empty-to-config mapping. |
| F34 | [`tests/confine/harnesses/wrap.rs:77`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/confine/harnesses/wrap.rs#L77) | Large Method (LoC = 115 lines) | DEBT | Keep the full literal argument vector but write it as one token group per mount operation, so order is visible. Nothing derived from the plan. |
| F35 | [`tests/confine/plan_limits.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/confine/plan_limits.rs) | Low Cohesion | DEBT | Wrap failures, request size limits, precedence and host checks are separate stages; group by stage and split the mixed test. |
| F36 | [`tests/daemon_cli/main.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/daemon_cli/main.rs) | String Heavy Function Arguments | TRADE | The strings are the CLI boundary under test. |
| F37 | [`tests/daemon_cli/notice_pins.rs:227`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/daemon_cli/notice_pins.rs#L227) | Large Method (LoC = 70 lines) | DEBT | StartedDaemon already launches detached sessions; use it instead of the second copy of that script. |
| F38 | [`tests/delivery.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/delivery.rs) | String Heavy Function Arguments | DEBT | An accepted-message handle (status, wait, cancel) with explicit wire state strings. |
| F39 | [`tests/discord/rest.rs:14`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/discord/rest.rs#L14) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | One recorded-request assertion for method, path and exact JSON; callers keep literal bodies. |
| F40 | [`tests/discord/rest.rs:143`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/discord/rest.rs#L143) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | One captured request checked completely. |
| F41 | [`tests/discord/rest.rs:190`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/discord/rest.rs#L190) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Send-input and channel-name rejections are two groups, each with its own empty fake and zero-request check. |
| F42 | [`tests/discord/rest.rs:221`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/discord/rest.rs#L221) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | Four entry points share one no-traffic invariant; a table would erase their types. |
| F43 | [`tests/discord/rest.rs:277`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/discord/rest.rs#L277) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | One 429 sequence: attempts, elapsed bound and error must belong to the same call. |
| F44 | [`tests/docs_examples.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/docs_examples.rs) | Bumpy Road Ahead (bumps = 2) | DEBT | A single pass with an optional current block replaces the nested fence search; an unterminated fence still fails. |
| F45 | [`tests/emulator_render/full_render.rs:18`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_render/full_render.rs#L18) | Code Duplication | TRADE | Two short literal terminal goldens. |
| F46 | [`tests/emulator_render/full_render.rs:29`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_render/full_render.rs#L29) | Code Duplication | TRADE | As F45. |
| F47 | [`tests/emulator_roundtrip.rs:21`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_roundtrip.rs#L21) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Compare the two rows as literal text, cursor separately. |
| F48 | [`tests/emulator_roundtrip.rs:33`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_roundtrip.rs#L33) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | Three replies from one evolving emulator. |
| F49 | [`tests/emulator_roundtrip.rs:49`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_roundtrip.rs#L49) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Compare colour and attribute presence together per sampled cell. |
| F50 | [`tests/emulator_roundtrip.rs:63`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_roundtrip.rs#L63) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | Wide glyph, spacer and cursor are one geometry witness. |
| F51 | [`tests/emulator_roundtrip.rs:75`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_roundtrip.rs#L75) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | The modes must coexist in one state. |
| F52 | [`tests/emulator_roundtrip.rs:87`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/emulator_roundtrip.rs#L87) | Large Assertion Blocks (Large assertions = 1 block(s)) | FP | Two negative checks. Probed: the test alone scores 10.00 with no finding; it is reported only beside the other blocks in the file. Provisional: reassess after T4, since a clean isolated score does not show that the whole-file rule is wrong. |
| F53 | [`tests/gateway.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/gateway.rs) | String Heavy Function Arguments | DEBT | A shared conversation fixture (channel, sender, text) for gateway tests; convert to Event at one place, keep raw odd input possible. |
| F54 | [`tests/gateway_away_tags.rs:125`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/gateway_away_tags.rs#L125) | Code Duplication | DEBT | The away-tags fixture takes over pairing, agent and binding setup; each test keeps its config and literal expectations. |
| F55 | [`tests/gateway_away_tags.rs:155`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/gateway_away_tags.rs#L155) | Code Duplication | DEBT | As F54. |
| F56 | [`tests/gateway_away_tags.rs:188`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/gateway_away_tags.rs#L188) | Code Duplication | DEBT | As F54. |
| F57 | [`tests/gateway_bots.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/gateway_bots.rs) | String Heavy Function Arguments | DEBT | As F53. |
| F58 | [`tests/hook.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/hook.rs) | String Heavy Function Arguments | DEBT | Shares the message handle of F38; raw hook payloads stay raw. |
| F59 | [`tests/human_inbound/gateway_capability.rs:300`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/human_inbound/gateway_capability.rs#L300) | Code Duplication | TRADE | Two separate wire examples; a patched common base could hide a required absence. |
| F60 | [`tests/human_inbound/gateway_capability.rs:314`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/human_inbound/gateway_capability.rs#L314) | Code Duplication | TRADE | As F59. |
| F61 | [`tests/messaging/limits_and_envelopes.rs:10`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/messaging/limits_and_envelopes.rs#L10) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Size limits, delivery pacing and configurable defaults are separate; compare the whole defaults value against literals. |
| F62 | [`tests/messaging/limits_and_envelopes.rs:212`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/messaging/limits_and_envelopes.rs#L212) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | The two compound-stream checks get their own named test. |
| F63 | [`tests/messaging/limits_and_envelopes.rs:235`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/messaging/limits_and_envelopes.rs#L235) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Group the bare cases by grammar part, printing the failing input. |
| F64 | [`tests/messaging/limits_and_envelopes.rs:320`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/messaging/limits_and_envelopes.rs#L320) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | Split accepted boundaries from rejected names with literal diagnostics. |
| F65 | [`tests/messaging/paste_and_teams.rs:135`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/messaging/paste_and_teams.rs#L135) | Large Method (LoC = 88 lines) | DEBT | One test per visibility rule with a shared both-directions assertion; all twelve literal pairs kept. |
| F66 | [`tests/picker/view.rs:150`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/picker/view.rs#L150) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | One history: expand, first cancel restores, second exits. |
| F67 | [`tests/picker/view.rs:308`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/picker/view.rs#L308) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | A shared assertion for the empty active filter state (not the one that demands a selection). |
| F68 | [`tests/picker/view.rs:323`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/picker/view.rs#L323) | Large Assertion Blocks (Large assertions = 1 block(s)) | DEBT | As F67. |
| F69 | [`tests/picker/view.rs:477`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/picker/view.rs#L477) | Large Assertion Blocks (Large assertions = 1 block(s)) | TRADE | A fixture that proves its precondition through public actions. |
| F70 | [`tests/presence/presence_clock.rs:31`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/presence/presence_clock.rs#L31) | Code Duplication | FP | Different timelines; the common spelling is arithmetic, not shared logic. |
| F71 | [`tests/presence/presence_clock.rs:63`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/presence/presence_clock.rs#L63) | Code Duplication | FP | As F70. |
| F72 | [`tests/privilege.rs:92`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/privilege.rs#L92) | Bumpy Road Ahead (bumps = 2) | DEBT (consultant TRADE) | Name the cleanup and leftover-home checks as steps that return an optional failure; all failures still collected. Low value. The consultant prefers the explicit sequence. |
| F73 | [`tests/quota/daemon_limits.rs:24`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/quota/daemon_limits.rs#L24) | Excess Number of Function Arguments (Arguments = 5) | DEBT | A screen fixture owns its script and the size it needs, removing the mispairable arguments. |
| F74 | [`tests/quota/omp_usage_parsing.rs:4`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/quota/omp_usage_parsing.rs#L4) | Code Duplication | TRADE | Small literal input and expected map. |
| F75 | [`tests/quota/omp_usage_parsing.rs:121`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/quota/omp_usage_parsing.rs#L121) | Code Duplication | TRADE | As F74. |
| F76 | [`tests/slack/watch.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/slack/watch.rs) | String Heavy Function Arguments | DEBT | Helpers take the fake and a named wire envelope instead of interchangeable strings. |
| F77 | [`tests/slack/watch/credentials.rs:210`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/slack/watch/credentials.rs#L210) | Code Duplication | DEBT | One observation of exact error and connection count; the two stage loops stay, counts literal. |
| F78 | [`tests/slack/watch/credentials.rs:222`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/slack/watch/credentials.rs#L222) | Code Duplication | DEBT | As F77. |
| F79 | [`tests/slack/watch/events.rs:215`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/slack/watch/events.rs#L215) | Code Duplication | DEBT | A minimal envelope fixture shared by the two cases. Not the fuller existing one, which would weaken the sparse shape. |
| F80 | [`tests/slack/watch/events.rs:235`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/slack/watch/events.rs#L235) | Code Duplication | DEBT | As F79. |
| F81 | [`tests/status/team_line.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/status/team_line.rs) | Duplicated Assertion Blocks | DEBT | Separate width truncation from overflow regions and share the region check; golden bytes stay. |
| F82 | [`tests/status_layout.rs:188`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/status_layout.rs#L188) | Code Duplication | TRADE | Separate exact byte and click-region goldens. |
| F83 | [`tests/status_layout.rs:204`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/status_layout.rs#L204) | Code Duplication | TRADE | As F82. |
| F84 | [`tests/statusline/daemon_reports.rs`](https://github.com/zbalint/a2amx/blob/c2e8967/tests/statusline/daemon_reports.rs) | String Heavy Function Arguments | DEBT | A test session type that runs the CLI with its own endpoint and token and reads its own quota. |
