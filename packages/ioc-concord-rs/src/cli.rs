//
// Copyright (c) 2026 Cisco Systems, Inc. and its affiliates
// SPDX-License-Identifier: Apache-2.0
//
//! The commands `ioc-concord-initiator` and `ioc-concord-receiver`, as library functions (feature `cli`): the first opens a run and follows
//! it, the second takes part in one. It is the command line of the CONCORD skill scripts (`concord_initiator.py` and
//! `concord_receiver.py`), the same commands, options, output, exit codes and state files, run by this crate: what the scripts printed
//! for `concord_initiator.py --me a receive` this prints for `uvx --from ioc-concord ioc-concord-initiator --me a receive`. The programs that call
//! `initiator` and `receiver` (a binary, a Python entry point) only pass the arguments in and put what comes out on the screen.
//!
//! Every call prints `STATUS:` (`SEND`, `ANSWER`, `WAIT`, `DONE` or `ERROR`), sections that each start with a `--- TITLE` line, and a
//! `NEXT:` line that says what to do. The exit code is 0, or 2 for an `ERROR`. The state of an agent is kept in
//! `concord-state-<me>.json` in `--state-dir` (the current directory by default); see `session`.
//!
//! * `initiator(args, context)` and `receiver(args, context)`: the commands, with the working folder and the input they are given
//! * `Output`: what it printed, on the standard output and the error output, and its exit code
//! * `Input`: where a command reads the text it is passed (`receive`, `answer`, `forward`)

mod args;
mod commands;
mod common;
mod help;
mod initiator;
mod out;
mod py;
mod receiver;
mod session;

pub use common::{BytesInput, Context, Input, Output, StdinInput, StringInput};

/// Run `ioc-concord-initiator <args>`: `args` is its command line, without the program name. The command does its own printing into the
/// `Output`; it never exits, and never fails with anything but an exit code in it.
pub fn initiator(args: &[String], context: &mut Context) -> Output {
    run(&initiator::ROLE, args, context)
}

/// Run `ioc-concord-receiver <args>`, as `initiator` does for the other command.
pub fn receiver(args: &[String], context: &mut Context) -> Output {
    run(&receiver::ROLE, args, context)
}

/// The command a command line runs, as far as a caller that runs it needs to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    /// The name of the command (`receive`, `wait`, ...), as the role reads it from the arguments (an option value that is a command name
    /// is not one).
    pub name: String,
    /// Whether the command reads text on its standard input (`receive`, `answer`, `forward`).
    pub reads_input: bool,
}

/// The command `ioc-concord-initiator <args>` runs; None when the arguments are not a command line (the command says what is wrong).
pub fn initiator_command(args: &[String]) -> Option<Command> {
    commands::command(&initiator::ROLE, args)
}

/// The command `ioc-concord-receiver <args>` runs, as `initiator_command` says it for the other command.
pub fn receiver_command(args: &[String]) -> Option<Command> {
    commands::command(&receiver::ROLE, args)
}

fn run(role: &commands::Role, args: &[String], context: &mut Context) -> Output {
    let (stdout, code) = commands::cli_main(role, args, context);
    Output { stdout, stderr: String::new(), code }
}
