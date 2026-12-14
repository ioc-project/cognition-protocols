---
icon: material/transit-connection-variant
---

# CONCORD — A2A Transport Binding

<p class="eyebrow">Running CONCORD over the Agent-to-Agent protocol</p>

This document specifies how to run CONCORD over the [Agent-to-Agent (A2A) protocol](https://a2a-protocol.org).
It covers how a CONCORD-capable agent declares its capability in an AgentCard, how CONCORD XML messages
are carried in A2A task turns, and how the multi-turn CONCORD session maps onto A2A task lifecycle.

Protocol semantics — the run, the decision engine, liveness, and the XML message schemas — are unchanged
and defined in the [CONCORD Specification](specification.md).

CONCORD is fully distributed: there is no coordinator, and every participant decides for itself from the
messages it has received. The binding keeps it that way. A2A only carries the messages; **relaying is a
property of the transport, never of the protocol.**

---

## Media type

All CONCORD messages carried over A2A use the media type:

```
application/vnd.ioc-project.concord+xml
```

A Part carrying a CONCORD message uses the `text` field (or `raw` for binary-safe transport) with
`mediaType` set to this value. The content is exactly one CONCORD document, verbatim, as defined in the
[CONCORD Specification](specification.md) — no wrapper, no reformatting.

```json
{
  "text": "<concord-score version=\"0.3.0\" from=\"cost\" run_id=\"RUNID\" uuid=\"9e2b7c40-1d85-4a36-8f0c-5b3a2d1e6f47\" check=\"3a4b5c6d\">\n  <score candidate_id=\"seed-security\">\n    <raw>41.0</raw>\n    <reasoning>…</reasoning>\n  </score>\n</concord-score>",
  "mediaType": "application/vnd.ioc-project.concord+xml"
}
```

A message is sent as the text it was produced as. The `check` attribute is computed over that text, so the
document MUST NOT be parsed and written again anywhere between its author and its receiver, the A2A
server, the channel and the hub included. A `<concord-resend>` is one document too: it carries the stored
original inside it and is sent as one Part.

---

## AgentCard skill declaration

An agent that implements the **CONCORD participant** role MUST advertise the following skill in its
AgentCard at `/.well-known/agent-card.json`:

```json
{
  "id": "concord-participant",
  "name": "CONCORD Participant",
  "description": "Takes part in CONCORD runs as a participant. Accepts a concord-init that lists it, then scores, repairs and confirms from the messages of the other agents on the run's network.",
  "tags": ["concord", "negotiation", "consensus"],
  "inputModes": ["application/vnd.ioc-project.concord+xml"],
  "outputModes": ["application/vnd.ioc-project.concord+xml"]
}
```

An agent that only ever opens runs and never negotiates need not advertise this skill, but it MUST still
be reachable on the run's network, because the initiator receives the result and the errors of the run.

### Complete AgentCard example

```json
{
  "name": "Security Specialist",
  "description": "Security-domain specialist agent; participates in CONCORD runs.",
  "url": "https://example.com/agents/security",
  "version": "1.0.0",
  "defaultInputModes": ["text/plain"],
  "defaultOutputModes": ["text/plain"],
  "skills": [
    {
      "id": "concord-participant",
      "name": "CONCORD Participant",
      "description": "Takes part in CONCORD runs as a participant. Accepts a concord-init that lists it, then scores, repairs and confirms from the messages of the other agents on the run's network.",
      "tags": ["concord", "negotiation", "consensus"],
      "inputModes": ["application/vnd.ioc-project.concord+xml"],
      "outputModes": ["application/vnd.ioc-project.concord+xml"]
    }
  ]
}
```

### Agent identity

The `from`, `to` and `agent` attributes and `<participants>` carry the agent's CONCORD id: 1 to 64
characters, each a letter, a digit, `_` or `-`. The id is not an A2A identifier. How a deployment maps a
CONCORD id to an A2A agent (an endpoint, or a member of a channel) is configuration; the receiver of a
message always takes the sender from `from`, never from the A2A envelope.

---

## What CONCORD asks of the network

The specification asks the network for one thing: every message an agent sends reaches every other agent
of the run, and no message travels in a loop. Everything is a broadcast. No message is ever addressed to
one agent, even when it names one (`to` on an error is read by every agent).

Consequently:

- Nothing requests a score, a repair or a commit. After `<concord-init>` the only traffic is the
  participants' own messages and the control messages `<concord-error>`, `<concord-resend>` and
  `<concord-cancel>`.
- A message needs no acknowledgement. An agent that receives a message and owes nothing sends nothing.
- Liveness is CONCORD's own: timers, `<concord-error reason="missing">`, `<concord-resend>` and
  `<concord-cancel>`. The binding adds no timer and no retry of its own.
- An agent hears its own messages on a broadcast channel and ignores them. A channel MAY suppress the
  echo, but an agent MUST NOT depend on it.

This binding builds that network from A2A in two ways. Group communication is the basic topology. A star
with an A2A hub is for the cases where no shared channel exists.

---

## Topologies

### Group communication (basic)

The agents of a run share a broadcast channel — for example an
[A2A collaborative task](https://github.com/a2aproject/experimental-ext-collaborative-task/blob/main/spec/v1/a2a-collaborative-task.md).
This is the *broadcast channel* of the specification: every agent sends to the channel and reads from it,
and nothing relays. No CONCORD participant does anything for the transport.

- Each agent posts every CONCORD message to the channel as one Part with the CONCORD media type, and the
  channel delivers it to every other member.
- The initiator posts `<concord-init>` to the channel. A participant that is listed in it and is in no
  other active run accepts it.
- The channel infrastructure may rewrite A2A `contextId` and `taskId` per recipient. Neither carries
  meaning for CONCORD.
- A channel member that is not listed in `<participants>` ignores the messages of the run, as the
  specification says of any agent outside the list.

A *full mesh* — every agent has an A2A link to every other and sends each message on all its links —
is the same network without a shared channel. It needs no further rule: the sender posts each message to
every peer, and the receiver's duplicate rules (a `uuid` is accepted at most once) cover the rest.

### Star (special cases)

Use a star when the agents cannot share a channel: they sit behind separate A2A endpoints and only one
agent, the **hub**, can reach all of them. The hub is the *centre* of the specification and the others are
*spokes*. The hub is an A2A client of each spoke; the A2A roles do not change the CONCORD roles. The hub
may itself be the initiator, a participant, both, or neither.

The hub holds one A2A task per spoke:

- **Hub to spoke.** The hub sends a CONCORD message with `SendMessage` on the spoke's task.
- **Spoke to hub.** The spoke sends each CONCORD message as the status `message` of its task. A message
  that answers a request MAY be the response to that `SendMessage` (a Task whose `status.message` holds
  it); every other message, and every message sent when the hub used streaming, is a `TaskStatusUpdate`
  on an open stream. A spoke may send zero, one or several messages at any time, not only in answer to
  a message it has just received, so the hub keeps a stream open to each spoke (`SendStreamingMessage`,
  or `SubscribeToTask` on an existing task). The hub MUST accept both forms.
- **Passing on.** The hub passes the messages of the runs it knows on to every spoke except the one a
  message came from, and sends its own messages to every spoke. Passing on is mechanical:
    - The hub sends the Part unchanged, text for text.
    - It reads only the name and the `run_id` of the outermost element, and for a `<concord-resend>` the
      name of the element inside. It does not validate or interpret anything else.
    - It knows a run once it has passed on that run's `<concord-init>`, bare or inside a
      `<concord-resend>`. It passes on a message of a run it does not know nowhere.
    - It passes on a message even when it drops it as a duplicate, ignores it, or has ended the run, since
      the spokes behind it still need it. It keeps the run ids for as long as it keeps the state of the
      run, so that errors and re-sends after the end still reach the spokes.
    - It passes messages on as fast as it can, since the agents behind it have timers running.
- **Transport status.** A `TaskStatusUpdate` from a spoke that carries no CONCORD Part is a transport
  status, not a CONCORD message. The hub MUST NOT pass it on and MUST NOT treat it as an answer to
  anything. A spoke that owes a message and sends only prose is silent as far as CONCORD is concerned, and
  its timers decide what happens.

The hub is the only relay and cannot create a loop. When it stops, the spokes are cut off from each other
and each ends its run on its own timers.

!!! note "The hub relays; it does not coordinate"
    A hub that is not a participant takes no part in the decision. A hub that is a participant runs the
    same engine as every other agent, and it does two separate things with each message: it passes it on,
    and it processes it. The hub never decides for a spoke.

---

## Session model

A CONCORD run maps onto A2A as **multi-turn exchanges within a task**, not a new task per message.

### Task and context reuse

An agent may already have an active A2A task for the work that triggered the run. In that case:

- Messages of the run SHOULD be carried as additional turns on that task, by setting `taskId` (and
  `contextId` if known).
- An agent MUST NOT create a new task when an active task for the same work already exists.

When no task exists, one is created with the first message (omitting `taskId`) and the server assigns a
`taskId` and `contextId`. Whoever creates a task MUST record both and reuse them for the rest of the run.
In group communication the shared task is the channel. In a star the hub does this once per spoke.

!!! note "contextId is server-assigned"
    `contextId` is assigned by an A2A server, not chosen by the initiator. The CONCORD `run_id` (carried
    in the root of every message) is a separate, transport-independent identifier and is NOT used as the
    A2A `contextId`. It is the authoritative run identifier.

### One run at a time

CONCORD allows an agent in at most one active run. An A2A task is not a run: successive runs MAY use the
same task, one after another. A second `<concord-init>` for a listed agent that is in an active run is
refused by the agent with `<concord-error what="init" reason="busy">`; the transport does nothing about it.

---

## Message flow

A run is the init, one init reply per participant, scores, repairs as needed, and the reporter's result.
The sequence below is a three-agent run (alice initiates and does not negotiate; cost and security
negotiate; cost is first in `<participants>` and therefore the reporter) in **group communication**,
through one repair round. Security is the bottleneck here; the actual bottleneck is determined by each
participant's own engine.

```mermaid
sequenceDiagram
    participant A as alice (initiator)
    participant CH as Shared channel
    participant C as cost
    participant S as security

    Note over A,S: INIT
    A->>CH: concord-init
    CH-->>C: concord-init
    CH-->>S: concord-init
    C->>CH: concord-init-reply (anchors, seed-cost, own score)
    S->>CH: concord-init-reply (anchors, seed-security, own score)
    CH-->>A: init replies
    CH-->>C: security's init-reply
    CH-->>S: cost's init-reply

    Note over A,S: SCORE - once every init reply is in
    C->>CH: concord-score (seed-security)
    S->>CH: concord-score (seed-cost)

    Note over A,S: REPAIR - the bottleneck self-identifies
    S->>CH: concord-repair (r1-security, own score)
    C->>CH: concord-score (r1-security)

    Note over A,S: COMPLETE and CONFIRM
    C->>CH: concord-result (the reporter)
    CH-->>A: concord-result
    CH-->>S: concord-result
```

The same run in a **star**, with a hub that is neither initiator nor participant, differs only in the
links: each message goes to the hub on its sender's task, and the hub sends it on to the other spokes.

```mermaid
sequenceDiagram
    participant A as alice (initiator, spoke)
    participant H as Hub (centre)
    participant C as cost (spoke)
    participant S as security (spoke)

    A->>H: concord-init
    H->>C: SendMessage(taskId=C-task, concord-init)
    H->>S: SendMessage(taskId=S-task, concord-init)
    C-->>H: TaskStatusUpdate(INPUT_REQUIRED, concord-init-reply)
    H->>A: SendMessage(taskId=A-task, cost's init-reply)
    H->>S: SendMessage(taskId=S-task, cost's init-reply)
    S-->>H: TaskStatusUpdate(INPUT_REQUIRED, concord-init-reply)
    H->>A: SendMessage(taskId=A-task, security's init-reply)
    H->>C: SendMessage(taskId=C-task, security's init-reply)
    Note over H: and so on for every message, never back to its sender
```

### Message summary

| Message | Sent by | When |
|---|---|---|
| `<concord-init>` | The initiator | To open the run. Again, inside a `<concord-resend>`, when init replies are missing |
| `<concord-init-reply>` | Each participant | After accepting the init: anchors, seed candidate and own score |
| `<concord-score>` | Each participant | Once every init reply is in (scores of the seeds of the others), then for each repair |
| `<concord-repair>` | The bottleneck of a round | When the incumbent is below the threshold and the budget allows |
| `<concord-result>` | The reporter, the first participant | When it has computed its outcome |
| `<concord-error>` | Any agent | To ask for a missing or damaged message, to refuse an init as `busy`, or to report a `mismatch` |
| `<concord-resend>` | The author of a stored message | To send a stored original again |
| `<concord-cancel>` | Any agent | When the run is aborted, once, then passed on by each agent that learns of it |

All of them are sent as one Part with the CONCORD media type on whichever topology is in use.

---

## Conformance

The following requirements apply to any implementation of this binding.

### Every agent

- MUST send each CONCORD message as exactly one Part carrying
  `mediaType: "application/vnd.ioc-project.concord+xml"`, whose `text` (or `raw`) is the document
  verbatim as defined in the [CONCORD Specification](specification.md). The XML MUST NOT be paraphrased,
  reformatted or reconstructed by hand, because the integrity check is computed on its text.
- MUST ignore its own messages when the transport echoes them.
- MUST treat a Part that does not hold a CONCORD document, or any text that is not CONCORD, as not a
  CONCORD message, and ignore it.
- MUST NOT rely on the transport for delivery or ordering beyond what the topology gives. Lost,
  duplicated and delayed messages are handled by the CONCORD rules (uuid, `check`, errors, re-sends,
  timers).
- MUST use the CONCORD `run_id`, not the A2A `contextId`, to identify a run.

### Participants

- **MUST NOT transition an A2A task to a terminal state (`COMPLETED`, `FAILED`, `CANCELED`) while a
  CONCORD run is active on it.** A run is active for an agent from the moment it accepts a
  `<concord-init>` until it has reached its outcome (`SUCCESS`, `BEST_EFFORT` or `ABORTED`) and, unless it
  is the reporter, holds the result of the reporter. An aborted or cancelled run ends at once.
- MAY transition the task to any appropriate state once its run has ended; this binding does not mandate
  `COMPLETED`.
- MUST advertise the `concord-participant` skill in its AgentCard.
- When it is a spoke of a star: MUST send every CONCORD message as the status `message` of its task, as
  the response to a `SendMessage` or as a `TaskStatusUpdate`, and MUST NOT send one with a terminal
  state while its run is active.

### The initiator

- MUST be reachable on the run's network for the whole run, even when it is not a participant, since it
  receives the result and the errors of the run and sends `<concord-init>` again when init replies are
  missing.
- A run is complete for the initiator when it has reached its outcome as the CONCORD rules define it.
  It reports that result and stops sending messages.

### The hub *(star only)*

- MUST pass on messages as described under [Star](#star-special-cases): unchanged, to every spoke
  except the one a message came from, for the runs it knows.
- MUST NOT pass on a `TaskStatusUpdate` that contains no CONCORD Part.
- MUST hold one A2A task per spoke, reuse an existing task when one is active for the same work, and
  record the server-assigned `taskId` and `contextId`.
- MUST register the spokes that are connected as names it can send through, and does so again after a
  restart, since a link is live: the spokes are not part of any run state.
- MUST NOT decide for a spoke or alter any field of a message, even when it is itself a participant.

---

## Related

- [Specification](specification.md) — formal CONCORD protocol definition, including the transport rules
- [Configuration](configuration.md) — satisfaction threshold and round budget
- [ACCORD A2A binding](../accord/a2a-binding.md) — the binding for the intent-alignment protocol that precedes CONCORD
- [Tutorial: AgentBridge](../../tutorials/agentbridge/index.md) — running CONCORD over A2A via AgentBridge and SLIM
