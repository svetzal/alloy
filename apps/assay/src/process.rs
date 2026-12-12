//! Running one program to its end, or until it has had long enough.
//!
//! What it prints is read on threads of its own, up to a limit, so a program
//! that prints a lot can neither block nor fill the memory. A program that has
//! to be stopped is stopped with everything it started.
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    thread,
    time::Duration,
};

/// The most bytes kept of standard output. A verdict is far smaller.
pub const OUTPUT_KEPT: u64 = 16 * 1024 * 1024;
/// The most bytes kept of standard error.
const ERRORS_KEPT: u64 = 64 * 1024;
/// How often a running program is looked at.
const PAUSE: Duration = Duration::from_millis(10);

/// How a program ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Ending {
    /// It ended by itself.
    Exited {
        /// Its exit code. `None` when a signal ended it.
        code: Option<i32>,
        /// What it printed. `None` when that was more than [`OUTPUT_KEPT`].
        output: Option<Vec<u8>>,
        /// What it printed on standard error, as text.
        errors: String,
    },
    /// It was stopped because it had long enough.
    Stopped,
    /// It could not be started, and why.
    NotStarted(String),
}

/// Run a program, and stop it with everything it started once `long_enough`
/// says so.
pub fn run(command: &mut Command, long_enough: impl Fn() -> bool) -> Ending {
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Ending::NotStarted(error.to_string()),
    };
    let output = collect(child.stdout.take(), OUTPUT_KEPT);
    let errors = collect(child.stderr.take(), ERRORS_KEPT);
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if long_enough() => {
                stop(&mut child);
                return Ending::Stopped;
            }
            Ok(None) => thread::sleep(PAUSE),
            Err(error) => {
                stop(&mut child);
                return Ending::NotStarted(error.to_string());
            }
        }
    };
    // Something it started can still hold its output open.
    let (Some(output), Some(errors)) =
        (await_text(&output, &long_enough), await_text(&errors, &long_enough))
    else {
        stop(&mut child);
        return Ending::Stopped;
    };
    Ending::Exited {
        code: status.code(),
        output: (output.len() as u64 <= OUTPUT_KEPT).then_some(output),
        errors: String::from_utf8_lossy(&errors).into_owned(),
    }
}

/// Read a pipe to its end on a thread of its own, and keep one byte more than
/// the limit, which says that there was more.
fn collect(pipe: Option<impl Read + Send + 'static>, limit: u64) -> Receiver<Vec<u8>> {
    let (send, receive) = channel();
    thread::spawn(move || {
        let mut kept = vec![];
        if let Some(mut pipe) = pipe {
            // What arrived before an error is kept. The exit code says the rest.
            let _ = pipe.by_ref().take(limit + 1).read_to_end(&mut kept);
            let _ = std::io::copy(&mut pipe, &mut std::io::sink());
        }
        // Nobody listens when the program was stopped.
        let _ = send.send(kept);
    });
    receive
}

fn await_text(receiver: &Receiver<Vec<u8>>, long_enough: &impl Fn() -> bool) -> Option<Vec<u8>> {
    loop {
        match receiver.recv_timeout(PAUSE) {
            Ok(text) => return Some(text),
            Err(RecvTimeoutError::Timeout) if !long_enough() => {}
            Err(_) => return None,
        }
    }
}

/// End a program and, on Unix, every process in its group.
///
/// The program leads a group of its own, so the group has its process id. It
/// is signalled by a system call and never through the `kill` command: some
/// versions of that command read a negative process id as an option, and one
/// such mistake signals every process of the user.
fn stop(child: &mut Child) {
    #[cfg(unix)]
    if let Some(group) = group_of(child.id()) {
        let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// The process group to signal for a program that leads its own, or `None`
/// when the number could not name one. To the system call, 0 is our own group
/// and 1 is every process, so neither is ever passed on.
#[cfg(unix)]
fn group_of(process: u32) -> Option<rustix::process::Pid> {
    i32::try_from(process)
        .ok()
        .filter(|process| *process > 1)
        .and_then(rustix::process::Pid::from_raw)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn only_the_number_of_a_real_process_names_a_group_to_signal() {
        assert_eq!(group_of(6771).map(|group| group.as_raw_nonzero().get()), Some(6771));
        for refused in [0, 1, u32::MAX, i32::MAX as u32 + 1] {
            assert!(group_of(refused).is_none(), "{refused}");
        }
    }
}
