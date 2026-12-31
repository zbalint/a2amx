# Spec 3j251: the OMP smoke tests follow OMP's on-demand tools

## 0. Status

LOCKED. Main checkout, branch `develop`; context `a2amx-i33-3j251`; test seam:
`cargo test --test omp_smoke -- --ignored` (needs the `omp` binary; verified with 19.9.1).
**Scope:** `tests/omp_smoke.rs`. Does not touch `extension/`, `src/`, other tests, or `docs/`
(the architect updates the backlog).

## 1. Why

Two ignored tests fail with OMP 19.8.7, 19.8.10 and 19.9.1 (backlog I33): they look for the a2amx tools
among the model request's top-level `tools`. OMP offers extension tools on demand: the `bash` tool's
description lists each as a command and `eval` code can call them as `tool.NAME(...)`. Probes on 19.9.1
showed the contract holds: the main session can call `list_agents` by both routes, and a subagent can by
neither, because the extension registers only for the main session. The tests are obsolete; the extension
is not. Rejected: setting `loadMode` or otherwise forcing top-level tools (changes product behaviour to
satisfy a test).

## 2. The calls

Two routes, each run as its own OMP launch with its own fake server and temp home, so no result of one can
satisfy the other:

- bash: tool `bash`, command `list_agents -j '{}'`;
- eval: tool `eval`, `language` `py`, code `print(await tool.list_agents({}))`.

Only `list_agents` is executed. `send_message` and `message_status` are checked for visibility only.

## 3. Main session (`real_omp_calls_the_messaging_tools_natively`)

The test runs both routes. For each:

- the first request's `request["tools"]` is an array holding a `bash` and an `eval` entry;
- the `bash` entry's `function.description` has a line starting "- `NAME`" for each of `list_agents`,
  `send_message`, `message_status` (the failure names the missing one);
- the result of the scripted call (a request whose last role is `tool`) contains `agent-review@host-a`.

## 4. Subagent (`a_subagent_gets_no_messaging_tools`)

The test runs both routes. For each, the spawned task text is "Reply with the word ok after CALL {json}",
ending in the JSON object of that route's call (the fake server parses everything after `CALL `).

- The main request's `bash` description lists "- `send_message`" (same check as §3).
- The subagent's first request (last user text holds the task's prefix): `request["tools"]` is a non-empty
  array with a `bash` and an `eval` entry, and its serialized form contains none of `list_agents`,
  `send_message`, `message_status`.
- Then wait for the subagent's request with the same prefix and last role `tool`, whatever its content,
  and assert on its tool result: bash contains `list_agents: command not found`; eval contains
  `Unknown tool` and `list_agents`; neither contains `agent-review@host-a`.

## 5. Out of scope

The native-message test, supporting OMP versions that list the tools top-level, executing `send_message` or
`message_status`, refactoring for existing CodeScene findings (handled after this spec).

## 6. Acceptance

1. `cargo test --test omp_smoke -- --ignored` passes all 3 ignored tests; `cargo test --test omp_smoke`,
   `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` pass.
2. (Tester) In a scratch copy, each alone, quoting the failing assertion (a timeout or start-up failure is
   not a kill): (a) `extension/omp.ts` registers no tools: both tool tests fail; (b) the `kind !== "main"`
   return removed: the subagent test fails. If (b) survives or only breaks the bridge, report what else
   keeps the subagent out; that is a finding about the guard, not a failure of this spec. Neither mutant
   re-executes the binary.
3. (Architect) CodeScene: comparing `origin/develop` with the final commit shows no added finding.

## Claims about existing code

| claim | file:line or test | verified how |
| --- | --- | --- |
| both tool tests fail on 19.9.1 with top-level tools `read, bash, edit, eval, ...` | `cargo test --test omp_smoke -- --ignored` | probed |
| main session: `bash` and `eval` calls of `list_agents` return the peer | temporary edits of `tests/omp_smoke.rs`, restored | probed |
| subagent: `bash` answers `list_agents: command not found` (exit 127); `eval` raises `RuntimeError: Unknown tool from js runtime: list_agents` | same | probed |
| the subagent's tool descriptions never mention `send_message` | same | probed |
| `eval` takes `language` (`py`/`js`) and `code`; in `py`, a tool call must be awaited | request dump; probe (an unawaited call only prints a coroutine) | probed |
| tools are registered only past `if (sessionContext?.agent?.kind !== "main") return;` | `extension/omp.ts:625-643` (guard at 626) | read |
| the SPAWN reply holds the task text | `tests/omp_smoke.rs:383-388` | read |
| a `CALL` whose remainder is not one JSON object is silently answered with text | `tests/omp_smoke.rs:322-331` | read |

## Amendment 1 (2026-12-31): where OMP lists the commands

§1, §3, §4 and the claims table said the `bash` tool's description lists the extension tools. That is wrong:
on 19.9.1 the lines "- `NAME` — ..." (under "More commands") are in the request's first message, role
`system`. The `bash` entry's description names none of them. The `eval` entry's `function.description` does
have a line starting "Session tool names:" that names them. Found by the developer.

Read the checks of §3 and §4 as:

- Main session (§3, and `send_message` in §4): the first message (`request["messages"][0]`, role `system`)
  has a line starting "- `NAME`" for each name the section requires; and the `eval` entry's "Session tool
  names:" line holds `list_agents`, `send_message` and `message_status`.
- Subagent (§4): as written for `request["tools"]` (none of the three names), and in addition its first
  message, role `system`, has no line starting "- `NAME`" for any of the three.

The array, `bash`/`eval` entry, result and acceptance rules are unchanged.

## Review record

Models: architect Claude Sonnet 5.6; consultant Codex (GPT-6); developer Antigravity CLI, Gemini Helium
(Medium); tester OMP, opencode-go/deepseek-v4.1-flash.

BLOCKED/amend cycles: 1.

| Found at | By | Problem | Resolution |
| --- | --- | --- | --- |
| Draft review | consultant | the draft executed only the `bash` route, so a hidden but callable `eval` binding would pass | both routes probed and executed |
| Draft review | consultant | empty or missing `tools` would pass the absence check; the first subagent request has no result | array shape required; separate wait for the result |
| Implementation | developer | the spec put the command listing in the `bash` tool's description; it is in the system message (the architect's probe searched the whole request) | Amendment 1 |
| Implementation | developer | the file grows to 1,009 lines, over the 1,000-line goal | split by the next spec, before the push |

Tester pass and architect review: no other problem. Both mutants killed by named assertions. The subagent
system-message absence check was not reached on its own, because the tools-array check fails first.
CodeScene from `origin/develop`: no added finding (97 to 96).
