---
icon: material/graph-outline
---

# CONCORD — Network topologies

<p class="eyebrow">The skills work the same whichever way the agents reach each other</p>

CONCORD asks the network for one thing: every message an agent sends reaches every other agent
of the run, and no message travels in a loop (see
[Transport](https://github.com/ioc-project/cognition-protocols/blob/main/protocols/concord/spec/CONCORD-SPEC.md#transport) in the specification). The skills make the same
assumption, so `concord-initiator` and `concord-receiver` are the same in every topology, and
every command prints a `NEXT:` line that says what to do.

Only one case needs something from the person who sets the run up: the **star**.

| Topology | Links | Who relays | What you provide |
|---|---|---|---|
| **Broadcast channel** | Every agent sends to the channel and reads from it | Nothing | The channel |
| **Full mesh** | A link between every pair of agents | Nothing | The links |
| **Star** | Every agent (a *spoke*) has a link to one central agent (the *centre*) | The centre | The links; on a spoke, hand every `SEND to:` block once to the centre; on the centre, `--relay` and `forward` |

## Direct: broadcast channel or full mesh

Nothing relays. The initiator and the receivers run their scripts as the skills say, and send
each `SEND to:` block to the agents it names. You only provide the transport that delivers it.

## Star

A spoke sends each message to the centre only, and the centre sends it on to every other
spoke. The skills on a spoke are unchanged, but its transport hands every `SEND to:` block once
to the centre, whatever agents the block names. The centre can be the initiator, a participant,
both or neither, and it:

1. Passes `--relay <spokes>` on **every** call of the initiator script. If it is the initiator,
   it opens the run this way, and every participant other than itself must be a spoke, or
   `start` refuses. A centre that did not start the run does not run `start`.
2. For each message from a spoke, runs `forward --from <spoke>`, delivers what it prints
   (`FORWARD to:`) to the other spokes exactly as printed, and then passes the message to
   `receive` (the receiver script's if it takes part, the initiator script's if it only started
   the run; nothing if it did neither).
3. Sends its own messages (`SEND to:`) to every spoke.

```bash
# the centre `lead`, spokes `security` and `cost`
uvx --from ioc-concord ioc-concord-initiator --me lead --relay security,cost start \
  --participants security,cost --context "..." --x-reject "..." --x-ideal "..." --format "..."

# a message arrives from `security`: pass it on to `cost`, then record it
uvx --from ioc-concord ioc-concord-initiator --me lead --relay security,cost forward --from security <<'EOF'
<the message, exactly as received>
EOF
uvx --from ioc-concord ioc-concord-initiator --me lead --relay security,cost receive <<'EOF'
<the same message>
EOF
```

If the centre also takes part in the decision, it lists itself first in `--participants`.
`start` then hands it over to the receiver script, and it keeps the initiator script only for
`forward`: the last command becomes `ioc-concord-receiver --me lead receive`.

Passing on is mechanical: the centre never changes a message, and it passes it on even when it
drops it as a duplicate or its own run has ended, because the spokes still need it. A centre
that does not forward leaves the spokes without each other's messages, and the run ends on the
timers.

!!! warning "The centre is a single point of failure"
    When the centre stops, the agents are cut off from each other and each ends its run on its
    own timers. It should pass messages on as fast as it can, since the agents behind it have
    timers running.

## Limits

The protocol sets no limit on the size of a message, but one the network cannot carry is never
delivered and the run ends on the timers. At most 256 KiB should pass on any common network.
Several runs can share a network: an agent ignores the messages of a run it does not know.

See also [Getting Started](../../getting-started.md) for how to give agents the skills, and
the [A2A binding](a2a-binding.md) for how each shape maps onto A2A.
