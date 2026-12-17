//! Registered commands: how a command shows as one line and how typed
//! arguments split.

use crate::devices::RegisteredCommand;

/// The program and its arguments as the one line the settings page shows.
pub fn command_line(command: &RegisteredCommand) -> String {
    let mut line = command.program.clone();
    for arg in &command.args {
        line.push(' ');
        line.push_str(arg);
    }
    line
}

/// Arguments are typed as one line and split on whitespace; a program that
/// needs more is a script.
pub fn split_args(typed: &str) -> Vec<String> {
    typed.split_whitespace().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_shows_as_its_program_and_arguments() {
        let command = RegisteredCommand {
            id: 1,
            name: "n".into(),
            program: "echo".into(),
            args: vec!["a".into(), "b".into()],
        };
        assert_eq!(command_line(&command), "echo a b");
        assert_eq!(split_args("  a   b "), vec!["a", "b"]);
    }
}
