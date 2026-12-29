use std::collections::VecDeque;
use std::fs::Permissions;
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Write};
use std::net::Shutdown;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};

use crate::guest::Guests;
use crate::status::Hub;
use crate::transcribe::Transcriber;
use crate::update::Updater;

/// Socket lines that are not commands for the recorder.
const WATCH: &str = "watch";
const HISTORY_CHANGED: &str = "history-changed";
const DICTIONARY_CHANGED: &str = "dictionary-changed";
const SUGGESTIONS_CHANGED: &str = "suggestions-changed";
const UPDATE: &str = "update";
const RESTART_IF_REPLACED: &str = "restart-if-replaced";
/// Followed by a size in bytes. See `guest`.
const TRANSCRIBE: &str = "transcribe ";

/// No command is longer, and all of its line must arrive within this.
const LINE_BYTES: usize = 64;
const LINE_WITHIN: Duration = Duration::from_secs(1);
/// Clients that may be silent at once.
const MAX_WAITING: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Starts a recording, or stops the current one and delivers its text. `raw` skips the
    /// AI cleanup, so the text never leaves the machine.
    Toggle {
        raw: bool,
    },
    Cancel,
    /// Wakes the recorder after an update, so it restarts the daemon once idle. Only the
    /// updater inside the daemon sends it; the socket never accepts it.
    Restart,
    /// Another program had speech heard, so the model may be loaded. The socket never accepts
    /// it either.
    ModelUsed,
}

impl Command {
    fn as_line(self) -> &'static str {
        match self {
            Self::Toggle { raw: false } => "toggle",
            Self::Toggle { raw: true } => "toggle-raw",
            Self::Cancel => "cancel",
            Self::Restart => "restart",
            Self::ModelUsed => "model-used",
        }
    }

    fn parse(line: &str) -> Option<Self> {
        match line.trim() {
            "toggle" => Some(Self::Toggle { raw: false }),
            "toggle-raw" => Some(Self::Toggle { raw: true }),
            "cancel" => Some(Self::Cancel),
            _ => None,
        }
    }
}

fn socket_path() -> Result<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    Ok(PathBuf::from(runtime).join("lalia.sock"))
}

fn legacy_socket_path() -> Option<PathBuf> {
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|runtime| PathBuf::from(runtime).join("pickscribe.sock"))
}

fn connect() -> Result<UnixStream> {
    let path = socket_path()?;
    match UnixStream::connect(&path) {
        Ok(stream) => Ok(stream),
        Err(primary) => {
            if let Some(legacy) = legacy_socket_path()
                && let Ok(stream) = UnixStream::connect(&legacy)
            {
                return Ok(stream);
            }
            Err(primary)
                .with_context(|| format!("Lalia is not running (no socket at {})", path.display()))
        }
    }
}

/// Sends one command to the running daemon.
pub fn send(command: Command) -> Result<()> {
    writeln!(connect()?, "{}", command.as_line())?;
    Ok(())
}

/// Tells a running daemon that a file changed, so watchers reload it. Does nothing when the
/// daemon is not running.
pub fn notify_history_changed() {
    notify(HISTORY_CHANGED);
}

pub fn notify_dictionary_changed() {
    notify(DICTIONARY_CHANGED);
}

pub fn notify_suggestions_changed() {
    notify(SUGGESTIONS_CHANGED);
}

fn notify(line: &str) {
    if let Ok(mut stream) = connect() {
        let _ = writeln!(stream, "{line}");
    }
}

/// Asks the running daemon to update itself and returns its one-line answer, or `None` when
/// no daemon runs. Waits as long as the download takes.
pub fn request_update() -> Result<Option<String>> {
    let Ok(mut stream) = connect() else {
        return Ok(None);
    };
    writeln!(stream, "{UPDATE}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    if line.trim().is_empty() {
        bail!("the running daemon cannot update; restart it and try again");
    }
    Ok(Some(line.trim().to_string()))
}

/// The installer already swapped the executable. The recorder owns the restart timing.
pub fn restart_if_replaced() -> Result<()> {
    let mut stream = connect()?;
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{RESTART_IF_REPLACED}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    if line.trim() != "accepted" {
        bail!("the daemon did not accept the replacement");
    }
    Ok(())
}

/// Refuse to stop the service during recording, transcription or a pending restart.
pub fn check_idle() -> Result<()> {
    let Ok(mut stream) = connect() else {
        return Ok(());
    };
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    writeln!(stream, "{WATCH}")?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line)?;
    let status: serde_json::Value = serde_json::from_str(&line)?;
    if status["state"] != "idle" || status["update"]["installed"] == true {
        bail!("Lalia is busy. Wait for dictation or the update to finish and try again");
    }
    Ok(())
}

/// Prints the daemon's status snapshots as JSON lines until it stops, or only the current
/// one with `once`.
pub fn watch(once: bool) -> Result<()> {
    let mut stream = connect()?;
    writeln!(stream, "{WATCH}")?;
    let mut stdout = std::io::stdout().lock();
    for line in BufReader::new(stream).lines() {
        writeln!(stdout, "{}", line?)?;
        stdout.flush()?;
        if once {
            break;
        }
    }
    Ok(())
}

/// Binds the control socket and forwards each command it receives. Fails when another
/// daemon already owns the socket.
pub fn listen(
    commands: Sender<Command>,
    hub: Arc<Hub>,
    updater: Arc<Updater>,
    guests: Arc<Guests<Transcriber>>,
) -> Result<File> {
    if let Some(legacy) = legacy_socket_path()
        && UnixStream::connect(&legacy).is_ok()
    {
        bail!("Lalia is already running");
    }
    let path = socket_path()?;
    let (listener, lock) = bind(&path)?;
    thread::spawn(move || {
        serve(listener, commands, hub, updater, guests);
    });
    Ok(lock)
}

fn bind(path: &Path) -> Result<(UnixListener, File)> {
    let lock = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path.with_extension("lock"))?;
    lock.try_lock()
        .context("Lalia is already running or its lock is unavailable")?;
    if UnixStream::connect(path).is_ok() {
        bail!("Lalia is already running");
    }
    let _ = std::fs::remove_file(path);
    // Closed to other users from its first moment, wherever the runtime directory is.
    // SAFETY: `umask` only swaps a number of this process.
    let before = unsafe { libc::umask(0o077) };
    let bound = UnixListener::bind(path);
    // SAFETY: as above.
    unsafe { libc::umask(before) };
    let listener = bound.with_context(|| format!("cannot bind {}", path.display()))?;
    std::fs::set_permissions(path, Permissions::from_mode(0o600))?;
    Ok((listener, lock))
}

/// Whether the program at the other end runs as this user.
fn same_user(stream: &UnixStream) -> bool {
    let mut peer = libc::ucred {
        pid: 0,
        uid: 0,
        gid: 0,
    };
    let mut size = size_of::<libc::ucred>() as libc::socklen_t;
    // SAFETY: the descriptor is open, and `peer` and `size` describe a buffer of that size.
    let done = unsafe {
        libc::getsockopt(
            stream.as_raw_fd(),
            libc::SOL_SOCKET,
            libc::SO_PEERCRED,
            (&raw mut peer).cast(),
            &raw mut size,
        )
    };
    // SAFETY: `geteuid` always succeeds.
    done == 0 && peer.uid == unsafe { libc::geteuid() }
}

/// The line a client begins with. One that is too long or takes too long gets no more time. What follows the line stays in `reader`.
fn command_line(reader: &mut BufReader<UnixStream>) -> Option<String> {
    let until = Instant::now() + LINE_WITHIN;
    let mut line = Vec::new();
    loop {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        reader.get_ref().set_read_timeout(Some(left)).ok()?;
        let fresh = match reader.fill_buf() {
            Ok(fresh) => fresh,
            Err(err) if err.kind() == ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        let end = fresh.iter().position(|byte| *byte == b'\n');
        let used = end.map_or(fresh.len(), |at| at + 1);
        let over = end.is_some() || fresh.is_empty();
        if line.len() + used > LINE_BYTES {
            return None;
        }
        line.extend_from_slice(&fresh[..used]);
        reader.consume(used);
        if over {
            return String::from_utf8(line).ok();
        }
    }
}

/// The clients whose line has not come yet, oldest first.
#[derive(Default)]
struct Waiting {
    streams: Mutex<VecDeque<(u64, UnixStream)>>,
}

impl Waiting {
    /// With too many of them, the one that has been silent for longest is hung up on, so there
    /// is always room for the next tap.
    fn enter(&self, id: u64, stream: UnixStream) {
        let mut streams = self.lock();
        streams.push_back((id, stream));
        if streams.len() > MAX_WAITING
            && let Some((_, silent)) = streams.pop_front()
        {
            let _ = silent.shutdown(Shutdown::Both);
        }
    }

    /// Whether it was still waiting, and not hung up on.
    fn leave(&self, id: u64) -> bool {
        let mut streams = self.lock();
        let before = streams.len();
        streams.retain(|(waiting, _)| *waiting != id);
        streams.len() < before
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<(u64, UnixStream)>> {
        self.streams.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Reads each client's line on a thread of its own, so a silent one never delays another.
fn accept(
    listener: UnixListener,
    handle: impl Fn(BufReader<UnixStream>, String) + Send + Sync + 'static,
) {
    let handle = Arc::new(handle);
    let waiting = Arc::new(Waiting::default());
    for (id, stream) in (0..).zip(listener.incoming().flatten()) {
        let Ok(twin) = stream.try_clone() else {
            continue;
        };
        if !same_user(&stream) {
            continue;
        }
        waiting.enter(id, twin);
        let (handle, waiting) = (Arc::clone(&handle), Arc::clone(&waiting));
        thread::spawn(move || {
            let mut reader = BufReader::new(stream);
            let line = command_line(&mut reader);
            let stayed = waiting.leave(id);
            // The end of the connection ends a line too, but not when it was us who hung up:
            // that may be half of a longer command.
            if let Some(line) = line.filter(|line| stayed || line.ends_with('\n')) {
                handle(reader, line);
            }
        });
    }
}

fn serve(
    listener: UnixListener,
    commands: Sender<Command>,
    hub: Arc<Hub>,
    updater: Arc<Updater>,
    guests: Arc<Guests<Transcriber>>,
) {
    accept(listener, move |reader, line| {
        if let Some(size) = line.strip_prefix(TRANSCRIBE) {
            guests.receive(reader, size);
            return;
        }
        let stream = reader.into_inner();
        match line.trim() {
            WATCH => hub.watch(stream),
            HISTORY_CHANGED => hub.history_changed(),
            DICTIONARY_CHANGED => hub.dictionary_changed(),
            SUGGESTIONS_CHANGED => hub.suggestions_changed(),
            RESTART_IF_REPLACED => updater.restart_if_replaced(stream),
            UPDATE => updater.serve(stream),
            other => {
                if let Some(command) = Command::parse(other) {
                    let _ = commands.send(command);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instance_lock_prevents_replacing_the_live_socket() {
        // Long worktree paths can exceed the Unix socket address limit.
        let dir = std::env::temp_dir().join(format!("lalia-control-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.sock");
        let (listener, lock) = bind(&path).unwrap();
        assert!(bind(&path).is_err());
        assert!(UnixStream::connect(&path).is_ok());
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        drop(listener);
        drop(lock);
        let (listener, lock) = bind(&path).unwrap();
        drop(listener);
        drop(lock);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_line_that_drips_or_never_ends_does_not_hold_the_others_up() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        assert!(same_user(&ours));
        let drip = thread::spawn(move || {
            while theirs.write_all(b"t").is_ok() {
                thread::sleep(Duration::from_millis(100));
            }
        });
        let started = Instant::now();
        assert_eq!(command_line(&mut BufReader::new(ours)), None);
        assert!(started.elapsed() < LINE_WITHIN * 2);
        drip.join().unwrap();

        let (ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(&[b't'; LINE_BYTES + 1]).unwrap();
        assert_eq!(command_line(&mut BufReader::new(ours)), None);
    }

    #[test]
    fn silent_clients_never_delay_a_tap() {
        let dir = std::env::temp_dir().join(format!("lalia-silent-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("test.sock");
        let (listener, _lock) = bind(&path).unwrap();
        let (send, lines) = std::sync::mpsc::channel();
        thread::spawn(move || {
            accept(listener, move |_, line| {
                let _ = send.send(line);
            });
        });
        let started = Instant::now();
        // The first ones stopped in the middle of `toggle-raw`, and are hung up on.
        let silent: Vec<_> = (0..MAX_WAITING * 2)
            .map(|_| {
                let mut client = UnixStream::connect(&path).unwrap();
                client.write_all(b"toggle").unwrap();
                client
            })
            .collect();
        writeln!(UnixStream::connect(&path).unwrap(), "toggle").unwrap();
        assert_eq!(lines.recv().unwrap(), "toggle\n");
        assert!(started.elapsed() < LINE_WITHIN / 2);
        // One that closes by itself after its command is an old client, and is served. The
        // tap took one of the places, and nobody who was hung up on is among them.
        drop(silent);
        let mut served = 0;
        while let Ok(line) = lines.recv_timeout(Duration::from_millis(300)) {
            assert_eq!(line, "toggle");
            served += 1;
        }
        assert_eq!(served, MAX_WAITING - 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn what_follows_the_line_is_kept() {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(b"transcribe 4\nabcd").unwrap();
        let mut reader = BufReader::new(ours);
        assert_eq!(command_line(&mut reader).unwrap(), "transcribe 4\n");
        assert_eq!(reader.fill_buf().unwrap(), b"abcd");
        // A line that ends with the connection counts, as from `printf toggle | nc -U`.
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        theirs.write_all(b"toggle").unwrap();
        drop(theirs);
        assert_eq!(command_line(&mut BufReader::new(ours)).unwrap(), "toggle");
    }

    #[test]
    fn commands_round_trip_through_their_wire_form() {
        for command in [
            Command::Toggle { raw: false },
            Command::Toggle { raw: true },
            Command::Cancel,
        ] {
            assert_eq!(Command::parse(command.as_line()), Some(command));
        }
        assert_eq!(
            Command::parse("toggle\n"),
            Some(Command::Toggle { raw: false })
        );
        assert_eq!(Command::parse("quit"), None);
        assert_eq!(Command::parse(Command::Restart.as_line()), None);
        assert_eq!(Command::parse(Command::ModelUsed.as_line()), None);
    }
}
