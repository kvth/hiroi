//! What a Hiroi is asked to do, from its command line or from a Hiroi started after it. On the
//! socket it's a line, as in the Kotlin app: `show`, `capture`, `open FILE<TAB>FILE…`,
//! `search TEXT`, `quit`.

use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Opens Hiroi's window
    Show,
    /// Reads the screen
    Capture,
    /// Reads pictures, or opens saved screens (absolute paths)
    Open(Vec<PathBuf>),
    /// Looks the text up in Hiroi's window
    Search(String),
    /// Stops the Hiroi running in the background
    Quit,
}

impl Command {
    /// The command as a line on the socket
    pub fn line(&self) -> String {
        let line = match self {
            Command::Show => "show".to_owned(),
            Command::Capture => "capture".to_owned(),
            Command::Open(files) => {
                let files: Vec<_> = files.iter().map(|it| it.to_string_lossy()).collect();
                format!("open {}", files.join("\t"))
            }
            Command::Search(text) => format!("search {text}"),
            Command::Quit => "quit".to_owned(),
        };
        line.replace('\n', " ")
    }

    /// A line from the socket; None if it isn't a command
    pub fn parse(line: &str) -> Option<Command> {
        let line = line.trim();
        let (name, argument) = line.split_once(' ').unwrap_or((line, ""));
        Some(match name {
            "show" => Command::Show,
            "capture" => Command::Capture,
            "open" => Command::Open(argument.split('\t').filter(|it| !it.trim().is_empty()).map(PathBuf::from).collect()),
            "search" => Command::Search(argument.to_owned()),
            "quit" => Command::Quit,
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_both_ways() {
        let commands = [
            Command::Show,
            Command::Capture,
            Command::Open(vec!["/a/b.png".into(), "/c d/e.hiroi.webp".into()]),
            Command::Search("見る".into()),
            Command::Quit,
        ];
        for command in commands {
            assert_eq!(Command::parse(&command.line()), Some(command));
        }
    }

    #[test]
    fn a_search_is_one_line() {
        assert_eq!(Command::Search("a\nb".into()).line(), "search a b");
    }

    #[test]
    fn unknown_lines_are_none() {
        assert_eq!(Command::parse("dance"), None);
        assert_eq!(Command::parse(""), None);
    }
}
