#
# Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
# SPDX-License-Identifier: Apache-2.0
#
"""The modules `ioc_concord.initiator` and `ioc_concord.receiver`, the commands of the wheel: that they are wired to the library's `cli_initiator` and
`cli_receiver`. The commands themselves are tested in the
Rust crate (`tests/cli.rs`, and `tests/transcripts.rs`, which replays the transcripts of the skill scripts)."""
import os
import signal
import subprocess
import sys
import time

import pytest


def run(*args, cwd, stdin=None):
    proc = subprocess.run(
        [sys.executable, "-m", f"ioc_concord.{args[0]}", *args[1:]], input=None if stdin is None else stdin.encode("utf-8"), capture_output=True,
        cwd=cwd, timeout=60,
    )
    return proc.returncode, proc.stdout.decode("utf-8"), proc.stderr.decode("utf-8")


def the_message(out):
    """The text of the first SEND section of an output."""
    return out.split("\n--- SEND to: ", 1)[1].split("\n", 1)[1].split("\nNEXT:", 1)[0].split("\n--- ", 1)[0]


def test_a_run_opens_and_its_first_message_comes_out(tmp_path):
    code, out, err = run(
        "initiator", "--me", "ini", "start", "--participants", "cost,security", "--context", "which plan? café ✓ 中文", "--x-reject",
        "no plan", "--x-ideal", "the best plan", "--format", "a plan", cwd=tmp_path,
    )
    assert code == 0 and out.startswith("STATUS: SEND\n--- SEND to: cost, security\n<concord-init "), out + err
    assert "café ✓ 中文" in out and (tmp_path / "concord-state-ini.json").exists()
    code, out, err = run("receiver", "--me", "cost", "receive", cwd=tmp_path, stdin=the_message(out))
    assert code == 0 and out.startswith("STATUS: ANSWER\n--- BRIEF\n") and "ANSWER FORMAT" in out, out + err


def test_an_error_is_a_status_with_what_to_do_and_an_exit_code(tmp_path):
    code, out, err = run("initiator", "--me", "ini", "report", cwd=tmp_path)
    assert code == 2 and out.startswith("STATUS: ERROR\nthere is no run for ini") and "NEXT:" in out, out + err


@pytest.mark.skipif(os.name == "nt", reason="a closed standard input is a feature of POSIX shells")
def test_a_closed_standard_input_is_an_error_and_not_a_traceback(tmp_path):
    proc = subprocess.run(["sh", "-c", f'"{sys.executable}" -m ioc_concord.receiver --me a receive <&-'], capture_output=True,
                          text=True, cwd=tmp_path, timeout=60)
    assert proc.returncode == 2 and proc.stdout.startswith("STATUS: ERROR\nreceive reads standard input and there is none\n"), proc


def test_help_exits_with_zero(tmp_path):
    code, out, err = run("receiver", "--help", cwd=tmp_path)
    assert code == 0 and out.startswith("usage: ioc-concord-receiver"), out + err


@pytest.mark.skipif(os.name == "nt", reason="an interrupt is a signal of POSIX systems")
def test_an_interrupt_stops_wait_at_once(tmp_path):
    code, out, err = run(
        "initiator", "--me", "ini", "start", "--participants", "cost,security", "--context", "which plan?", "--x-reject", "no plan", "--x-ideal",
        "the best plan", "--format", "a plan", cwd=tmp_path,
    )
    assert code == 0, out + err
    proc = subprocess.Popen([sys.executable, "-m", "ioc_concord.initiator", "--me", "ini", "wait", "--poll", "1"], cwd=tmp_path,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    time.sleep(2)
    assert proc.poll() is None  # a timer runs: it waits
    proc.send_signal(signal.SIGINT)
    assert proc.wait(timeout=5) == -signal.SIGINT


def start_and_open_pipe(tmp_path, *args):
    """A command that reads its standard input, from a pipe that stays open: the process, and the pipe to close."""
    reader, writer = os.pipe()
    proc = subprocess.Popen([sys.executable, "-m", f"ioc_concord.{args[0]}", *args[1:]], cwd=tmp_path, stdin=reader,
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    os.close(reader)
    return proc, writer


@pytest.mark.skipif(os.name == "nt", reason="an interrupt is a signal of POSIX systems")
@pytest.mark.parametrize("me", ["cost", "wait"])  # a command that is called `wait` is no more the command `wait` than `cost` is
def test_an_interrupt_stops_a_command_that_waits_for_its_standard_input(tmp_path, me):
    proc, writer = start_and_open_pipe(tmp_path, "receiver", "--me", me, "receive")
    try:
        time.sleep(1)
        assert proc.poll() is None  # it waits for the message
        proc.send_signal(signal.SIGINT)
        assert proc.wait(timeout=5) == -signal.SIGINT
    finally:
        os.close(writer)
        proc.kill()


def test_the_command_a_command_line_runs_is_the_one_the_arguments_name():
    import ioc_concord as ic

    command = ic.cli_receiver_command(["--me", "wait", "receive"])
    assert (command.name, command.reads_input) == ("receive", True)
    command = ic.cli_receiver_command(["--state-dir", "wait", "--me", "a", "wait"])
    assert (command.name, command.reads_input) == ("wait", False)
    command = ic.cli_initiator_command(["--me", "a", "--relay", "x,y", "forward"])
    assert (command.name, command.reads_input) == ("forward", True)
    assert ic.cli_receiver_command(["--me", "a", "nonsense"]) is None
