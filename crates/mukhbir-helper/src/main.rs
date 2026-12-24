//! The only part of Mukhbir that runs with admin rights.
//!
//! Windows asks you before each start. It does one of four things, answers with a number, and
//! ends. It can't start programs or touch the rules of others. It doesn't trust who started it,
//! so it checks everything again.

// Without this, an empty black window would flash up.
#![windows_subsystem = "windows"]

use std::process::ExitCode;

use mukhbir_firewall::{FirewallError, Outcome, Rule, RuleId};
use mukhbir_record::Channel;

#[derive(Debug, PartialEq)]
enum Command {
    Block { id: RuleId, program: String },
    Unblock { id: RuleId },
    RemoveAll,
    Record(Channel),
}

fn main() -> ExitCode {
    // A name that isn't proper text becomes an empty one, which is refused.
    let words: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|word| word.into_string().unwrap_or_default())
        .collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let outcome = match parse(&words) {
        Some(Command::Record(channel)) => record(&channel),
        Some(command) => run(command).into(),
        None => Outcome::BadRequest,
    };
    outcome.code().into()
}

fn parse(words: &[&str]) -> Option<Command> {
    match *words {
        ["block", id, program] => Some(Command::Block {
            id: RuleId::parse(id)?,
            program: program.into(),
        }),
        ["unblock", id] => Some(Command::Unblock {
            id: RuleId::parse(id)?,
        }),
        ["remove-all"] => Some(Command::RemoveAll),
        ["record", channel] => Some(Command::Record(Channel::parse(channel)?)),
        _ => None,
    }
}

fn run(command: Command) -> Result<(), FirewallError> {
    match command {
        Command::Block { id, program } => {
            // If it now leads somewhere else, it isn't the program you agreed to block.
            if mukhbir_firewall::program(&program)? != program {
                return Err(FirewallError::NotAProgram);
            }
            mukhbir_firewall::add(&Rule::block(&id, &program))
        }
        Command::Unblock { id } => mukhbir_firewall::remove(&id),
        Command::RemoveAll => {
            // Uninstalling also ends a recording that a crash left behind.
            #[cfg(windows)]
            mukhbir_record::clean_up();
            mukhbir_firewall::remove_all()
        }
        Command::Record(_) => Err(FirewallError::Unsupported),
    }
}

/// The app hears about problems through the pipe, so the number only says yes or no.
fn record(channel: &Channel) -> Outcome {
    #[cfg(windows)]
    let result = mukhbir_record::record(channel);
    #[cfg(not(windows))]
    let result = Err::<(), _>(channel);
    match result {
        Ok(()) => Outcome::Done,
        Err(_) => Outcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn understands_four_commands() {
        let id = RuleId::parse(ID).unwrap();
        let program = r"C:\Demo\a & b.exe".to_string();
        assert_eq!(
            parse(&["block", ID, &program]),
            Some(Command::Block {
                id: id.clone(),
                program: program.clone()
            })
        );
        assert_eq!(parse(&["unblock", ID]), Some(Command::Unblock { id }));
        assert_eq!(parse(&["remove-all"]), Some(Command::RemoveAll));
    }

    #[test]
    fn refuses_anything_else() {
        for words in [
            &[][..],
            &["block"],
            &["block", ID],
            &["block", "*", r"C:\Demo\demo.exe"],
            &["block", ID, r"C:\Demo\demo.exe", "more"],
            &["unblock", "Core Networking"],
            &["unblock", ID, ID],
            &["remove-all", ID],
            &["Remove-All"],
            &["record"],
            &["record", r"\\192.0.2.1\pipe\x"],
            &["record", ID, ID],
            &["run", "cmd.exe"],
        ] {
            assert_eq!(parse(words), None, "{words:?}");
        }
    }

    #[test]
    fn refuses_a_path_that_leads_elsewhere() {
        let block = |program: &str| {
            run(Command::Block {
                id: RuleId::parse(ID).unwrap(),
                program: program.into(),
            })
        };
        let detour = block(r"C:\Windows\System32\..\System32\curl.exe");
        assert_eq!(detour, Err(FirewallError::NotAProgram));
        let needed = block(r"C:\Windows\System32\svchost.exe");
        assert_eq!(needed, Err(FirewallError::NeededByWindows));
    }
}
