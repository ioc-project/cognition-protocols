# Cognition Protocols

Cognition Protocols occupy the agent cognitive layer, **L9**, above the L8 agent transports.

L8 standardises message envelopes, performatives and interaction patterns, but does not define
a verifiable shared meaning for the content those messages carry, nor primitives for coordination
and consensus across a population of agents.

Cognition Protocols are open, measurable specifications that fill that gap — each one satisfies
three requirements by construction: the exchange **converges** provably, emits a **certified
record** of what was achieved, and runs within a **cost bound** declared at the start.

The current protocols are:

- **ACCORD** — addresses *absence of shared intent*: misaligned terms, incompatible task models,
  and outputs produced without an agreed verification step. Establishes who is participating,
  what the problem is, what the terms mean, and how correctness is checked — before work begins.
- **CONCORD** — addresses *unreconciled disagreement*: divergent-but-correct specialist outputs
  that converge on an action without consensus. Reconciles differing positions into a certified
  decision.

## Quick Start

### Claude Code

Register this repository as a plugin marketplace and install the protocols:

```bash
claude plugin marketplace add ioc-project/cognition-protocols
claude plugin install concord@cognition-protocols
claude plugin install accord@cognition-protocols
```

Each protocol plugin contains two skills — an initiator and a receiver. The right skill
activates automatically based on which messages the agent receives.

### Other harnesses

Download skill zips from the
[GitHub releases page](https://github.com/ioc-project/cognition-protocols/releases),
unzip, and copy each skill folder into the harness's skills directory:

| Harness | User-wide | Project only |
|---|---|---|
| Claude Code | `~/.claude/skills/` | `.claude/skills/` |
| Codex CLI | `~/.codex/skills/` | `.agents/skills/` |
| Other agentskills-compatible | see harness docs | same |

## Documentation

Full documentation — protocol specifications, getting started guides, tutorials, evaluation
results, and demos — is at
[ioc-project.github.io/cognition-protocols](https://ioc-project.github.io/cognition-protocols/).

## License

Licensed under the Apache License 2.0 — see [LICENSE](LICENSE.txt) for the full text.
