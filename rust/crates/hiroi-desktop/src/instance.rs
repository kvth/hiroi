//! One Hiroi at a time: the first listens on a socket in the runtime directory ([paths::socket]),
//! and a `hiroi --capture` started after (by a desktop shortcut) hands its command to it and ends,
//! so the models stay loaded and the overlay comes up fast. The protocol is the Kotlin app's: the
//! command as a line ([Command::line]), the writing side shut, and `ok` back once it's taken.

use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::PathBuf;
use std::time::Duration;

use gtk::glib;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::mpsc;

use crate::command::Command;
use crate::paths;
use crate::runtime::runtime;

/// The longest command taken: a search's text or many files' paths fit
const MOST: u64 = 1 << 20;

/// Sends `command` to the running Hiroi; false if none is running. Blocking: a Hiroi that only
/// hands its command on ends right after, so it starts no runtime for it.
pub fn send(command: &Command) -> bool {
    let socket = paths::socket();
    if !socket.exists() {
        return false;
    }
    let sent = (|| -> io::Result<()> {
        let mut stream = StdUnixStream::connect(&socket)?;
        // A Hiroi that hangs mustn't hang the shortcut
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.write_all(format!("{}\n", command.line()).as_bytes())?;
        stream.shutdown(std::net::Shutdown::Write)?;
        // Its answer, once it has taken the command
        let mut answer = [0u8; 16];
        let _ = stream.read(&mut answer)?;
        Ok(())
    })();
    sent.is_ok()
}

/// The socket listened on, removed when this is dropped (or [Listening::stop]ped)
pub struct Listening {
    socket: PathBuf,
}

impl Listening {
    pub fn stop(&self) {
        let _ = std::fs::remove_file(&self.socket);
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Listens for commands from Hirois started after this one, each handed to `on_command` on GTK's
/// main context (the thread calling this, which must own it)
pub fn listen(on_command: impl Fn(Command) + 'static) -> io::Result<Listening> {
    let socket = paths::socket();
    let _ = std::fs::remove_file(&socket);
    let listener = {
        let _runtime = runtime().enter();
        UnixListener::bind(&socket)?
    };
    std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600))?;
    let (commands, mut received) = mpsc::unbounded_channel();
    runtime().spawn(async move {
        loop {
            let stream = match listener.accept().await {
                Ok((stream, _)) => stream,
                Err(error) => {
                    log::error!("The socket for other Hirois stopped: {error}");
                    break;
                }
            };
            let commands = commands.clone();
            tokio::spawn(async move {
                match take(stream).await {
                    Ok(line) if line.is_empty() => {}
                    Ok(line) => match Command::parse(&line) {
                        Some(command) => {
                            let _ = commands.send(command);
                        }
                        None => log::warn!("Unknown command: {line}"),
                    },
                    Err(error) => log::warn!("A command from another Hiroi failed: {error}"),
                }
            });
        }
    });
    glib::spawn_future_local(async move {
        while let Some(command) = received.recv().await {
            on_command(command);
        }
    });
    Ok(Listening { socket })
}

/// Reads a command up to the end of the stream and answers `ok`
async fn take(mut stream: UnixStream) -> io::Result<String> {
    let mut bytes = Vec::new();
    (&mut stream).take(MOST).read_to_end(&mut bytes).await?;
    stream.write_all(b"ok\n").await?;
    Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
}
