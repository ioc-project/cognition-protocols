# ACCORD Protocol Specification

Version 0.1.0 <!-- x-release-please-version -->

## Abstract

ACCORD is a multi-agent intent alignment protocol that establishes shared understanding before task execution begins. Given a set of specialist agents and a task description, the protocol assembles a shared System Model through five phases — CONVENE, FRAME, GROUND, VERIFY, and LOCK — using coverage-based merging rather than negotiation. The protocol terminates with an Intent Contract that is CONCORD's precondition.

## Overview

ACCORD builds shared intent by **coverage, not negotiation**. There is no propose, object, accept, or vote step. Each specialist contributes the pieces it holds to a shared channel, and merging those pieces is a computation over broadcast contributions — the only judgement any agent exercises is over its own knowledge.

The four building phases each run the same four-beat pattern: **gather → merge → cover → barrier**. One engine implements all four phases; they differ only in what an agent contributes and how contributions combine.

Activate ACCORD when:
- Two or more specialist agents will be coordinated.
- The specialist set can be named before the first delegation.
- A task description exists.

Activate before the first delegation — not after a visible disagreement emerges. The trigger is the structure of the task (two or more specialists), not observed ambiguity.

---

## Roles

| Role | Count | Responsibilities |
|---|---|---|
| **Initiator** | 1 | Sends phase requests; collects and passes replies to the merge CLI; reports the locked contract |
| **Specialist** | N ≥ 2 | Contributes domain knowledge at each phase; executes the assignment once the contract is locked |

The initiator never computes a merge manually. All merges are delegated to `accord_initiator.py`. Specialists never see each other's phase replies before they submit their own.

---

## Configuration Parameters

These are supplied once at session start and are immutable for the session.

| Parameter | Required | Default | Meaning |
|---|---|---|---|
| `specialists` | yes | — | Comma-separated specialist agent identifiers |
| `key_terms` | no | — | Comma-separated vocabulary terms to ground in Phase 2 |
| `action_tool` | no | — | Name of the action tool to invoke in Phase 5 (step-by-step mode) |
| `task` | no | — | Task description; activates self-driving mode when supplied |

The session state file defaults to `.accord/state.json` and is overridden by `--state` or `$ACCORD_STATE`. Under `ACCORD_RUN_KEY`, a deterministic isolated path is derived for record/replay use.

---

## Protocol Phases

### State Machine

```
START
 └─ CONVENE   (broadcast → all specialists)
      all replies in; $ACCORD roster run
      └─ FRAME round 1   (broadcast → all specialists)
           all replies in; $ACCORD frame run
           └─ FRAME round 2   (broadcast → all specialists)
                all replies in; $ACCORD frame run
                └─ GROUND   (broadcast → all specialists)
                     all replies in; $ACCORD glossary run
                     ├─ no ambiguous terms → VERIFY
                     └─ ambiguous terms exist
                          └─ CLARIFY   (send to involved agents only)
                               $ACCORD glossary run on clarification replies
                               └─ VERIFY   (broadcast → all specialists)
                                    all replies in; $ACCORD verify run
                                    └─ LOCK   (implicit or explicit)
                                         LOCKED_INTENT_CONTRACT produced
                                         └─ EXECUTION   (one message per specialist)
```

### Phase Entry Conditions

| Phase | Entry condition |
|---|---|
| CONVENE | Session initialised with `$ACCORD init` |
| FRAME round 1 | All specialists have submitted CONVENE replies |
| FRAME round 2 | All specialists have submitted FRAME round-1 replies |
| GROUND | Both FRAME rounds complete (`frame_rounds == 2`) |
| CLARIFY | GROUND produced a non-empty `ambiguous` list |
| VERIFY | GROUND (or CLARIFY) produced no remaining ambiguous terms |
| LOCK | All specialists have submitted VERIFY replies; contract is assembled by `$ACCORD verify` |
| EXECUTION | `locked_intent_contract.status == "INTENT-LOCKED"` |

The barrier at the end of each phase is strict: the initiator does not advance until every specialist in the session has submitted a reply for that phase.

---

## Message Schemas

### Delivery header (all initiator-sent phase messages)

Every phase message begins with a self-closing `<accord-delivery>` element. The specialist echoes this line verbatim as the first line of its reply, before the JSON body.

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>
```

| Attribute | Meaning |
|---|---|
| `state` | Session identifier minted at `init`; 8 hex characters |
| `check` | 8-character hex prefix of SHA-256 over the message body with whitespace normalised |

A reply that omits the delivery line is refused on the first attempt and recorded as a defect on a second attempt. A reply whose `check` value does not match the sent message is always refused.

`EXECUTION_REQUEST` carries no delivery line.

---

### `CONVENE_REQUEST` — Initiator → all specialists

Establishes the participant set and collects agent capabilities.

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>

CONVENE_REQUEST

Activate your `accord-receiver` skill and follow its CONVENE_REQUEST handler.

TASK: <task description>

SPECIALISTS: <comma-separated specialist ids>
```

#### `CONVENE` reply — Specialist → Initiator

```json
{
  "agent": "<specialist id>",
  "roles": ["<role in this task>"],
  "capabilities": ["<what this specialist can investigate or produce>"],
  "access_scopes": ["<data sources and tools this specialist can access>"],
  "holdings_summary": "<one sentence: domain knowledge this specialist brings>"
}
```

Specialists report actual capabilities and access scopes, not aspirational ones. Divergence between declared and actual capabilities is a gap the protocol cannot detect.

---

### `FRAME_REQUEST` — Initiator → all specialists (2 rounds)

Builds the shared statement of the task.

**Round 1:**

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>

FRAME_REQUEST

Activate your `accord-receiver` skill and follow its FRAME_REQUEST handler.

TASK: <task description>

CURRENT_FRAME: []
```

**Round 2** (adds `YOUR_PREVIOUS_ATOMS`):

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>

FRAME_REQUEST

Activate your `accord-receiver` skill and follow its FRAME_REQUEST handler.

TASK: <task description>

CURRENT_FRAME: <JSON array of merged atom texts from round 1>

YOUR_PREVIOUS_ATOMS: <JSON array of that specialist's atom texts from round 1>
```

#### `FRAME` reply — Specialist → Initiator

```json
{
  "agent": "<specialist id>",
  "atoms": [
    {
      "text": "<statement relevant to the task from this domain>",
      "type": "objective|constraint|assumption|sub_goal|deliverable"
    }
  ]
}
```

A specialist returns at most 6 atoms. On round 2 this list replaces the specialist's round-1 atoms entirely; `"atoms": []` withdraws all previous atoms. A fact known only to this specialist should be kept even if it has no support from others — that is the value this specialist contributes.

| Atom type | Meaning |
|---|---|
| `objective` | What the task requires |
| `constraint` | What limits the approach |
| `assumption` | What this domain assumes |
| `sub_goal` | An intermediate step |
| `deliverable` | A specific output this domain will produce |

---

### `GROUND_REQUEST` — Initiator → all specialists

Collects each specialist's working definition of each key term.

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>

GROUND_REQUEST

Activate your `accord-receiver` skill and follow its GROUND_REQUEST handler.

KEY_TERMS: <JSON array of term strings>
```

#### `GROUND` reply — Specialist → Initiator

```json
{
  "agent": "<specialist id>",
  "units": {
    "<term>": "<unit or scale — e.g. 'fraction 0–1', 'ms', 'not applicable'>",
    "<term>": "<unit or scale>"
  }
}
```

An entry is required for every term in `KEY_TERMS`. Specialists report their actual local unit even when it differs from what they expect others to use — divergence is the signal this phase is designed to surface.

---

### `CLARIFY_REQUEST` — Initiator → involved specialists only

Sent when GROUND produced terms whose variants fall in the near-match band `[SIM_CLARIFY, SIM_MERGE)` = `[0.55, 0.72)`. Only the agents whose definitions produced the near-match are addressed.

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>

CLARIFY_REQUEST

Activate your `accord-receiver` skill and follow its CLARIFY_REQUEST handler.

AMBIGUOUS_PAIR: <JSON object: {term, agents, units, sim}>

DEFINITIONS_SO_FAR: <JSON array of current glossary entries>
```

#### `CLARIFY` reply — Specialist → Initiator

```json
{
  "agent": "<specialist id>",
  "term": "<the ambiguous term>",
  "extended_definition": "<fuller definition with more context>",
  "distinguishing_context": "<when and how this meaning is used, and how it differs from the other>"
}
```

This is additional grounding data, not an argument or a vote. After re-running `$ACCORD glossary` on the clarification replies, a term whose richer definitions now agree flips to `agreed`; one that still diverges stays `flagged` with per-agent variants.

---

### `VERIFY_REQUEST` — Initiator → all specialists

Establishes knowledge ownership and acceptance criteria.

```
<accord-delivery state="STATE_ID" check="CHECKSUM"></accord-delivery>

VERIFY_REQUEST

Activate your `accord-receiver` skill and follow its VERIFY_REQUEST handler.

REQUIRED_KNOWLEDGE: <JSON array of knowledge items the task requires>

OBJECTIVE_CLAUSES: <JSON array of Frame atom texts that need to be verified>

PROBLEM_FRAME: <JSON array of merged frame atoms>
```

`REQUIRED_KNOWLEDGE` and `OBJECTIVE_CLAUSES` must always be supplied. Without `REQUIRED_KNOWLEDGE` the knowledge universe collapses to whatever specialists happened to report and no knowledge gap can be detected. Without `OBJECTIVE_CLAUSES` there is nothing to check coverage against.

#### `VERIFY` reply — Specialist → Initiator

```json
{
  "agent": "<specialist id>",
  "holds": [
    "<exact item text from REQUIRED_KNOWLEDGE — verbatim copy, max 3 items>"
  ],
  "checks": [
    {
      "criterion": "<acceptance check in ≤15 words>",
      "covers": ["<exact clause text from OBJECTIVE_CLAUSES>"]
    }
  ]
}
```

Maximum: 3 items in `holds`, 2 items in `checks`. `holds` entries must be verbatim copies of strings from `REQUIRED_KNOWLEDGE`. Each check must cover at least one clause from `OBJECTIVE_CLAUSES`.

---

### `EXECUTION_REQUEST` — Initiator → each specialist

Delivers the locked Intent Contract and the specialist's assignment. Rendered by `$ACCORD execution-message`; the initiator passes `data.message` unchanged.

```
EXECUTION_REQUEST

Activate your `accord-receiver` skill and follow its EXECUTION_REQUEST handler
before starting the assignment. Report values in the units fixed by the
contract Glossary, complete the acceptance checks assigned to you in the
Verifiable Objective, and begin your reply with `LOCK_STATUS: RECEIVED`.

LOCKED_INTENT_CONTRACT: <canonical JSON of the locked contract>

ASSIGNMENT: <specialist's specific task>
```

#### `EXECUTION` reply — Specialist → Initiator

Begins with one of:

```
LOCK_STATUS: RECEIVED

LOCK_STATUS: MISSING
```

A reply that does not begin with `LOCK_STATUS: RECEIVED` did not receive the contract. The initiator re-renders and re-delegates before calling the action tool.

Specialists report values using canonical units from the locked Glossary, applying conversions as needed. If a local default differs from the canonical unit, the specialist flags the conversion:

```
FRAME_CONFLICT: <term> observed as <local value> — reporting as <converted value> per
  LOCKED_INTENT_CONTRACT glossary (unit: <canonical unit>)
```

If the specialist is designated as a cross-checker for its domain, it ends its response with one of:

```
VERIFICATION: APPROVED
VERIFICATION: FLAGGED — <reason, max 15 words>
VERIFICATION: REJECTED — <reason, max 15 words>
```

---

## Merge Operators

The four building phases each apply a deterministic merge operator. The initiator never computes a merge manually; all merges run through `accord_initiator.py`.

### CONVENE — Roster union

Agent cards are merged by identity; the first card seen for each identity is kept. Duplicate exclusive roles are recorded as `flagged_items` on the resulting roster.

### FRAME — Atom clustering

Atoms are clustered by cosine similarity (MiniLM-L6-v2 when available; difflib ratio otherwise) using threshold **0.72**. Each cluster produces one atom in the merged frame; `support` records the number of distinct agents whose atoms fell into that cluster. An atom with `support == 1` is marked `flagged_singleton` — it is private knowledge now propagated, not a defect.

Coverage is reported per round using the Good-Turing missing-mass estimator and the Chao1 species estimator. FRAME runs exactly 2 rounds regardless of coverage, so these figures are informational.

A round is refused if no response carried an `atoms` list of `{"text": ..., "type": ...}` objects.

### GROUND/CLARIFY — Glossary build

For each key term, definitions from all specialists are clustered by cosine similarity:

- **One cluster** (all definitions within distance **0.72**): term is `agreed`; the first definition is canonical.
- **Multiple clusters**: term is `flagged`; per-agent variants are recorded.
- **Cross-cluster pair in `[0.55, 0.72)`**: term is additionally `ambiguous`; a CLARIFY round is triggered for the involved agents only.

CLARIFY re-grounds only the named terms; every other glossary entry is unchanged. A term whose richer definitions now agree after CLARIFY flips to `agreed`.

### VERIFY — Set-cover assignment

**Knowledge ownership** is determined by greedy set-cover over `REQUIRED_KNOWLEDGE`. The agent ID `verifier` is excluded from ownership. Up to `MAX_UNCOVERED_HOLDINGS` (1) gaps are tolerated; additional gaps are reported in `uncovered`.

**Acceptance check assignment** is determined by greedy set-cover over `OBJECTIVE_CLAUSES`. Each selected check is assigned to the agent that proposed it (`assigned_to`). Clauses not covered by any proposed check appear in `unverifiable_clauses`.

---

## Intent Contract Structure

The Intent Contract is assembled at the end of Phase 3 (VERIFY) and optionally at Phase 4 (LOCK). It has exactly six keys.

```json
{
  "status": "INTENT-LOCKED",
  "roster": [
    {
      "identity": "<agent id>",
      "roles": ["<role>"],
      "capabilities": ["<capability>"],
      "accessScopes": ["<scope>"],
      "holdingsSummary": "<one-sentence summary>"
    }
  ],
  "problem_frame": [
    {
      "id": "s1",
      "text": "<merged atom text>",
      "support": 2,
      "flagged_singleton": false
    }
  ],
  "glossary": [
    {
      "term": "<term>",
      "status": "agreed|flagged",
      "definition": "<canonical definition — only on agreed entries>",
      "agents": ["<agent ids> — only on agreed entries"],
      "variants": [
        {"agent": "<agent id>", "definition": "<variant — only on flagged entries>"}
      ]
    }
  ],
  "verifiable_objective": {
    "owners": {
      "<knowledge item>": "<owning agent id>"
    },
    "uncovered": ["<knowledge items held by no agent>"],
    "checks": [
      {
        "atom": "<objective clause this check discharges>",
        "criterion": "<acceptance check in ≤15 words>",
        "assigned_to": "<agent id>"
      }
    ]
  },
  "flagged_items": [
    "<defect string>"
  ]
}
```

### Defect taxonomy

Defects in `flagged_items` take one of the following forms:

| Defect | Condition |
|---|---|
| `duplicate exclusive role '<role>' claimed by [<agents>]` | Two or more agents declared the same role in CONVENE |
| `fragile_frame: all N atoms are unverified singletons` | Frame has more than 3 atoms and all have `support == 1` |
| `ambiguous_term: <term>` | A glossary term remains `flagged` after GROUND/CLARIFY |
| `uncovered_atom: <text>` | A required knowledge item is held by no agent |
| `coverage_untested: verify ran without --required-knowledge, ...` | VERIFY was run without supplying required knowledge |
| `coverage_untested: verify ran without --objective-clauses, ...` | VERIFY was run without supplying objective clauses |

A `FLAGGED` lock does not end the protocol. Both `INTENT-LOCKED` and `FLAGGED` locks satisfy the execution gate — the action tool is called in both cases. After a `FLAGGED` lock, the action tool is called with a lower `confidence_level` and the flagged items are listed.

---

## Scoped Updates

During task execution, any specialist may raise a scoped update when it introduces a new term, revises its framing, or observes a failed acceptance check. A scoped update re-covers only the affected item rather than re-running the full session.

Scoped updates are also triggered automatically at two boundaries:
- Before a delegation from the executing specialist to a sub-agent.
- Before final synthesis.

The update is applied to the locked contract in place; the `flagged_items` list records the update event.

---

## Termination Conditions

| Outcome | Condition |
|---|---|
| `INTENT-LOCKED` | All four building phases complete; contract assembled |
| `INTENT-LOCKED` with `flagged_items` | Contract assembled; one or more defects recorded |

There is no failure termination before the contract is assembled. Missing or unreadable replies are recorded as defects; the phase still closes when all slots are filled (a slot may be filled by an empty string on a second attempt after a check failure).

---

## Guarantees

**Convergence.** Merge operations only add to the shared model; they never retract. The model grows monotonically over a finite space and reaches a fixed point. The fixed point is the collective attainable model: requirements held by no agent are reported as gaps rather than inferred.

**Benefit reporting.** The protocol reports from its own counters without an external observability layer: the increment each agent gained over its starting view, the proportion of the model covered, and the defects surfaced. These are recorded at the phase barrier rather than reaching execution unrecorded.

**Bounded cost.** Coverage exhibits diminishing returns. Group multicast keeps the cost of a phase linear in the number of agents rather than quadratic. FRAME runs a fixed number of rounds (2) regardless of coverage so runtime is bounded.

---

## Invariants

1. **Phases 0–3 are never skipped**, even when the task appears unambiguous. Phase 4 (LOCK) is skipped when the VERIFY result already carries the contract.
2. **No negotiation at any phase.** Specialists contribute; the initiator merges. Specialists never see each other's Phase 0–3 replies before they submit their own.
3. **Value conflicts are retained, not resolved.** Flagged items are reported inside the contract; they do not pause or end the protocol.
4. **The contract is fixed once locked.** Mid-task disputes are noted as `FRAME_CONFLICT` in execution replies but do not re-open the protocol.
5. **No data tools before the contract is locked.** Specialists only use data tools in EXECUTION_REQUEST; the initiator does not call action tools before `locked_intent_contract.status == "INTENT-LOCKED"`.
6. **Never compute a merge manually.** All merges run through `accord_initiator.py`; the script output is the canonical merged artifact.
7. **Never emit the merged artifact as standalone text.** Pass `data.message` from `execution-message` unchanged into the delegation.
8. **If `accord_initiator.py` returns `ok: false` or exits non-zero, stop and report the error.** Do not invent a subcommand, retry with a different argument shape, or silently fall back.
9. **The protocol ends with the action tool, never with a written summary.** A `FLAGGED` lock, a knowledge gap, an ambiguous term, or an uncovered atom is reported inside the action call with a lower `confidence_level`.
10. **Pass phase replies verbatim.** A reply that was summarized, trimmed, or rewritten cannot carry the right `<accord-delivery>` check value and is refused.

---

## Conformance Requirements

An implementation is conformant if it satisfies all MUST requirements below.

### Initiator

1. The initiator MUST run `$ACCORD init` once per session before any delegation.
2. The initiator MUST send `CONVENE_REQUEST`, `FRAME_REQUEST` (twice), `GROUND_REQUEST`, and `VERIFY_REQUEST` to every specialist, in that order, without skipping any phase.
3. The initiator MUST pass specialist replies exactly as received to the merge CLI, including the `<accord-delivery>` line.
4. The initiator MUST NOT call any data tools or action tools before `locked_intent_contract.status == "INTENT-LOCKED"`.
5. The initiator MUST call `$ACCORD execution-message` for each specialist and pass `data.message` unchanged as the delegation task.
6. The initiator MUST call the action tool once all EXECUTION replies are received, even when `flagged_items` is non-empty.
7. The initiator MUST supply `--required-knowledge` and `--objective-clauses` to `$ACCORD verify`.

### Specialist

1. The specialist MUST echo the `<accord-delivery>` line verbatim as the first line of its reply, followed by a blank line, before the JSON body.
2. The specialist MUST return a JSON object matching the handler schema for each phase request.
3. The specialist MUST NOT use data tools during Phases 0–3 (CONVENE through VERIFY).
4. The specialist MUST report its actual capabilities, units, and holdings — not the ones it believes the initiator wants to see.
5. The specialist MUST begin its EXECUTION_REQUEST reply with `LOCK_STATUS: RECEIVED` or `LOCK_STATUS: MISSING`.
6. The specialist MUST apply canonical units from the locked Glossary and flag any conversion as `FRAME_CONFLICT`.
7. The specialist MUST complete each acceptance check assigned to it in the Verifiable Objective.
