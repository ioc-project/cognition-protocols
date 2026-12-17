# Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
# SPDX-License-Identifier: Apache-2.0

"""Reconstruct a CONCORD session from a MCE session's tool spans.

The initiator script is driven through `init`, `handle` (the replies of the agents on stdin) and `mark-missing`. The
session is rebuilt by replaying those calls through the ioc-concord engine, the code the script itself runs, so the
pool, the ratings, the incumbent, the repair rounds and the outcome are the ones the run had.
"""

from __future__ import annotations

import re
import shlex
import xml.etree.ElementTree as ET
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any
from xml.sax.saxutils import unescape

from ioc_concord.engine import add_anchor, add_candidate, add_ratings, advance, parse_reply_doc
from ioc_concord.errors import ConcordError
from ioc_concord.schema import parse_schema
from ioc_concord.state import new_run_state
from ioc_concord.wire import DEFAULT_PARAMS
from ioc_concord.xmlutil import AGENT_DOC_RE, escape_bare_chars

from .spans import ordered, tool_arguments, tool_name, tool_output

INITIATOR_SCRIPTS = ("concord_initiator.py",)
STEPS = ("init", "anchors", "seeds", "scores", "repairs", "completed")
# The cost bucket each phase opens.
PHASE_OF = {"Anchor": "anchors", "Seed": "seeds", "Score": "scores", "Repair": "repair", "Complete": "after_commit"}

_STATE = re.compile(r"concord-state-([0-9a-f]+)\.json")
# What the initiator prints when the run is over: ``RUN COMPLETE: outcome X.`` or ``Phase: Complete — X``.
_COMPLETE = re.compile(r"^(?:RUN COMPLETE: outcome |Phase: Complete\s*[—–-]\s*)(SUCCESS|BEST_EFFORT)\b", re.M)
_WINNER = re.compile(r"^Winning candidate (\S+) ", re.M)
_FROM = re.compile(r"^--- from: *(\S+) *$", re.M)
FALLBACK_SCHEMA = {"type": "string", "description": "an option"}


def clean(text: str | None) -> str:
    return re.sub(r"\s+", " ", unescape(text or "", {"&quot;": '"', "&apos;": "'"})).strip()


def option(args: list[str], *names: str) -> str | None:
    for name in names:
        if name in args and args.index(name) + 1 < len(args):
            return args[args.index(name) + 1]
    return None


@dataclass
class Call:
    """One call of the initiator script, accepted or not."""

    args: list[str]
    stdin: str
    exit: int | None
    stdout: str
    stderr: str
    start: float
    end: float

    @property
    def command(self) -> str:
        """`init`, `handle`, `mark-missing`, ... : the first argument that is not a global option (`--state <path>`)."""
        a, i = self.args, 0
        while i < len(a) and a[i] in ("--state", "--format"):
            i += 2
        return a[i] if i < len(a) else ""


@dataclass
class Candidate:
    proposer: str
    text: str
    rationale: str


@dataclass
class Score:
    raw: float
    reasoning: str


@dataclass
class Session:
    agents: list[str]
    budget: str | None
    tau: float | None  # --satisfaction-threshold
    schema: str  # the candidate schema as the agents read it, for the judge to read option numbers
    phase: str | None = None  # Anchor, Seed, Score, Repair or Complete
    outcome: str | None = None  # SUCCESS (the commit) or BEST_EFFORT
    winner: str | None = None
    candidates: dict[str, Candidate] = field(default_factory=dict)
    anchors: dict[str, tuple[float, float]] = field(default_factory=dict)  # agent -> (raw_reject, raw_ideal)
    scores: dict[tuple[str, str], Score] = field(default_factory=dict)  # (agent, candidate id) -> score
    anchored: set[str] = field(default_factory=set)
    seeded: set[str] = field(default_factory=set)
    scored: dict[str, set[str]] = field(default_factory=dict)  # agent -> candidate ids it scored
    missing: set[tuple[str, str]] = field(default_factory=set)  # (agent, candidate id) marked MISSING
    pool: list[str] = field(default_factory=list)  # candidate ids of the run
    repair_answered: int = 0
    repair_causes: list[str] = field(default_factory=list)  # per repair round: 'scores' or 'mark-missing'
    marks: list[tuple[float, str]] = field(default_factory=list)  # (time, cost bucket) from `init` on

    @property
    def reached_end(self) -> bool:
        return self.phase == "Complete"

    @property
    def repair_requested(self) -> int:
        return len(self.repair_causes)

    @property
    def signature(self) -> tuple:
        """Identifies what a judge would be shown, for caching."""
        return (self.winner, self.tau, tuple(sorted((k, v.raw, v.reasoning) for k, v in self.scores.items())))

    # ---- scores ---------------------------------------------------------

    def norm_score(self, agent: str, raw: float) -> float:
        """The raw score on the agent's own anchor scale, 0 (reject) to 1 (ideal)."""
        reject, ideal = self.anchors.get(agent, (0, 100))
        return max(0.0, min(1.0, (raw - reject) / (ideal - reject))) if ideal != reject else 0.5

    # ---- compliance -----------------------------------------------------

    @property
    def used_cells(self) -> tuple[int, int]:
        """(scored cells, expected cells) of the score matrix: every agent on every candidate of the pool, none MISSING."""
        scored = sum(
            1
            for agent in self.agents
            for cid in self.pool
            if cid in self.scored.get(agent, set()) and (agent, cid) not in self.missing
        )
        return scored, len(self.pool) * len(self.agents)

    @property
    def used_all_candidates(self) -> bool:
        scored, expected = self.used_cells
        return bool(self.pool) and bool(self.agents) and scored == expected

    @property
    def steps(self) -> dict[str, bool]:
        agents = set(self.agents)
        return {
            "init": True,
            "anchors": bool(agents) and agents <= self.anchored,
            "seeds": bool(agents) and agents <= self.seeded,
            "scores": self.used_all_candidates,
            "repairs": self.repair_requested == self.repair_answered and self.phase != "Repair",
            "completed": self.reached_end,
        }


def initiator_calls(
    tool_spans: list[dict[str, Any]] | None, agent_spans: list[dict[str, Any]] | None = None
) -> list[Call]:
    """The initiator script's calls, in execution order.

    A harness with a ``run_skill_script`` tool hands the script's argv, stdin and output over as such. Claude Code,
    Codex and Muse run it from a shell instead: those calls are rebuilt from the commands (see ``shell_calls``).
    """
    calls = []
    for span in ordered(tool_spans):
        if tool_name(span) != "run_skill_script":
            continue
        args = tool_arguments(span)
        if not isinstance(args, dict) or args.get("script") not in INITIATOR_SCRIPTS:
            continue
        out = tool_output(span)
        out = out if isinstance(out, dict) else {}
        argv = args.get("args")
        start = float(span.get("startTime") or 0.0)
        calls.append(
            Call(
                args=[str(a) for a in argv] if isinstance(argv, list) else [],
                stdin=str(args.get("stdin") or ""),
                exit=out.get("exit_code"),
                stdout=str(out.get("stdout") or ""),
                stderr=str(out.get("stderr") or ""),
                start=start,
                end=float(span.get("endTime") or start),
            )
        )
    calls += shell_calls(tool_spans, agent_spans)
    return sorted(calls, key=lambda c: c.start)


# ---- initiator run from a shell ------------------------------------------

_SHELL_TOOLS = frozenset({"Bash", "bash", "shell", "exec", "exec_command"})
# Codex's tool spans are not linked to its agent span: its shell tools stand for the codex agent.
_CODEX_TOOLS = frozenset({"exec", "exec_command"})
_REPLY = re.compile(r"<concord-(anchor|candidate|score)-reply\b.*?</concord-\1-reply>", re.S)
_INIT = re.compile(r"concord_initiator\.py\s+(?:--state\s+\S+\s+)?init\b")
# `concord_receiver.py forge score ...`, or the script held in a shell variable (`python3 $F forge score ...`): the
# command runs the script, it does not just mention it (`rg "forge score" SKILL.md`).
_FORGE = re.compile(r"""(?:concord_receiver\.py|\$\{?\w+\}?)["']?[,\s\]]*["']?forge\b["',\s]*(?:anchor|seed|score|repair)\b""")
_RESPONSE = re.compile(r"Response from '([\w.-]+)'[^\n]*\n")  # `agentbridge delegate` prints the reply under this line
_RECORD = re.compile(r"record-reply\s+([\w.-]+)")
_MARK = re.compile(r"mark-missing\s+([\w.-]+)\s+([\w.-]+)")


def _strings(value: Any) -> list[str]:
    if isinstance(value, str):
        return [value]
    if isinstance(value, dict):
        return [t for v in value.values() for t in _strings(v)]
    if isinstance(value, list):
        return [t for v in value for t in _strings(v)]
    return []


def _text_of(value: Any) -> str:
    return "\n".join(_strings(value))


def _agent_label(name: str) -> str:
    """``jack-muse (muse-code)`` -> ``jack-muse``."""
    return re.sub(r"\s*\(.*\)\s*$", "", name or "").strip()


def _argv(text: str, at: int) -> list[str]:
    """The arguments of the command that starts at ``text[at:]``: up to its line's end or its first shell operator."""
    line = text[at:].replace("\\\n", " ").split("\n", 1)[0]
    lexer = shlex.shlex(line, posix=True, punctuation_chars=True)
    lexer.whitespace_split = True
    argv: list[str] = []
    try:
        for token in lexer:
            if token and all(ch in "();<>|&" for ch in token):
                break
            argv.append(token)
    except ValueError:
        pass
    return argv


def _argv_all(text: str, at: int) -> list[str]:
    """Like ``_argv`` but over lines: a quoted argument may span several (it stops at the first shell operator)."""
    lexer = shlex.shlex(text[at:].replace("\\\n", " "), posix=True, punctuation_chars=True)
    lexer.whitespace_split = True
    argv: list[str] = []
    try:
        for token in lexer:
            if token and all(ch in "();<>|&" for ch in token):
                break
            argv.append(token)
    except ValueError:
        pass
    return argv


def _num(value: str | None) -> str:
    try:
        return str(float(value))  # type: ignore[arg-type]
    except (TypeError, ValueError):
        return str(value or "")


def forged_from_command(text: str) -> list[str]:
    """The replies ``concord_receiver.py forge <anchor|seed|repair|score> ...`` prints, rebuilt from its arguments.

    ``forge`` only formats what it is given, so the arguments are the reply. This is for the calls whose output the
    agent sent to a file and showed only the head of; a ``@file`` argument is not in the trace and gives no reply.
    """
    from xml.sax.saxutils import escape

    replies = []
    for match in re.finditer(r"\bforge\s+(anchor|seed|repair|score)\b", text):
        kind, argv = match.group(1), _argv_all(text, match.end())
        if any(a.startswith("@") for a in argv):
            continue
        if kind == "anchor":
            low, high = option(argv, "--raw-reject"), option(argv, "--raw-ideal")
            if low is not None and high is not None:
                replies.append(
                    f"<concord-anchor-reply><raw_reject>{_num(low)}</raw_reject><raw_ideal>{_num(high)}</raw_ideal></concord-anchor-reply>"
                )
        elif kind in ("seed", "repair"):
            candidate = option(argv, "--candidate")
            if candidate is not None:
                replies.append(
                    "<concord-candidate-reply>"
                    f"<candidate>{escape(candidate)}</candidate><rationale>{escape(option(argv, '--rationale') or '')}</rationale>"
                    "</concord-candidate-reply>"
                )
        else:
            scores, current = [], None
            for i, token in enumerate(argv):
                if token == "--candidate-id" and i + 1 < len(argv):
                    current = {"id": argv[i + 1]}
                    scores.append(current)
                elif current is not None and token == "--raw" and i + 1 < len(argv):
                    current["raw"] = argv[i + 1]
                elif current is not None and token == "--reasoning" and i + 1 < len(argv):
                    current["reasoning"] = argv[i + 1]
            if scores:
                body = "".join(
                    f'<score candidate_id="{escape(sc["id"], {chr(34): "&quot;"})}"><raw>{_num(sc.get("raw"))}</raw>'
                    f"<reasoning>{escape(sc.get('reasoning', ''))}</reasoning></score>"
                    for sc in scores
                )
                replies.append(f"<concord-score-reply>{body}</concord-score-reply>")
    return replies


def shell_calls(tool_spans: list[dict[str, Any]] | None, agent_spans: list[dict[str, Any]] | None = None) -> list[Call]:
    """The initiator's calls as a shell ran them: ``init ...``, ``... record-reply <agent>`` and ``mark-missing``.

    The reply an agent recorded is not on the initiator's stdin in the trace (a wrapper read it from a file), but the
    agent produced it with ``concord_receiver.py forge ...``, and that output is in the agent's own tool span. Each
    ``record-reply <agent>`` therefore takes the latest reply that agent forged before it. A reply the script rejected
    is then replayed too, and the engine rejects it again.
    """
    spans = ordered(tool_spans)
    owner = {str(s.get("spanId")): str(s.get("agentName") or "") for s in agent_spans or [] if s.get("spanId")}
    codex = [_agent_label(n) for n in owner.values() if n.endswith("(codex)")]

    def agent_of(span: dict[str, Any]) -> str:
        name = owner.get(str(span.get("parentSpanId")))
        if name:
            return _agent_label(name)
        if tool_name(span).rsplit(".", 1)[-1] in _CODEX_TOOLS and len(set(codex)) == 1:
            return codex[0]
        return ""

    forged: dict[str, list[list[Any]]] = defaultdict(list)  # agent -> [[time, xml, taken]]

    def keep(agent: str, xml: str, when: float) -> None:
        key = re.sub(r"\s+", "", xml)
        if agent and all(re.sub(r"\s+", "", f[1]) != key for f in forged[agent]):
            forged[agent].append([when, xml, False, sum(len(v) for v in forged.values())])

    for span in spans:
        arguments = _text_of(tool_arguments(span))
        output = _text_of(tool_output(span))
        start = float(span.get("startTime") or 0.0)
        if "concord_receiver" in arguments and _FORGE.search(arguments) and "--help" not in arguments:
            # the agent's own forged reply, in its own tool span
            # (what follows a ``Response from`` line is another agent's reply, handled below)
            shown = [m.group(0) for m in _REPLY.finditer(_RESPONSE.split(output)[0])]
            for xml in shown or forged_from_command(arguments):
                keep(agent_of(span), xml, start)
        if "Response from '" in output:
            # a specialist's reply as the orchestrator received it: the header names the agent
            parts = _RESPONSE.split(output)
            for agent, body in zip(parts[1::2], parts[2::2]):
                for match in _REPLY.finditer(body):
                    keep(agent, match.group(0), float(span.get("endTime") or start))

    calls: list[Call] = []
    for span in spans:
        if tool_name(span).rsplit(".", 1)[-1] not in _SHELL_TOOLS:
            continue
        text = _text_of(tool_arguments(span))
        if "concord_initiator" not in text:
            continue
        start = float(span.get("startTime") or 0.0)
        end = float(span.get("endTime") or start)
        out = _text_of(tool_output(span))
        init = _INIT.search(text)
        if init:
            calls.append(Call(_argv(text, init.start() + len("concord_initiator.py")), "", 0 if "State:" in out else None, out, "", start, end))
            continue
        steps: list[Call] = []
        for match in _RECORD.finditer(text):
            agent = match.group(1)
            # an agent forges several attempts: the one recorded is the last it produced before the call (a command
            # records first, then asks the next agents: what it receives is for the next call)
            ready = [f for f in forged.get(agent, []) if not f[2] and f[0] <= start]
            reply = max(ready, key=lambda f: (f[0], f[3]), default=None)
            if reply is None:
                continue
            reply[2] = True
            steps.append(Call(["handle"], f"--- from: {agent}\n{reply[1]}\n", 0, "", "", start, end))
        for match in _MARK.finditer(text):
            steps.append(Call(["mark-missing", match.group(1), match.group(2)], "", 0, "", "", start, end))
        if not steps and _COMPLETE.search(out):
            steps = [Call(["status"], "", 0, "", "", start, end)]  # the run ended on a reply we could not recover
        if steps:
            steps[-1].stdout = out  # what the last call of the command printed
            calls += steps
    return calls


# ---- replay -------------------------------------------------------------


def _text(value: str | None) -> str:
    """An `init` text argument. A `@file` was read by the script; its text is not in the trace, so the file is read when
    it is still there and the name is kept otherwise (only the schema matters to the metrics)."""
    value = value or ""
    if value.startswith("@"):
        try:
            return Path(value[1:]).read_text().rstrip("\n")
        except OSError:
            return value
    return value


def _number(value: str | None, default: float) -> float:
    try:
        return float(value) if value is not None else default
    except ValueError:
        return default


class _Replay:
    """The engine state of a run, advanced call by call the way the initiator script advanced it."""

    def __init__(self, st: dict[str, Any], budget: str | None, tau: float | None) -> None:
        self.st = st
        self.budget = budget
        self.tau = tau
        self.deferred: list[tuple[str, list]] = []  # ratings that arrived before the candidate they rate
        self.repair_causes: list[str] = []
        self.marks: list[tuple[float, str]] = []
        self.phase = self._phase()

    def _phase(self) -> str:
        st = self.st
        if st["outcome"]:
            return "Complete"
        if st["pending"]:
            return "Repair"
        if any(a not in st["anchors"] for a in st["agents"]):
            return "Anchor"
        seeded = {c["proposer"] for c in st["pool"] if c["round"] == 0}
        if any(a not in seeded for a in st["agents"]):
            return "Seed"
        return "Score"

    def _rate(self, agent: str, ratings: list) -> None:
        known = {c["id"] for c in self.st["pool"]}
        now = [r for r in ratings if r[0] in known]
        if now:
            add_ratings(self.st, agent, now)
        later = [r for r in ratings if r[0] not in known]
        if later:
            self.deferred.append((agent, later))

    def _replay_deferred(self) -> None:
        todo, self.deferred = self.deferred, []
        for agent, ratings in todo:
            self._rate(agent, ratings)

    def _apply(self, agent: str, doc: tuple) -> None:
        st = self.st
        kind, payload = doc
        if kind == "anchor":
            if agent not in st["anchors"]:
                add_anchor(st, agent, *payload)
        elif kind == "candidate":
            text, rationale, cid = payload
            add_candidate(st, agent, text, rationale, cid)
        else:
            self._rate(agent, payload)

    def handle(self, call: Call) -> None:
        st = self.st
        blocks = _FROM.split(call.stdin)
        items = [(None, blocks[0])] + [(blocks[i], blocks[i + 1]) for i in range(1, len(blocks) - 1, 2)]
        for sender, body in items:
            for m in AGENT_DOC_RE.finditer(body):
                try:
                    root = ET.fromstring(escape_bare_chars(m.group(0)))
                except ET.ParseError:
                    continue
                agent = root.get("agent") or sender
                if agent not in st["agents"]:
                    continue
                if root.get("state") and root.get("state") != st.get("state_id"):
                    continue  # a reply of another run
                doc = parse_reply_doc(root)
                if doc is None:
                    continue
                try:
                    self._apply(agent, doc)
                except ConcordError:
                    continue
                self._replay_deferred()
        self._advance(call, cause="scores")

    def mark_missing(self, call: Call) -> None:
        st = self.st
        k = call.args.index("mark-missing")
        if len(call.args) <= k + 2:
            return
        agent, cid = call.args[k + 1], call.args[k + 2]
        if agent in st["agents"] and any(c["id"] == cid for c in st["pool"]) and cid not in st["raw"].get(agent, {}):
            st["raw"].setdefault(agent, {})[cid] = "MISSING"
            self._advance(call, cause="mark-missing")

    def _advance(self, call: Call, cause: str) -> None:
        rounds = self.st["t"]
        advance(self.st)
        if self.st["t"] > rounds:
            self.repair_causes.append(cause)
        self.phase = self._phase()
        if not self.marks or self.marks[-1][1] != PHASE_OF[self.phase]:
            self.marks.append((call.end, PHASE_OF[self.phase]))

    def session(self) -> Session:
        st = self.st
        s = Session(
            agents=list(st["agents"]),
            budget=self.budget,
            tau=self.tau,
            schema=clean(st["schema"])[:700],
            phase=self.phase,
            outcome=st["outcome"],
            winner=st["x_star"] if st["outcome"] else None,
            pool=[c["id"] for c in st["pool"]],
            repair_answered=sum(1 for c in st["pool"] if c["round"] > 0),
            repair_causes=list(self.repair_causes),
            marks=list(self.marks),
        )
        for c in st["pool"]:
            s.candidates[c["id"]] = Candidate(c["proposer"], clean(c["candidate"]), clean(c["rationale"]))
        for agent, a in st["anchors"].items():
            s.anchors[agent] = (a["raw_reject"], a["raw_ideal"])
            s.anchored.add(agent)
        for c in st["pool"]:
            if c["round"] == 0:
                s.seeded.add(c["proposer"])
        for agent, rated in st["raw"].items():
            for cid, raw in rated.items():
                if raw == "MISSING":
                    s.missing.add((agent, cid))
                    continue
                s.scored.setdefault(agent, set()).add(cid)
                s.scores[(agent, cid)] = Score(raw, clean(st.get("score_reasoning", {}).get(agent, {}).get(cid)))
        return s


def _start(call: Call) -> _Replay | None:
    a = call.args
    agents = [x.strip() for x in (option(a, "--agents") or "").split(",") if x.strip()]
    tau = _number(option(a, "--satisfaction-threshold"), DEFAULT_PARAMS["satisfaction_threshold"])
    eps = _number(option(a, "--eps"), DEFAULT_PARAMS["eps"])
    budget = int(_number(option(a, "-B", "--B", "--budget"), DEFAULT_PARAMS["B"]))
    state_id = _STATE.search(call.stdout)
    brief = (_text(option(a, "--context")), _text(option(a, "--x-reject")), _text(option(a, "--x-ideal")))
    schema = _text(option(a, "--schema"))
    st = None
    # The schema only helps the judge read the options: one that cannot be read (a `@file` that is gone) is replaced.
    for spec in (lambda: parse_schema(schema, "--schema"), lambda: FALLBACK_SCHEMA):
        try:
            st = new_run_state(agents, *brief, spec(), tau, eps, budget, state_id=state_id.group(1) if state_id else None)
            break
        except ConcordError:
            continue
    if st is None:
        return None
    replay = _Replay(st, str(budget), tau)
    replay.marks.append((call.start, "anchors"))  # the cost of the protocol starts at init
    return replay


def parse(calls: list[Call]) -> Session | None:
    """The last CONCORD session of the calls, or None when ``init`` never succeeded."""
    run: _Replay | None = None
    end: tuple[str | None, str | None] = (None, None)  # what RUN COMPLETE printed: the outcome and the winner
    for c in calls:
        if c.command == "init" and c.exit == 0:
            run, end = _start(c), (None, None)  # a new session: the previous one is forgotten
        elif run is None or c.exit != 0:
            continue
        elif c.command == "handle":
            run.handle(c)
        elif c.command == "mark-missing":
            run.mark_missing(c)
        text = c.stdout + "\n" + c.stderr
        if run is not None and (done := _COMPLETE.search(text)):
            winner = _WINNER.search(text)
            end = (done.group(1), winner.group(1) if winner else None)
    if run is None:
        return None
    s = run.session()
    if not s.reached_end and end[0]:  # the script says it finished though the replay did not: believe the script
        s.phase, s.outcome, s.winner = "Complete", end[0], end[1]
    return s


_CACHE: dict[tuple, Session | None] = {}


def session_for(context: dict[str, Any]) -> Session | None:
    """The CONCORD session of a MCE session context, parsed once however many metrics ask for it."""
    spans = context.get("tool_calls") or context.get("tool_spans") or []
    key = (
        str(context.get("session_id") or ""),
        tuple((str(s.get("id") or ""), s.get("startTime"), len(str(s.get("toolOutput") or ""))) for s in spans),
    )
    if key not in _CACHE:
        if len(_CACHE) >= 16:
            _CACHE.pop(next(iter(_CACHE)))
        _CACHE[key] = parse(initiator_calls(spans, context.get("agent_calls") or context.get("agent_spans")))
    return _CACHE[key]
