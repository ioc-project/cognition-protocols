---
icon: material/transit-connection-variant
---

# ACCORD — A2A Transport Binding

<p class="eyebrow">Running ACCORD over the Agent-to-Agent protocol</p>

This document specifies how to run ACCORD over the [Agent-to-Agent (A2A) protocol](https://a2a-protocol.org).
It covers how an ACCORD-capable agent declares its capability in an AgentCard, how ACCORD phase
messages and replies are carried in A2A, and how an ACCORD session is correlated across A2A tasks.

The page uses the A2A 1.0 vocabulary (`SendMessage`, Part `mediaType`, the AgentCard at
`/.well-known/agent-card.json`).

Protocol semantics — the five phases, the merge rules, the Intent Contract — are unchanged and
defined in the [ACCORD overview](index.md). The message formats are those of the
[`ioc-accord`](https://github.com/ioc-project/cognition-protocols/tree/main/packages/ioc-accord-rs) library and are
shown below. The [`accord-receiver`](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/accord/skills/accord-receiver/SKILL.md)
skill is one way to implement the specialist side, and the [`ioc_accord::guidance`](https://github.com/ioc-project/cognition-protocols/blob/main/packages/ioc-accord-rs/src/guidance.rs) module of the library is another: it
writes the handler of each request and the reply format it asks for, with no skill installed. A specialist conforms to this
binding without either.

!!! note "Phase numbering"
    This page numbers the phases as the [overview](index.md) does: CONVENE 1, FRAME 2, GROUND 3,
    VERIFY 4, LOCK 5. The receiver skill and the library number them from 0 (CONVENE 0, FRAME 1,
    GROUND 2, CLARIFY 2b, VERIFY 3) and treat execution as the step after LOCK. Where this page says
    "CONVENE to VERIFY" it means the phases that exchange delivery headers.

---

## Roles

| ACCORD role | Who | A2A role |
|---|---|---|
| **Initiator** | The orchestrator that runs the merges (`ioc-accord`) | A2A client |
| **Specialist** | An agent that contributes its card, atoms, groundings and holdings | A2A server |

---

## Media type

All ACCORD messages carried over A2A use the media type:

```
application/vnd.ioc-project.accord
```

A Part carrying an ACCORD message uses the `text` field (or `raw` for binary-safe transport) with
`mediaType` set to this value. The content is **verbatim ACCORD text** — no wrapper, no
reformatting. Two shapes exist:

**Phase request** (initiator → specialist): the delivery header, a blank line, and the request body.

```json
{
  "text": "<accord-delivery state=\"a1b2c3d4\" check=\"9f2c71ab\"></accord-delivery>\n\nGROUND_REQUEST\n\nActivate your `accord-receiver` skill and follow its GROUND_REQUEST handler.\n\nKEY_TERMS: [\"error_rate\", \"latency\"]",
  "mediaType": "application/vnd.ioc-project.accord"
}
```

**Phase reply** (specialist → initiator): the delivery header echoed verbatim, a blank line, and
the JSON object the phase handler specifies.

```json
{
  "text": "<accord-delivery state=\"a1b2c3d4\" check=\"9f2c71ab\"></accord-delivery>\n\n{\"agent\": \"telemetry\", \"units\": {\"error_rate\": \"fraction 0-1\", \"latency\": \"ms\"}}",
  "mediaType": "application/vnd.ioc-project.accord"
}
```

The `EXECUTION_REQUEST` and its reply carry no delivery header, and the execution reply is free
text that starts with a `LOCK_STATUS:` line, not a JSON object (see [Execution](#execution)).

The request body wording (for example the sentence that names the `accord-receiver` skill) is produced
by the initiator's implementation. This binding fixes the delivery header and the replies, not that
wording.

### Delivery header and check

The header binds a reply to the request it answers:

- `state` is the ACCORD session id (the `state_id` of the initiator's state).
- `check` is the first 8 hex digits of the SHA-256 of the request body with all whitespace
  removed. The initiator computes it; the specialist does not.

The specialist MUST echo the header unchanged as the first line of its reply. The initiator
rejects a reply whose check is absent or wrong (see [Refusals](#refusals)).

!!! note "The ACCORD `state` is not the A2A `contextId`"
    `contextId` and `taskId` are assigned by the specialist's A2A server. The ACCORD `state` id
    is a separate, transport-independent identifier and is NOT used as the A2A `contextId`. The
    initiator correlates the session across turns with the `contextId` (see [Session model](#session-model)).

---

## AgentCard skill declaration

An agent that implements the **ACCORD specialist** role MUST advertise the following skill in its
AgentCard at `/.well-known/agent-card.json`:

```json
{
  "id": "accord-specialist",
  "name": "ACCORD Specialist",
  "description": "Accepts ACCORD intent-alignment requests as a specialist. Handles CONVENE, FRAME, GROUND, CLARIFY, VERIFY and EXECUTION requests, returning the contribution each phase specifies.",
  "tags": ["accord", "intent-alignment", "shared-model"],
  "inputModes": ["application/vnd.ioc-project.accord"],
  "outputModes": ["application/vnd.ioc-project.accord"]
}
```

An agent that acts only as an initiator need not advertise this skill.

### Complete AgentCard example

```json
{
  "name": "Telemetry Specialist",
  "description": "Observability specialist; contributes to ACCORD intent alignment.",
  "url": "https://example.com/agents/telemetry",
  "version": "1.0.0",
  "defaultInputModes": ["text/plain"],
  "defaultOutputModes": ["text/plain"],
  "skills": [
    {
      "id": "accord-specialist",
      "name": "ACCORD Specialist",
      "description": "Accepts ACCORD intent-alignment requests as a specialist. Handles CONVENE, FRAME, GROUND, CLARIFY, VERIFY and EXECUTION requests, returning the contribution each phase specifies.",
      "tags": ["accord", "intent-alignment", "shared-model"],
      "inputModes": ["application/vnd.ioc-project.accord"],
      "outputModes": ["application/vnd.ioc-project.accord"]
    }
  ]
}
```

---

## Session model

The A2A **`contextId`** is the session key: the initiator keeps one `contextId` per specialist for the
whole ACCORD session, and every request of the session carries it. Tasks within a context are a
server choice, and the binding accepts both behaviours:

- **Continue the task.** The specialist leaves the task in `INPUT_REQUIRED` after each reply. The
  initiator sends the next request as another turn on that task (`taskId` and `contextId`).
- **One task per turn.** The specialist completes the task with each reply. A terminal task cannot take
  another message, so the initiator sends the next request with the `contextId` only, and the server
  starts a new task in the same context.

The initiator MUST handle both: before each request it reads the state of the specialist's last task and
sets `taskId` only when that task is not terminal. The specialist chooses its mode and MUST NOT require
the initiator to reuse a `taskId`.

### Reply carrier

The reply is the A2A message of the task status. It reaches the initiator in one of two forms, and the
initiator MUST accept both:

- **Request/response.** The reply is the response to `SendMessage`: a Task whose `status.message`
  holds the ACCORD reply.
- **Streaming.** The reply is a `TaskStatusUpdate` whose `status.message` holds it, when the initiator
  used `SendStreamingMessage` or `SubscribeToTask`.

The specialist replies in the form that matches the request. In both forms the reply is exactly one
Part with the ACCORD media type (the execution reply included).

### Context reuse

The initiator may already have a context and an active task with a specialist — for example, the work
that triggered the ACCORD session. In that case it SHOULD use that `contextId`, and it SHOULD continue
the task when it is not terminal. When no context exists, the first `SendMessage` omits `contextId` and
`taskId`; the server assigns both, and the initiator MUST record the `contextId` per specialist and
send it on every later request, the `EXECUTION_REQUEST` included.

---

## Transport

This binding covers **point-to-point** transport. The initiator holds a separate A2A context per
specialist and sends each its request as a `SendMessage`. Within a phase the initiator sends one request
per specialist and waits for an accepted reply from every specialist before it merges and issues the next
phase. Most requests are identical for all specialists; the FRAME request of the second round differs
per specialist (it carries `YOUR_PREVIOUS_ATOMS`). The initiator attributes a reply to a specialist by
the task or context it came from, and not by the `agent` field inside the JSON, which the specialist
writes itself.

Specialists never receive each other's replies: ACCORD has no relay. Agents do not see each other's
CONVENE to VERIFY replies before they submit their own, so that a specialist's contribution is not
shaped by another's. A reply travels from the specialist to the initiator only.

Group communication over a shared channel is outside the scope of this binding.

---

## Message flow

The sequence covers a two-specialist session (telemetry + ops), from CONVENE through LOCK and
execution. A reply is shown as one arrow; it is the response to `SendMessage` or a `TaskStatusUpdate`,
as described under [Reply carrier](#reply-carrier). CLARIFY is conditional: it is issued only when
GROUND leaves definitions of a term in the near-match band.

```mermaid
sequenceDiagram
    participant I as Initiator
    participant T as Telemetry agent
    participant O as Ops agent

    Note over I,O: 1 CONVENE (roster)
    I->>T: SendMessage(parts=[delivery + CONVENE_REQUEST]) (server assigns T-ctx)
    I->>O: SendMessage(parts=[delivery + CONVENE_REQUEST]) (server assigns O-ctx)
    T-->>I: reply(message.parts=[delivery + agent card])
    O-->>I: reply(message.parts=[delivery + agent card])
    Note over I: merge roster

    Note over I,O: 2 FRAME (two rounds)
    loop round 1, then round 2 (YOUR_PREVIOUS_ATOMS per specialist)
        I->>T: SendMessage(contextId=T-ctx, parts=[delivery + FRAME_REQUEST])
        I->>O: SendMessage(contextId=O-ctx, parts=[delivery + FRAME_REQUEST])
        T-->>I: reply(message.parts=[delivery + atoms])
        O-->>I: reply(message.parts=[delivery + atoms])
        Note over I: cluster atoms, compute support and coverage
    end

    Note over I,O: 3 GROUND (terminology)
    I->>T: SendMessage(contextId=T-ctx, parts=[delivery + GROUND_REQUEST])
    I->>O: SendMessage(contextId=O-ctx, parts=[delivery + GROUND_REQUEST])
    T-->>I: reply(message.parts=[delivery + units])
    O-->>I: reply(message.parts=[delivery + units])
    Note over I: link / split terms

    opt Ambiguous term
        I->>T: SendMessage(contextId=T-ctx, parts=[delivery + CLARIFY_REQUEST])
        I->>O: SendMessage(contextId=O-ctx, parts=[delivery + CLARIFY_REQUEST])
        T-->>I: reply(message.parts=[delivery + extended definition])
        O-->>I: reply(message.parts=[delivery + extended definition])
        Note over I: merge the glossary again
    end

    Note over I,O: 4 VERIFY (holdings and acceptance checks)
    I->>T: SendMessage(contextId=T-ctx, parts=[delivery + VERIFY_REQUEST])
    I->>O: SendMessage(contextId=O-ctx, parts=[delivery + VERIFY_REQUEST])
    T-->>I: reply(message.parts=[delivery + holds, checks])
    O-->>I: reply(message.parts=[delivery + holds, checks])

    Note over I: 5 LOCK - emit Intent Contract (INTENT-LOCKED)

    Note over I,O: Execution
    I->>T: SendMessage(contextId=T-ctx, parts=[EXECUTION_REQUEST + contract + assignment])
    I->>O: SendMessage(contextId=O-ctx, parts=[EXECUTION_REQUEST + contract + assignment])
    T-->>I: reply(message.parts=[LOCK_STATUS: RECEIVED + result])
    O-->>I: reply(message.parts=[LOCK_STATUS: RECEIVED + result])
```

### Phase-by-phase mapping

| ACCORD phase | Request (`SendMessage`) | Reply (one Part) | Task state after the reply |
|---|---|---|---|
| 1 CONVENE | `CONVENE_REQUEST` with `TASK`, `SPECIALISTS` | Agent card: `agent`, `roles`, `capabilities`, `access_scopes`, `holdings_summary` | `INPUT_REQUIRED` or terminal |
| 2 FRAME | `FRAME_REQUEST` with `TASK`, `CURRENT_FRAME`, and in the second round `YOUR_PREVIOUS_ATOMS` | `agent`, `atoms` (at most 6, each `text` + `type`) | `INPUT_REQUIRED` or terminal |
| 3 GROUND | `GROUND_REQUEST` with `KEY_TERMS` | `agent`, `units` (one entry per key term) | `INPUT_REQUIRED` or terminal |
| 3b CLARIFY *(conditional)* | `CLARIFY_REQUEST` with `AMBIGUOUS_PAIR`, `DEFINITIONS_SO_FAR` | `agent`, `term`, `extended_definition`, `distinguishing_context` | `INPUT_REQUIRED` or terminal |
| 4 VERIFY | `VERIFY_REQUEST` with `REQUIRED_KNOWLEDGE`, `OBJECTIVE_CLAUSES`, `PROBLEM_FRAME` | `agent`, `holds` (at most 3), `checks` (at most 2) | `INPUT_REQUIRED` or terminal |
| 5 LOCK | *none — computed by the initiator* | — | — |
| Execution | `EXECUTION_REQUEST` with `LOCKED_INTENT_CONTRACT`, `ASSIGNMENT` | `LOCK_STATUS` line, then the work result | any |

The initiator advances to the next phase only when every specialist has given an accepted reply to the current one.
LOCK needs no message: when the VERIFY merge completes, the initiator emits the Intent Contract
(`INTENT-LOCKED`). Items still flagged or missing an owner are recorded in the contract as gaps.

### Execution

After LOCK the initiator sends each specialist an `EXECUTION_REQUEST` carrying the locked Intent
Contract as canonical JSON and the specialist's assignment. The contract is the same for every
specialist; the assignment is the one the initiator gives that specialist. The request carries no
`<accord-delivery>` header, so the specialist replies without one. The
reply MUST begin with `LOCK_STATUS: RECEIVED` (or `LOCK_STATUS: MISSING` when no contract was
delivered), followed by a blank line and the work result. A designated cross-checker ends its
reply with a `VERIFICATION:` line as defined by the receiver skill.

This is real task work and is the one place where specialists may use data tools; they MUST NOT
use them from CONVENE to VERIFY.

---

## Task lifecycle

This binding does not constrain the A2A task state of a specialist. A specialist MAY leave a task in
`INPUT_REQUIRED` or complete it with each reply; the initiator copes with both through the `contextId`
(see [Session model](#session-model)).

- The specialist's conversation for the session is identified by the `contextId`. The requests are
  self-contained (each carries the frame, terms or contract it needs), so a specialist that keeps no
  history across tasks of a context still answers correctly.
- After the `EXECUTION_REQUEST` the session is over for the specialist.
- The [overview](index.md) describes scoped updates during execution. The `ioc-accord` library
  does not implement them, so this binding defines no message for them.

---

## Refusals

The initiator checks every reply from CONVENE to VERIFY before it records it. A refused reply is not
recorded, and the specialist is asked again with the same request in the same context (the message
is unchanged, so its check is unchanged). A refusal does not end the session.

| Reply | Outcome |
|---|---|
| Delivery header with the right `check` | Recorded |
| Delivery header with a **wrong** `check` | Refused every time. The text belongs to another message or was rewritten |
| **No** delivery header | Refused the first time. On the second attempt it is recorded anyway, with an `unverified_reply` defect against that specialist and phase, so that a specialist that never echoes the line cannot stall the session |
| Not a JSON object, or a JSON object without the keys the phase needs (for example no `atoms` list in FRAME) | Refused every time |
| Empty reply | Recorded: the specialist has answered, and contributes nothing |

Prose around the JSON object and a Markdown fence are tolerated; the object is read from the first
`{` to the last `}`.

The initiator MUST NOT treat a task status message that contains no
`application/vnd.ioc-project.accord` Part as an ACCORD reply. It asks again as for a reply without
a header: `Session::handle(agent, "")` of the library does exactly that (refused the first time, recorded with an
`unverified_reply` defect on the second).

### Liveness

The library has no timers and no retry limit: a specialist that never sends an acceptable reply
leaves the phase open. This binding does not add one. An initiator SHOULD apply its own timeout
and policy for a specialist that stays silent or keeps sending refused replies, and what it does
(wait, drop the specialist from the session, abandon it) is outside this binding.

---

## Conformance

### Initiator

- MUST send each ACCORD message as a `SendMessage` with exactly one Part carrying
  `mediaType: "application/vnd.ioc-project.accord"`.
- MUST send each phase request verbatim as produced by the ACCORD implementation: the delivery
  header, a blank line and the body. It MUST NOT paraphrase, summarize or reformat it.
- MUST record the server-assigned `contextId` from the first response and supply it on every later
  request to that specialist in the session.
- MUST set `taskId` only when the specialist's last task is not terminal, and otherwise send the
  `contextId` alone.
- SHOULD continue an existing non-terminal task for the same work, and use its `contextId`.
- MUST accept the reply in both carriers: the response to `SendMessage`, and a `TaskStatusUpdate`.
- MUST wait for an accepted reply from every specialist before it issues the next phase.
- MUST attribute each reply to a specialist by its task or context, not by the `agent` field of the
  reply.
- MUST verify the delivery check on each phase reply and ask again on a refusal as specified above.
- MUST NOT relay one specialist's reply to another specialist from CONVENE to VERIFY.
- A session is complete when the initiator's ACCORD state is `INTENT-LOCKED` and every
  `EXECUTION_REQUEST` has been answered. The initiator reports the Intent Contract and the benefit
  counters, and stops sending messages.

### Specialist

- MUST advertise the `accord-specialist` skill in its AgentCard as specified above.
- MUST respond to each request with one Part with
  `mediaType: "application/vnd.ioc-project.accord"`, in the carrier that matches the request
  (the response to `SendMessage`, or a `TaskStatusUpdate` when streaming).
- MUST NOT require the initiator to reuse a `taskId`.
- MUST echo the `<accord-delivery>` header verbatim as the first line of every phase reply, then a
  blank line, then only the JSON object its handler specifies. It MUST NOT alter the `check`, and
  MUST NOT add a header to a reply when the request had none.
- MUST NOT use data tools from CONVENE to VERIFY.
- MUST report what it actually holds: its real capabilities, local units and knowledge. It MUST NOT
  adopt another agent's role or unit to appear aligned.
- MUST begin the reply to an `EXECUTION_REQUEST` with a `LOCK_STATUS:` line. That reply is free text,
  not a JSON object.

### Both roles

- The `text` (or `raw`) content of every `application/vnd.ioc-project.accord` Part MUST be the
  verbatim ACCORD text. It MUST NOT be reconstructed by hand.

---

## Related

- [ACCORD](index.md) — protocol overview, phases and guarantees
- [CONCORD A2A binding](../concord/a2a-binding.md) — the binding for the decision protocol that ACCORD hands off to
- [`accord-receiver` skill](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/accord/skills/accord-receiver/SKILL.md) — a reference implementation of the specialist handlers and reply schemas
- [`ioc_accord::guidance`](https://github.com/ioc-project/cognition-protocols/blob/main/packages/ioc-accord-rs/src/guidance.rs) — the same handlers and reply formats as library functions (`render_task`), for a host that has no skill installed
- [`ioc-accord`](https://github.com/ioc-project/cognition-protocols/tree/main/packages/ioc-accord-rs) — the initiator library and command
