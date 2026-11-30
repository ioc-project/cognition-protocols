---
icon: material/transit-connection-variant
---

# CONCORD — A2A Transport Binding

<p class="eyebrow">Running CONCORD over the Agent-to-Agent protocol</p>

This document specifies how to run CONCORD over the [Agent-to-Agent (A2A) protocol](https://a2a-protocol.org).
It covers how a CONCORD-capable agent declares its capability in an AgentCard, how CONCORD XML messages
are carried in A2A messages, and how a CONCORD run maps onto the A2A task lifecycle.

Protocol semantics — the phases, the scoring model, termination, timeouts and the XML message
schemas — are unchanged and defined in the [CONCORD Specification](specification.md). This
binding adds no protocol semantics.

CONCORD asks the network for one thing: every message an agent sends reaches every other agent of
the run (see [Network and transport](index.md#network-and-transport)). A2A is point-to-point, so the binding says how
to give CONCORD that guarantee over A2A links.

---

## Media type

All CONCORD messages carried over A2A use the media type:

```
application/vnd.ioc-project.concord+xml
```

A Part carrying a CONCORD message uses the `text` field (or `raw` for binary-safe transport) with
`mediaType` set to this value. The content is verbatim CONCORD XML as defined in the
[CONCORD Specification](specification.md) — no wrapper, no reformatting. A message is carried in
exactly one Part.

```json
{
  "text": "<concord-init version=\"0.3.0\" from=\"lead\" run_id=\"RUNID\" uuid=\"1b4e28ba-2fa1-4d3c-9b0e-7a6f5e4d3c2b\" check=\"a1b2c3d4\">…</concord-init>",
  "mediaType": "application/vnd.ioc-project.concord+xml"
}
```

The integrity `check` attribute covers the document, so a message that is paraphrased,
reformatted or rebuilt by hand fails the check of a data message and is not accepted by the receiver (see
[Integrity check](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/concord/spec/CONCORD-SPEC.md#integrity-check)).

---

## AgentCard skill declaration

An agent that takes part in CONCORD runs as a **participant** MUST advertise the following skill in
its AgentCard at `/.well-known/agent.json`:

```json
{
  "id": "concord-participant",
  "name": "CONCORD Participant",
  "description": "Takes part in CONCORD runs: answers <concord-init>, scores and repairs from the messages of the run.",
  "tags": ["concord", "negotiation", "consensus"],
  "inputModes": ["application/vnd.ioc-project.concord+xml"],
  "outputModes": ["application/vnd.ioc-project.concord+xml"]
}
```

An agent that only starts runs and never takes part in the decision (an initiator that is not
listed in `<participants>`) need not advertise this skill, but it still has to be reachable by the
participants, since they send it their messages too.

### Complete AgentCard example

```json
{
  "name": "Security Specialist",
  "description": "Security-domain specialist agent; takes part in CONCORD runs.",
  "url": "https://example.com/agents/security",
  "version": "1.0.0",
  "defaultInputModes": ["text/plain"],
  "defaultOutputModes": ["text/plain"],
  "skills": [
    {
      "id": "concord-participant",
      "name": "CONCORD Participant",
      "description": "Takes part in CONCORD runs: answers <concord-init>, scores and repairs from the messages of the run.",
      "tags": ["concord", "negotiation", "consensus"],
      "inputModes": ["application/vnd.ioc-project.concord+xml"],
      "outputModes": ["application/vnd.ioc-project.concord+xml"]
    }
  ]
}
```

### Agent ids

A CONCORD agent id (the `from` attribute and the entries of `<participants>`) is 1 to 64 ASCII
letters, digits, `_` or `-`. The agent that starts a run lists the participants by these ids, so it
has to know the A2A endpoint of each one. How an id is mapped to an endpoint (an AgentCard URL, a
registry, configuration) is outside this binding.

---

## Message model

CONCORD has no request and reply pairs. Every message stands on its own and is read by every agent of the run (except a refusal of an init, which goes to the init's author only):
`<concord-init>`, `<concord-init-reply>`, `<concord-score>`, `<concord-repair>` and
`<concord-result>`, and the control messages `<concord-error>`, `<concord-resend>` and
`<concord-cancel>`. After `<concord-init>`, nothing requests a score or a repair: each agent works
out what it owes from the messages it has received.

Over A2A, an agent therefore **sends** each CONCORD message with one `SendMessage` request, with
a Part as above, and a message it **receives** is the `message` of such a request. A CONCORD
message is never carried as the response of another one: the response to a `SendMessage` is only
the receiver's A2A-level acknowledgement and carries no CONCORD content.

### Tasks

A `SendMessage` goes into a task on the receiver's A2A server, so each pair of agents has one task
per direction: the one an agent opened as a client on its peer's server.

- The sender MUST send the messages of a run as additional turns on an active task of that kind it
  already has with the peer, by setting `taskId` (and `contextId` if known), and MUST NOT create a
  new task while one exists for the same work.
- When there is none, the first `SendMessage` to the peer omits `taskId`, and the sender records the
  `taskId` and `contextId` the peer's server assigns and reuses them for the rest of the run.

!!! note "contextId is server-assigned"
    `contextId` is assigned by the receiving A2A server, not by the sender. The CONCORD `run_id`
    (carried in every message) is a separate identifier; it is NOT used as the A2A `contextId`.
    `run_id` remains the authoritative run identifier and is independent of the transport.

### Task state

A CONCORD run is open for an agent from its receipt of `<concord-init>` (for the initiator, from
sending it) until it has ended: it has an outcome and has completed the confirmation, it has aborted,
or it has sent a `<concord-cancel>`
(see [Confirmation](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/concord/spec/CONCORD-SPEC.md#confirmation) and [Timeouts and abort](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/concord/spec/CONCORD-SPEC.md#timeouts-and-abort)).

- While a run is open, an agent MUST NOT move an A2A task that carries its messages to a terminal
  state (`COMPLETED`, `FAILED`, `CANCELED`).
- An ended agent still has to answer errors from what it stored, pass a cancel on once and record a
  late mismatch error, and a centre keeps passing messages on. A task in a terminal state accepts no
  further messages, so the agent SHOULD keep the task open for as long as it keeps the state of the run.
  A peer that finds a task terminal sends its message on a new task (no `taskId`), and every agent MUST
  accept CONCORD messages on any task.

---

## Reaching every agent

Over A2A an agent that sends a message has to see that every other agent of the run gets it. The
binding supports the three shapes of the specification's
[Transport](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/concord/spec/CONCORD-SPEC.md#transport) section.

### Full mesh

Each agent holds an A2A link (a task) to every other agent of the run, and sends each of its messages
to all of them with one `SendMessage` each. Nothing relays. An agent MUST NOT send a message to
itself.

### Star

Every agent, a spoke, has an A2A link to one central agent and sends each message to it only. The
centre sends the message on to every other spoke, and its own messages to every spoke. The centre
carries the message unchanged: it passes on the same Part, exactly as received, and it passes a
message on even when it drops it as a duplicate or its own run has ended. It decides what to pass on
as the specification says: from the name and the `run_id` of the outermost element only, and only
for runs it knows.

The centre may be the initiator, a participant, both or neither. The CONCORD skills on a spoke are
unchanged, but its transport hands every message once to the centre, whatever agents the message is
addressed to.

### Group channel

When the agents share a broadcast channel, for example an
[A2A collaborative task](https://github.com/a2aproject/experimental-cpb-slimrpc/blob/main/spec/v1/a2a-collaborative-task.md),
the channel is the network. Each agent sends its message once, to the channel, and reads the
messages of the others from it.

- The channel infrastructure may rewrite the A2A session identifiers (`contextId`, `taskId`) per
  recipient. This does not matter: the `run_id` is the identifier of the run.
- Echo suppression is the channel's responsibility. An agent that hears its own message ignores it
  (see [Order of checks](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/concord/spec/CONCORD-SPEC.md#order-of-checks)).

---

## Message flow

A run of two participants, `security` and `cost`, started by `lead`, which does not take part. The
network is a **full mesh**. Security is the bottleneck of the first round in this example; the
actual bottleneck is computed by each agent from its own copy of the run state.

```mermaid
sequenceDiagram
    participant L as lead (initiator)
    participant S as security
    participant C as cost

    Note over L,C: INIT: the initiator opens the run
    L->>S: SendMessage(concord-init)
    L->>C: SendMessage(concord-init)

    Note over L,C: Every participant answers with its init reply, to every agent
    S->>L: SendMessage(concord-init-reply)
    S->>C: SendMessage(concord-init-reply)
    C->>L: SendMessage(concord-init-reply)
    C->>S: SendMessage(concord-init-reply)

    Note over L,C: SCORE: each scores the seed of the other
    S->>L: SendMessage(concord-score)
    S->>C: SendMessage(concord-score)
    C->>L: SendMessage(concord-score)
    C->>S: SendMessage(concord-score)

    Note over L,C: REPAIR: the bottleneck (security) proposes, the other scores it
    S->>L: SendMessage(concord-repair)
    S->>C: SendMessage(concord-repair)
    C->>L: SendMessage(concord-score)
    C->>S: SendMessage(concord-score)

    Note over L,C: COMPLETE: the reporter (first participant) sends the result
    S->>L: SendMessage(concord-result)
    S->>C: SendMessage(concord-result)
```

After `<concord-init>` the initiator sends only what any agent sends: its own errors, re-sends and a
cancel if one is due. It never requests a score, a repair or a commit, and there is no commit
message. The run is over for each participant when it has its outcome and has compared it with the
result of the reporter, the first participant in `<participants>`.

In a star the picture is the same, with each arrow from a spoke going to the centre, which sends it on
to the other spokes. On a group channel each agent sends once.

### Phase-by-phase mapping

| CONCORD message | Sent by | A2A operation |
|---|---|---|
| `<concord-init>` | the initiator | `SendMessage` to every participant |
| `<concord-init-reply>` | each participant | `SendMessage` to every other agent |
| `<concord-score>` | each participant | `SendMessage` to every other agent |
| `<concord-repair>` | the bottleneck only | `SendMessage` to every other agent |
| `<concord-result>` | the reporter | `SendMessage` to every other agent |
| `<concord-error>`, `<concord-resend>` | any agent, for the reasons in the specification (a message is missing, damaged or invalid, a mismatch, a refused init) | `SendMessage` to every other agent of the run; a refusal of an init for a run the sender is not in goes to the init's author only |
| `<concord-cancel>` | any agent that aborts, once | `SendMessage` to every other agent |

---

## Timers

The timers of the protocol (`timeout`, `retries`) run on each agent's own clock, and A2A adds no
timer of its own. An A2A-level acknowledgement does not end the wait for a CONCORD message: only the
CONCORD message does. A message the network cannot carry is never delivered, and the run ends on the
timers; keep each message small enough for the network (at most 256 KiB should pass on any common
network).

---

## Conformance

The following requirements apply to any implementation of this binding.

### Every agent

- MUST send each CONCORD message in exactly one Part with
  `mediaType: "application/vnd.ioc-project.concord+xml"`.
- The `text` (or `raw`) content of the Part MUST be verbatim CONCORD XML as defined in the
  [CONCORD Specification](specification.md). It MUST NOT be paraphrased, reformatted or reconstructed
  by hand.
- MUST accept a CONCORD message as the `message` of a `SendMessage` request, and pass the Part content to
  its CONCORD implementation as received.
- MUST NOT treat a message that has no `application/vnd.ioc-project.concord+xml` Part as a CONCORD
  message. Prose is not a CONCORD message.
- MUST NOT move an A2A task that carries its messages to a terminal state while the run is open
  (see [Task state](#task-state)).
- MUST reuse an active task on the peer's server for the same work (see [Tasks](#tasks)), and record the `taskId` and `contextId`
  that the peer's server assigns.
- MUST see that each message it sends reaches every other agent of the run (a refusal of an init
  for a run the sender is not in reaches the init's author), by one of the shapes above. It MUST NOT send a message to itself.

### Participant

- MUST advertise the `concord-participant` skill in its AgentCard.

### The centre of a star

- MUST pass each message on unchanged, exactly as received, to every spoke except the one it came
  from, and its own messages to every spoke.
- MUST pass on a message even when it drops it as an agent (a duplicate, a message it ignores, a run
  that has ended).
- MUST pass on a message of a run only if it has passed on or sent that run's `<concord-init>` (bare or in a
  `<concord-resend>`).

---

## Related

- [Specification](specification.md) — formal CONCORD protocol definition
- [CONCORD — Network and transport](index.md#network-and-transport) — broadcast channel, full mesh and star
- [Configuration](configuration.md) — satisfaction threshold and round budget
- [Tutorial: AgentBridge](../../tutorials/agentbridge/index.md) — running CONCORD over A2A via AgentBridge and SLIM
