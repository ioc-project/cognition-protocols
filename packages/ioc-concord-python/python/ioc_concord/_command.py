#
# Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
# SPDX-License-Identifier: Apache-2.0
#
"""What `ioc-concord-initiator` and `ioc-concord-receiver` have in common. The commands are the library's: `cli_initiator` and
`cli_receiver` do everything (the arguments, the output, the state they keep); this passes them the arguments and puts what comes back on
the screen."""
import os
import signal
import sys


def _write(stream, text):
    # bytes, in UTF-8: the text of a message is read as UTF-8, and a Windows console or pipe would encode it in its code page (and make `\n` `\r\n`)
    stream.flush()
    stream.buffer.write(text.encode("utf-8"))
    stream.buffer.flush()


def _stdin():
    """The text on the standard input, or None when there is none to read: it is closed, or it is a terminal."""
    stream = sys.stdin
    try:
        if stream is None or stream.closed or stream.isatty():
            return None
        return stream.buffer.read()
    except (OSError, ValueError):
        return None


def run(command, which):
    """Run `command` (`cli_initiator` or `cli_receiver`) with the arguments of the process, and exit with its code. `which` is the function
    of the library that says what command those arguments run (`cli_initiator_command` or `cli_receiver_command`).

    The default action of an interrupt stops the process at once, and is what it has while the command waits: for the standard input, which
    is read here and not in Rust, where Python could not run a handler (and the read would go on after the interrupt); and in `wait`, which
    sleeps up to its timeout, holds no lock while it does, and writes the state by renaming a file, so there is nothing to lose. While any
    other command runs, an interrupt is held until it returns: the state is saved then, and the output that goes with it must be printed."""
    arguments = sys.argv[1:]
    known = which(arguments)
    stdin = _stdin() if known is not None and known.reads_input else None
    interrupted = []
    if known is not None and known.name == "wait":
        previous = signal.signal(signal.SIGINT, signal.SIG_DFL)
    else:
        previous = signal.signal(signal.SIGINT, lambda *_: interrupted.append(True))
    try:
        output = command(arguments, stdin)
    finally:
        signal.signal(signal.SIGINT, previous)
    code = output.code
    try:
        _write(sys.stdout, output.stdout)
        _write(sys.stderr, output.stderr)
    except BrokenPipeError:
        os.dup2(os.open(os.devnull, os.O_WRONLY), sys.stdout.fileno())  # the reader has gone: nothing is left to say
        code = 141
    sys.exit(130 if interrupted and code == 0 else code)
