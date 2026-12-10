# Golden cases

`golden.json` is a list of cases `{"fn", "input", "expected"}`: a function of
`protocols/accord/skills/accord-initiator/scripts/accord_initiator.py` (or of Python's `difflib`, `json` and `round` that the script
relies on), its input, and its output as the script prints it, `json.dumps({"ok": ...} or {"error": ..., "refusal": ...}, indent=2)`.
A `session` case is a list of commands run in order, with each result, the state after it, and the final state file.

They were produced with a throwaway Python harness (not kept in the repository) that imports the script with `ACCORD_EMBEDDING=off`,
runs hand-written inputs and randomized ones (seed 7) through the same functions, and keeps every hand-written case, two of each
randomized function, and four sessions. `tests/differential.rs` checks that the library prints the same text, byte for byte; the same
test runs a larger file of the same shape when `ACCORD_DIFF_CASES` names one.

One deliberate exception: from the step `diverges_at` of a case, the library does not follow the script. The script sends VERIFY with the
lists the caller gave, empty when it gave none; the library takes the lists from the problem frame when it builds the VERIFY requests
(`required-knowledge` and `objective` atoms), and skips VERIFY when both are empty. The two `session` cases (71, 72) of `golden.json` and the
two sequences (`run-key-3`, `self-driving-1`) of `cli.json` hand their lists to `handle` after that point, so the script runs VERIFY and the
library has locked. The steps before `diverges_at` are still the script's, byte for byte; the steps after it are not compared, and the
library's own tests (`tests/session.rs`) cover what it does there.

# CLI transcripts

`cli.json` is a list of command sequences run through `accord_initiator.py` (with `ACCORD_EMBEDDING=off`), each `{"name", "env",
"state", "steps"}`: the environment (`ACCORD_STATE`, `ACCORD_RUN_KEY`, `ACCORD_STATE_DIR`), the state file the sequence keeps, and for
each step its arguments, its standard input, the files written before it (text, `{"hex": ...}` for bytes that are not UTF-8, or
`{"dir": true}`), its exit code, its standard output and the state file after it. The random id of a session (`init --task`) is written
`{SID}` (under a run key it is derived from the key, which `tests/cli.rs` checks against the script's value); `atoms_by_agent` of `frame` is in name order (the script's is Python's hash order); a usage error keeps only its exit code,
since its text is `argparse`'s; the output of `--help` is not kept.

They were recorded by a throwaway harness (not kept in the repository) that runs the same sequences through the script and through the
command (`cargo run --example ioc-accord --features cli`), compares the standard output, the exit code and every file each leaves, byte
for byte, over hand-written sequences (every error path), randomized self-driving and step-by-step sessions, run keys, and a fuzz of the
JSON reader, and keeps a modest subset. `tests/cli.rs` replays them.

# A2A Parts

`a2a/` holds what the [A2A binding](../../../../docs/protocols/accord/a2a-binding.md) puts on the wire, in the JSON form of an A2A Part
(`{"text", "mediaType"}`): for each phase (CONVENE, FRAME, GROUND, CLARIFY, VERIFY) the request and the reply, then the execution request
and its reply, and `skill.json`, the AgentCard skill. The requests are what a `Session` writes (the delivery header, a blank line, the
body), each reply echoes the header of its request and is accepted by `Session::handle`, and the skill is `ioc_accord::a2a_binding::skill()`.
A host that carries ACCORD over A2A compares its Part and skill types with these files. `tests/a2a_binding.rs` builds them, compares them with
the files and checks them; `UPDATE_FIXTURES=1 cargo test --test a2a_binding` writes them.

One exception: the execution reply is written by hand in the test (`LOCK_STATUS: RECEIVED`, then a sentence), since the reply to an
`EXECUTION_REQUEST` is free text that no `Session` produces or reads.
