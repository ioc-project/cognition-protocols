# ACCORD Protocol Specification

Version 0.1.0 <!-- x-release-please-version -->

## Abstract

ACCORD is a multi-agent intent alignment protocol that establishes shared understanding before task execution begins. Given a set of specialist agents and a task description, the protocol assembles a shared System Model through five phases — CONVENE, FRAME, GROUND, VERIFY, and DISTRIBUTE — using coverage-based merging rather than negotiation. The protocol terminates with an Intent Contract distributed to all specialists before the action tool is called.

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
| `context` | no | — | Task description embedded in every phase message sent to specialists |

The session state file is auto-named at `init` time and printed to the caller. The path is unique per session and must be supplied to all subsequent commands via `--state`. Under `L9_ACCORD_RUN_KEY`, a deterministic isolated path is derived for record/replay use.

---

## Protocol Phases

### State Machine

```
START
 └─ CONVENE   (broadcast → all specialists)
      all replies recorded; auto-advances
      └─ FRAME round 1   (broadcast → all specialists)
           all replies recorded; auto-advances
           ├─ new atoms contributed → FRAME round 2 (broadcast → all specialists)
           │    all replies recorded; auto-advances
           │    └─ [FRAME round 3 if still new atoms]
           │         no new atoms, or round 3 complete
           └─ GROUND   (broadcast → all specialists)   [skipped when no key terms]
                all replies recorded; auto-advances
                ├─ no ambiguous terms → VERIFY
                └─ ambiguous terms exist
                     └─ CLARIFY   (send to involved agents only)
                          all replies recorded; auto-advances
                          └─ VERIFY   (broadcast → all specialists)
                               all replies recorded; contract assembled
                               └─ DISTRIBUTE   (broadcast → all specialists)
                                    all acks recorded
                                    └─ COMPLETE   (action tool called)
```

### Phase Entry Conditions

| Phase | Entry condition |
|---|---|
| CONVENE | Session initialised with `$ACCORD init` |
| FRAME round 1 | All specialists have submitted CONVENE replies |
| FRAME round N+1 | All specialists submitted FRAME round N replies AND round N produced new atoms |
| GROUND | FRAME stopped (no new atoms or round 3 complete) AND key terms configured |
| CLARIFY | GROUND produced a non-empty `ambiguous` list |
| VERIFY | GROUND (or CLARIFY) produced no remaining ambiguous terms; OR no key terms configured (FRAME → VERIFY directly) |
| DISTRIBUTE | All specialists have submitted VERIFY replies; contract assembled automatically |
| COMPLETE | All specialists have acknowledged `<accord-contract>` |

The barrier at the end of each phase is strict: the initiator does not advance until every specialist in the session has submitted a reply for that phase.

---

## Message Schemas

### Session and Integrity Attributes

Every initiator-sent message and every specialist reply carries two attributes on its root element.

| Attribute | Meaning |
|---|---|
| `state` | 8-char lowercase hex session identifier, minted at `$ACCORD init` |
| `check` | First 8 lowercase hex characters of the SHA-256 of the canonical message text |

**`state`** is the session ID printed by `$ACCORD init`. All messages in a session carry the same value. A message whose `state` does not match the recipient's current session is not recorded.

**`check`** is computed from the canonical text of the message: the message text exactly as sent, with (1) the `check` attribute removed — `check="…"` with its double quotes and the preceding space — (2) each run of whitespace in a text node collapsed to one space and leading/trailing whitespace trimmed; a text node containing only whitespace is removed; (3) the result encoded as UTF-8. The author computes the check before sending; the receiver verifies it before recording. A message that fails its check is refused on first attempt and recorded as a defect on the second. Code computes and verifies the check; agents never do so by hand.

`<accord-contract-ack/>` carries `state` and `check` over its self-closing canonical text.

---

### `<accord-convene>` — Initiator → all specialists

Establishes the participant set and collects agent capabilities.

```xml
<accord-convene state="a1b2c3d4" check="e5f6a7b8">
  <context>task description and context</context>
</accord-convene>
```

#### `<accord-convene-reply>` — Specialist → Initiator

```xml
<accord-convene-reply state="a1b2c3d4" check="1b2c3d4e">
  <roles>
    <role>your role in this task — e.g. telemetry analyst, db specialist</role>
  </roles>
  <capabilities>
    <capability>what you can investigate — e.g. query metrics, inspect deployment history</capability>
  </capabilities>
  <access_scopes>
    <scope>data sources and tools you can access — e.g. prometheus, deployment logs</scope>
  </access_scopes>
  <holdings_summary>one sentence: what domain knowledge you bring to this task</holdings_summary>
</accord-convene-reply>
```

Specialists report actual capabilities and access scopes, not aspirational ones. Divergence between declared and actual capabilities is a gap the protocol cannot detect.

---

### `<accord-frame>` — Initiator → all specialists (up to 3 rounds)

Builds the shared statement of the task.

**Round 1** (empty frame additions):

```xml
<accord-frame state="a1b2c3d4" check="e5f6a7b8" round="1">
  <context>task description and context</context>
  <frame-additions/>
</accord-frame>
```

**Round 2 and 3** (lists atoms merged since the previous exchange):

```xml
<accord-frame state="a1b2c3d4" check="e5f6a7b8" round="2">
  <context>task description and context</context>
  <frame-additions>
    <atom type="objective">merged atom text added since your last reply</atom>
  </frame-additions>
</accord-frame>
```

FRAME stops early when a round produces no new atoms, or after round 3.

#### `<accord-frame-reply>` — Specialist → Initiator

```xml
<accord-frame-reply state="a1b2c3d4" check="1b2c3d4e">
  <atoms>
    <atom type="objective|constraint|assumption|sub_goal|deliverable|required-knowledge">statement from your domain perspective</atom>
  </atoms>
</accord-frame-reply>
```

Return `<atoms/>` if the accumulated frame already covers everything your domain knows. A fact known only to this specialist should be kept even if it has no support from others — that is the value this specialist contributes.

| Atom type | Meaning |
|---|---|
| `objective` | What the task requires |
| `constraint` | What limits the approach |
| `assumption` | What this domain assumes |
| `sub_goal` | An intermediate step |
| `deliverable` | A specific output this domain will produce |
| `required-knowledge` | A piece of data or information the task depends on; claiming it during VERIFY signals this domain can supply it |

---

### `<accord-ground>` — Initiator → all specialists

Collects each specialist's working definition of each key term.

```xml
<accord-ground state="a1b2c3d4" check="e5f6a7b8">
  <context>task description and context</context>
  <key-terms>
    <term>term-name</term>
  </key-terms>
</accord-ground>
```

#### `<accord-ground-reply>` — Specialist → Initiator

```xml
<accord-ground-reply state="a1b2c3d4" check="1b2c3d4e">
  <units>
    <unit term="term-name">unit or scale — e.g. "fraction 0–1", "ms", "not applicable"</unit>
  </units>
</accord-ground-reply>
```

A `<unit>` element is required for every term in `<key-terms>`. Specialists report their actual local unit even when it differs from what they expect others to use — divergence is the signal this phase is designed to surface.

---

### `<accord-clarify>` — Initiator → involved specialists only

Sent when GROUND produced terms whose variants fall in the near-match band `[SIM_CLARIFY, SIM_MERGE)` = `[0.55, 0.72)`. Only the agents whose definitions produced the near-match are addressed.

```xml
<accord-clarify state="a1b2c3d4" check="e5f6a7b8">
  <context>task description and context</context>
  <ambiguous-pairs>
    <pair term="ambiguous-term">
      <variant agent="agent-a">agent a's definition</variant>
      <variant agent="agent-b">agent b's definition</variant>
    </pair>
  </ambiguous-pairs>
</accord-clarify>
```

#### `<accord-clarify-reply>` — Specialist → Initiator

```xml
<accord-clarify-reply state="a1b2c3d4" check="1b2c3d4e">
  <units>
    <unit term="ambiguous-term">extended definition that distinguishes your usage from the other agent's — include a concrete example of when/how you apply this meaning</unit>
  </units>
</accord-clarify-reply>
```

Provide a `<unit>` element for every term in `<ambiguous-pairs>`. This is additional grounding data, not a vote or argument. After re-running the merge, a term whose richer definitions now agree flips to `agreed`; one that still diverges stays `flagged` with per-agent variants.

---

### `<accord-verify>` — Initiator → all specialists

Establishes knowledge ownership and acceptance criteria. Sections are derived automatically from FRAME atoms by type.

```xml
<accord-verify state="a1b2c3d4" check="e5f6a7b8">
  <context>task description and context</context>
  <required-knowledge>
    <atom index="N">required-knowledge atom text from the Problem Frame</atom>
  </required-knowledge>
  <objectives>
    <atom index="N">objective atom text from the Problem Frame</atom>
  </objectives>
</accord-verify>
```

`<required-knowledge>` lists all FRAME atoms of type `required-knowledge`; `<objectives>` lists all FRAME atoms of type `objective`. Each `index` is the atom's position in the full Problem Frame. Either section may be absent when the frame contains no atoms of that type.

#### `<accord-verify-reply>` — Specialist → Initiator

```xml
<accord-verify-reply state="a1b2c3d4" check="1b2c3d4e">
  <holds>
    <item index="N"/>
  </holds>
  <checks>
    <check index="N">acceptance criterion in 15 words or fewer</check>
  </checks>
</accord-verify-reply>
```

- `<holds>`: one self-closing `<item index="N"/>` per `required-knowledge` atom this specialist can supply. Omit items outside this specialist's domain — omission is the gap signal that tells the initiator nobody holds that knowledge.
- `<checks>`: one `<check index="N">` per `objective` atom this specialist can verify, with a criterion of 15 words or fewer. Omit objectives outside this domain.

---

### `<accord-contract>` — Initiator → all specialists (DISTRIBUTE phase)

Distributes the locked Intent Contract to all specialists before the action tool is called. The element content is the full `LOCKED_INTENT_CONTRACT` JSON.

```xml
<accord-contract state="a1b2c3d4" check="e5f6a7b8">{"status": "INTENT-LOCKED", ...}</accord-contract>
```

Specialists read the contract to find their acceptance checks (`verifiable_objective.checks` where `assigned_to` equals their agent ID), note any gaps in `verifiable_objective.uncovered`, and check for relevant unit conversions in `glossary`.

#### `<accord-contract-ack/>` — Specialist → Initiator

```xml
<accord-contract-ack state="a1b2c3d4" check="1b2c3d4e"/>
```

---

## Merge Operators

The four building phases each apply a deterministic merge operator. The initiator never computes a merge manually; all merges run through `accord_initiator.py`.

### CONVENE — Roster union

Agent cards are merged by identity; the first card seen for each identity is kept. Duplicate exclusive roles are recorded as `flagged_items` on the resulting roster.

### FRAME — Atom clustering

Atoms are clustered by cosine similarity (MiniLM-L6-v2 when available; difflib ratio otherwise) using threshold **0.72**. Each cluster produces one atom in the merged frame; `support` records the number of distinct agents whose atoms fell into that cluster. An atom with `support == 1` is marked `flagged_singleton` — it is private knowledge now propagated, not a defect.

Coverage is reported per round using the Good-Turing missing-mass estimator and the Chao1 species estimator. FRAME runs up to 3 rounds and stops early when a round produces no new atoms, so these figures are informational.

### GROUND/CLARIFY — Glossary build

For each key term, definitions from all specialists are clustered by cosine similarity:

- **One cluster** (all definitions within distance **0.72**): term is `agreed`; the first definition is canonical.
- **Multiple clusters**: term is `flagged`; per-agent variants are recorded.
- **Cross-cluster pair in `[0.55, 0.72)`**: term is additionally `ambiguous`; a CLARIFY round is triggered for the involved agents only.

CLARIFY re-grounds only the named terms; every other glossary entry is unchanged. A term whose richer definitions now agree after CLARIFY flips to `agreed`.

### VERIFY — Set-cover assignment

**Knowledge ownership** is determined by greedy set-cover over FRAME atoms of type `required-knowledge`. The agent ID `verifier` is excluded from ownership. Up to `MAX_UNCOVERED_HOLDINGS` (1) gaps are tolerated; additional gaps are reported in `verifiable_objective.uncovered`.

**Acceptance check assignment** is determined by grouping all `<check index="N">` elements by the `objective` atom they reference. Each check is assigned to the agent that proposed it (`assigned_to`). Objectives not covered by any proposed check appear in `verifiable_objective.uncovered`.

---

## Intent Contract Structure

The Intent Contract is assembled automatically at the end of VERIFY and distributed to all specialists during DISTRIBUTE. It has exactly six keys.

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
| `uncovered_atom: <text>` | A `required-knowledge` atom is held by no agent |

A non-empty `flagged_items` list does not block DISTRIBUTE. The contract is distributed and the action tool is called regardless; flagged items are reported inside the action call with a lower `confidence_level`.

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

There is no failure termination before the contract is assembled. Missing replies are marked with `mark-missing`; the phase still closes when all slots are filled (either a reply or a `MISSING` marker).

---

## Guarantees

**Convergence.** Merge operations only add to the shared model; they never retract. The model grows monotonically over a finite space and reaches a fixed point. The fixed point is the collective attainable model: requirements held by no agent are reported as gaps rather than inferred.

**Benefit reporting.** The protocol reports from its own counters without an external observability layer: the increment each agent gained over its starting view, the proportion of the model covered, and the defects surfaced. These are recorded at the phase barrier rather than reaching execution unrecorded.

**Bounded cost.** Coverage exhibits diminishing returns. Group multicast keeps the cost of a phase linear in the number of agents rather than quadratic. FRAME runs at most 3 rounds and stops early when no new atoms are contributed, bounding runtime.

---

## Invariants

1. **Phases 0–3 are never skipped**, even when the task appears unambiguous. Phase 4 (DISTRIBUTE) is automatic: once VERIFY completes the contract is distributed to all specialists before the action tool is called.
2. **No negotiation at any phase.** Specialists contribute; the initiator merges. Specialists never see each other's Phase 0–3 replies before they submit their own.
3. **Value conflicts are retained, not resolved.** Flagged items are reported inside the contract; they do not pause or end the protocol.
4. **The contract is fixed once distributed.** The protocol does not reopen after `<accord-contract>` is sent.
5. **No data tools before the contract is distributed.** Specialists do not call data tools during CONVENE, FRAME, GROUND, CLARIFY, or VERIFY phases.
6. **Never compute a merge manually.** All merges run through `accord_initiator.py` via `record-reply`; the script output is the canonical merged artifact.
7. **Never pass a manually assembled contract to specialists.** The contract is distributed by the DISTRIBUTE phase after `accord_initiator.py` assembles it.
8. **If `accord_initiator.py` exits non-zero, stop and report the error.** Do not invent a subcommand, retry with a different argument shape, or silently fall back.
9. **The protocol ends when all specialists have acknowledged `<accord-contract>`.** The initiator calls the action tool after all acknowledgements, even when `flagged_items` is non-empty; a written summary is not a substitute.
10. **Pass each specialist's reply verbatim to `record-reply`.** A reply that was summarized or rewritten will produce a wrong `check` value and be refused.

---

## Conformance Requirements

An implementation is conformant if it satisfies all MUST requirements below.

### Initiator

1. The initiator MUST run `$ACCORD init` once per session before any delegation; pass the returned state path to all subsequent commands via `--state`.
2. The initiator MUST send `<accord-convene>`, `<accord-frame>` (up to 3 rounds), `<accord-ground>` (when key terms configured), and `<accord-verify>` to every specialist, in that order, without skipping any phase.
3. The initiator MUST pass each specialist reply verbatim to `$ACCORD record-reply <agent>`, or mark it missing with `$ACCORD mark-missing <agent>`; never summarize or rewrite a reply before recording it.
4. The initiator MUST NOT call any data tools or action tools before all specialists have acknowledged `<accord-contract>`.
5. The initiator MUST call the action tool after all contract acknowledgements are recorded, even when `flagged_items` is non-empty.

### Specialist

1. The specialist MUST return XML matching the handler schema for each phase message, with the correct `state` and `check` attributes; no preamble, no tools.
2. The specialist MUST NOT use data tools during the CONVENE, FRAME, GROUND, CLARIFY, and VERIFY phases.
3. The specialist MUST report its actual capabilities, units, and holdings — not the ones it believes the initiator wants to see.
4. The specialist MUST complete each acceptance check assigned to it in `verifiable_objective.checks`, using canonical units from the locked Glossary.
