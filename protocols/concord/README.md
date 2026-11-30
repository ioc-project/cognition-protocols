# CONCORD

Skills (`skills/`) and metrics (`mce-metrics/`) for the CONCORD protocol.

## Network and transport

The skills do not depend on the network between the agents: a broadcast channel, a full mesh or a star all work with the same two
skills. In a star the centre runs the initiator command with `--relay a,b,...` and passes each message through `forward`. See
[Network and transport](../../docs/protocols/concord/index.md#network-and-transport) for an example of each, and
[Transport](spec/CONCORD-SPEC.md#transport) in the specification.

## Shared code

The protocol's code lives in the Rust crate [`ioc-concord-rs`](../../packages/ioc-concord-rs), which has an API for other languages
(feature `uniffi`). The Python package [`ioc-concord`](../../packages/ioc-concord-python) is built on it, and carries the commands the
skills run: `uvx --from ioc-concord ioc-concord-initiator ...` and `uvx --from ioc-concord ioc-concord-receiver ...`. A skill is its `SKILL.md` and nothing else: it needs `uv`
and nothing installed beforehand.

`just test-concord` runs the tests of the crate (`packages/ioc-concord-rs/tests/cli.rs` tests each command), of the Python package
(`packages/ioc-concord-python/tests`) and of the commands of its wheel against the transcripts in [`tests/`](tests).

[`tests/`](tests) holds the transcripts recorded with the Python skill scripts that came before the command, and their tests: they are the
specification of the command, which must print what the scripts printed. `just test-transcripts` runs them with the command of the wheel,
and the crate replays the transcripts through its own function (`packages/ioc-concord-rs/tests/transcripts.rs`).
