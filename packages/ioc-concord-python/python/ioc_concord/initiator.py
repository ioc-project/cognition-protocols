#
# Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
# SPDX-License-Identifier: Apache-2.0
#
"""The `ioc-concord-initiator` command: the library's `cli_initiator`, with the arguments of the process and the output on the screen."""
from . import cli_initiator, cli_initiator_command
from ._command import run


def main():
    run(cli_initiator, cli_initiator_command)


if __name__ == "__main__":
    main()
