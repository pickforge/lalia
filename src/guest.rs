//! Speech that another program of the same user sends over the control socket, heard with the
//! model the daemon already holds. It is a guest: a dictation stops it at once and never waits
//! for an answer from it. The sound stays in memory, and the text goes only to the program that
//! asked: not to history, the log, the status stream, the clipboard, or any network.
//!
//! The program sends `transcribe BYTES`, waits for `{"state":"ready"}`, and then sends that
//! many bytes of 16 kHz mono 16-bit sound. The last line is `heard` with the text,
//! `interrupted` when a dictation began meanwhile, or `failed`. Instead of `ready` it may get
//! `dictating`, `busy` or `refused`, and then nothing was heard. Hanging up cancels the work.

use std::io::{BufReader, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};
use std::thread;
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use serde::Serialize;

use crate::audio::SAMPLE_RATE;
use crate::control::Command;
use crate::dictionary::Dictionary;
use crate::live::{Engine, Session};

/// Twenty minutes of sound.
const MAX_BYTES: usize = 20 * 60 * SAMPLE_RATE as usize * 2;
/// All of the sound must arrive within this.
const SOUND_WITHIN: Duration = Duration::from_secs(10);
/// And the text must be there within this.
const HEARD_WITHIN: Duration = Duration::from_secs(4 * 60);
const WRITE_WITHIN: Duration = Duration::from_secs(5);
/// How often a guest looks whether the recording before it let go of the engine.
const TURN_POLL: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "lowercase")]
enum Answer {
    Ready,
    /// A dictation runs, so nothing of this was heard.
    Dictating,
    /// The same for another guest.
    Busy,
    /// A dictation began after `Ready`. No words come from this request.
    Interrupted,
    /// No sound, half a sample, or more than `MAX_BYTES`.
    Refused,
    Heard {
        text: String,
    },
    Failed,
}

#[derive(Default)]
struct Desk {
    dictating: bool,
    /// One guest at a time, from before it is told to send its sound.
    taken: bool,
    /// The guest holds the engine, so an abort can only reach its work.
    working: bool,
    /// Answers not written yet, which a restart would lose. They do not keep the seat.
    answering: usize,
    /// Why the guest has to stop, as it is told.
    stopped: Option<Answer>,
}

pub struct Guests<E: Engine> {
    engine: Arc<E>,
    /// The same turn that recordings take.
    turn: Arc<Mutex<()>>,
    desk: Arc<Mutex<Desk>>,
    dictionary: fn() -> Dictionary,
    /// Tells the recorder that the model was used, so it unloads it later.
    used: Sender<Command>,
}

impl<E: Engine> Guests<E> {
    pub fn new(
        engine: Arc<E>,
        turn: Arc<Mutex<()>>,
        dictionary: fn() -> Dictionary,
        used: Sender<Command>,
    ) -> Self {
        Self {
            engine,
            turn,
            desk: Arc::default(),
            dictionary,
            used,
        }
    }

    /// Stops the guest there is and turns the next ones away until the result is dropped.
    /// Only marks and signals, so it never holds up the start of a recording.
    pub fn dictate(&self) -> Dictating {
        let mut desk = lock(&self.desk);
        desk.dictating = true;
        self.stop(&mut desk, Answer::Interrupted);
        Dictating(Arc::clone(&self.desk))
    }

    /// Turns every later guest away, unless one is there now or still gets its answer. For a
    /// restart.
    pub fn close(&self) -> bool {
        let mut desk = lock(&self.desk);
        let empty = !desk.taken && desk.answering == 0;
        if empty {
            desk.dictating = true;
        }
        empty
    }

    fn answering(&self) -> Answering {
        lock(&self.desk).answering += 1;
        Answering(Arc::clone(&self.desk))
    }

    /// Answers one program on a thread of its own. `size` is what followed `transcribe`.
    pub fn receive(self: &Arc<Self>, reader: BufReader<UnixStream>, size: &str) {
        let _ = reader.get_ref().set_write_timeout(Some(WRITE_WITHIN));
        let bytes = size.trim().parse().ok();
        let Some(bytes) = bytes.filter(|b| (1..=MAX_BYTES).contains(b) && b % 2 == 0) else {
            answer(reader.get_ref(), &Answer::Refused);
            return;
        };
        let seat = match self.sit() {
            Ok(seat) => seat,
            Err(why) => return answer(reader.get_ref(), &why),
        };
        thread::spawn(move || {
            // Dropped last, after the answer was written.
            let _answering = seat.0.answering();
            let mut reader = reader;
            let last = seat.0.serve(&mut reader, bytes);
            // Before the answer, so a program that asks again at once finds the seat free.
            drop(seat);
            match last {
                Ok(last) => answer(reader.get_ref(), &last),
                Err(err) => eprintln!("lalia: sound from another program was not heard: {err:#}"),
            }
        });
    }

    fn sit(self: &Arc<Self>) -> Result<Seat<E>, Answer> {
        let mut desk = lock(&self.desk);
        if desk.dictating {
            return Err(Answer::Dictating);
        }
        if desk.taken {
            return Err(Answer::Busy);
        }
        desk.taken = true;
        desk.stopped = None;
        Ok(Seat(Arc::clone(self)))
    }

    fn serve(&self, reader: &mut BufReader<UnixStream>, bytes: usize) -> Result<Answer> {
        answer(reader.get_ref(), &Answer::Ready);
        let pcm = read_sound(reader, bytes)?;
        let stream = reader.get_ref();
        stream.set_read_timeout(Some(HEARD_WITHIN))?;
        let started = Instant::now();
        let last = thread::scope(|scope| {
            // Ends the watch below, also when the work panics.
            let _hang_up = HangUp(stream);
            scope.spawn(|| {
                // Nothing more is expected, so this returns when the program left, when the
                // time is over, or when the work is done and there is nothing to stop.
                while let Err(err) = (&*stream).read(&mut [0])
                    && err.kind() == ErrorKind::Interrupted
                {}
                self.stop(&mut lock(&self.desk), Answer::Failed);
            });
            self.hear(&pcm)
        });
        if matches!(last, Answer::Heard { .. }) {
            eprintln!(
                "lalia: heard {} ms of audio for another program in {} ms",
                pcm.len() as u64 * 1000 / u64::from(SAMPLE_RATE),
                started.elapsed().as_millis()
            );
        }
        Ok(last)
    }

    fn hear(&self, pcm: &[f32]) -> Answer {
        let Some(_work) = self.begin() else {
            return self.stopped().unwrap_or(Answer::Failed);
        };
        let dictionary = (self.dictionary)();
        // All of the audio is here, so it is cut as at a stop tap with a worker that lags.
        match Session::new(&dictionary.terms()).finish(pcm, &*self.engine) {
            Ok(assembly) => Answer::Heard {
                text: dictionary.apply(&assembly.text),
            },
            Err(err) => self.stopped().unwrap_or_else(|| {
                eprintln!("lalia: transcription failed: {err:#}");
                Answer::Failed
            }),
        }
    }

    /// Waits for the engine while a cancelled recording lets go of it. A guest that was
    /// stopped meanwhile gets none.
    fn begin(&self) -> Option<Work<'_, E>> {
        loop {
            let turn = match self.turn.try_lock() {
                Ok(turn) => Some(turn),
                Err(TryLockError::Poisoned(err)) => Some(err.into_inner()),
                Err(TryLockError::WouldBlock) => None,
            };
            let mut desk = lock(&self.desk);
            if desk.stopped.is_some() {
                return None;
            }
            if let Some(turn) = turn {
                self.engine.clear_abort();
                desk.working = true;
                return Some(Work {
                    guests: self,
                    _turn: turn,
                });
            }
            drop(desk);
            thread::sleep(TURN_POLL);
        }
    }

    fn stop(&self, desk: &mut Desk, why: Answer) {
        if !desk.taken {
            return;
        }
        desk.stopped.get_or_insert(why);
        if desk.working {
            self.engine.abort();
        }
    }

    fn stopped(&self) -> Option<Answer> {
        lock(&self.desk).stopped.clone()
    }
}

/// Held for as long as a dictation runs, to its paste.
pub struct Dictating(Arc<Mutex<Desk>>);

impl Drop for Dictating {
    fn drop(&mut self) {
        lock(&self.0).dictating = false;
    }
}

struct Answering(Arc<Mutex<Desk>>);

impl Drop for Answering {
    fn drop(&mut self) {
        lock(&self.0).answering -= 1;
    }
}

struct Seat<E: Engine>(Arc<Guests<E>>);

impl<E: Engine> Drop for Seat<E> {
    fn drop(&mut self) {
        lock(&self.0.desk).taken = false;
        let _ = self.0.used.send(Command::ModelUsed);
    }
}

/// The engine in the hands of a guest. The engine forgets the sound and the text, and can no
/// longer be aborted for this guest, before the turn goes to a recording.
struct Work<'a, E: Engine> {
    guests: &'a Guests<E>,
    _turn: MutexGuard<'a, ()>,
}

impl<E: Engine> Drop for Work<'_, E> {
    fn drop(&mut self) {
        self.guests.engine.forget();
        lock(&self.guests.desk).working = false;
    }
}

struct HangUp<'a>(&'a UnixStream);

impl Drop for HangUp<'_> {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Read);
    }
}

fn lock(desk: &Mutex<Desk>) -> MutexGuard<'_, Desk> {
    desk.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A program that left does not hear the answer, and nothing else depends on it.
fn answer(mut stream: &UnixStream, answer: &Answer) {
    let mut line = serde_json::to_string(answer).unwrap_or_default();
    line.push('\n');
    let _ = stream.write_all(line.as_bytes());
}

fn read_sound(reader: &mut BufReader<UnixStream>, bytes: usize) -> Result<Vec<f32>> {
    let until = Instant::now() + SOUND_WITHIN;
    // Grows with what arrives, not with what was promised.
    let mut sound = Vec::new();
    let mut piece = [0; 16 * 1024];
    while sound.len() < bytes {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            bail!("it did not arrive in time");
        }
        reader.get_ref().set_read_timeout(Some(left))?;
        let wanted = piece.len().min(bytes - sound.len());
        match reader.read(&mut piece[..wanted]) {
            Ok(0) => bail!("the program left"),
            Ok(read) => sound.extend_from_slice(&piece[..read]),
            Err(err) if err.kind() == ErrorKind::Interrupted => {}
            Err(err) => return Err(err.into()),
        }
    }
    Ok(sound
        .as_chunks::<2>()
        .0
        .iter()
        .map(|sample| f32::from(i16::from_le_bytes(*sample)) / 32_768.0)
        .collect())
}

#[cfg(test)]
mod tests {
    use std::io::BufRead;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::{self, Receiver};

    use super::*;
    use crate::live::Worker;
    use crate::pauses::recording;
    use crate::transcribe::Transcript;

    const SOON: Duration = Duration::from_secs(2);

    /// Works until it is aborted, or answers at once when `quick`.
    struct Slow {
        quick: AtomicBool,
        aborted: AtomicBool,
        forgot: AtomicBool,
        entered: Mutex<Sender<()>>,
    }

    impl Engine for Slow {
        fn transcribe(&self, _: &[f32], _: &str, _: Option<&str>, _: bool) -> Result<Transcript> {
            let _ = self.entered.lock().unwrap().send(());
            while !self.quick.load(Ordering::SeqCst) {
                if self.aborted.load(Ordering::SeqCst) {
                    bail!("aborted");
                }
                thread::sleep(Duration::from_millis(1));
            }
            Ok(Transcript {
                text: "from Bitforge".into(),
                doubtful: Vec::new(),
                language: "pt".into(),
            })
        }

        fn abort(&self) {
            self.aborted.store(true, Ordering::SeqCst);
        }

        fn clear_abort(&self) {
            self.aborted.store(false, Ordering::SeqCst);
        }

        fn forget(&self) {
            self.forgot.store(true, Ordering::SeqCst);
        }
    }

    struct Lab {
        guests: Arc<Guests<Slow>>,
        entered: Receiver<()>,
        used: Receiver<Command>,
    }

    fn lab(quick: bool) -> Lab {
        let (enter, entered) = mpsc::channel();
        let (send, used) = mpsc::channel();
        let engine = Arc::new(Slow {
            quick: AtomicBool::new(quick),
            aborted: AtomicBool::new(false),
            forgot: AtomicBool::new(false),
            entered: Mutex::new(enter),
        });
        let dictionary = || Dictionary::parse("Bitforge -> Pickforge");
        Lab {
            guests: Arc::new(Guests::new(engine, Arc::default(), dictionary, send)),
            entered,
            used,
        }
    }

    impl Lab {
        /// Asks to be heard, as the socket does once it read the line.
        fn ask(&self, size: usize) -> BufReader<UnixStream> {
            let (ours, theirs) = UnixStream::pair().unwrap();
            self.guests.receive(BufReader::new(ours), &size.to_string());
            theirs.set_read_timeout(Some(SOON)).unwrap();
            BufReader::new(theirs)
        }

        fn speak(&self) -> BufReader<UnixStream> {
            let sound: Vec<u8> = recording(&[(1.0, false), (2.0, true), (0.5, false)])
                .iter()
                .flat_map(|sample| ((sample * 32_768.0) as i16).to_le_bytes())
                .collect();
            let mut program = self.ask(sound.len());
            assert_eq!(state(&mut program)["state"], "ready");
            program.get_mut().write_all(&sound).unwrap();
            program
        }
    }

    fn state(program: &mut BufReader<UnixStream>) -> serde_json::Value {
        let mut line = String::new();
        program.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap()
    }

    #[test]
    fn a_guest_gets_its_text_and_the_engine_forgets_it() {
        let lab = lab(true);
        let heard = state(&mut lab.speak());
        assert_eq!(heard["state"], "heard");
        assert_eq!(heard["text"], "from Pickforge");
        assert_eq!(state(&mut lab.speak())["state"], "heard");
        assert_eq!(lab.used.recv_timeout(SOON).unwrap(), Command::ModelUsed);
        assert!(lab.guests.engine.forgot.load(Ordering::SeqCst));
        assert!(lab.guests.turn.try_lock().is_ok());
    }

    #[test]
    fn a_dictation_stops_the_guest_and_gets_the_engine() {
        let lab = lab(false);
        let mut program = lab.speak();
        lab.entered.recv_timeout(SOON).unwrap();
        let dictating = lab.guests.dictate();
        // Another one is turned away, and the engine is free for the recording.
        assert_eq!(state(&mut lab.ask(2))["state"], "dictating");
        assert_eq!(state(&mut program)["state"], "interrupted");
        lab.guests.engine.quick.store(true, Ordering::SeqCst);
        let audio = recording(&[(1.0, false), (2.0, true), (0.5, false)]);
        let worker = Worker::start(
            Arc::clone(&lab.guests.engine),
            Arc::clone(&lab.guests.turn),
            Session::new(&[]),
            |_| Vec::new(),
            |_| {},
        );
        assert_eq!(worker.finish(audio, &[]).unwrap().text, "from Bitforge");
        lab.used.recv_timeout(SOON).unwrap();
        drop(dictating);
        assert_eq!(state(&mut lab.speak())["state"], "heard");
    }

    #[test]
    fn a_guest_that_leaves_late_does_not_abort_the_dictation() {
        let lab = lab(false);
        let earlier = lab.guests.turn.lock().unwrap();
        let program = lab.speak();
        let _dictating = lab.guests.dictate();
        // The recording holds the engine now, and this program goes away.
        drop(program);
        lab.used.recv_timeout(SOON).unwrap();
        assert!(!lab.guests.engine.aborted.load(Ordering::SeqCst));
        drop(earlier);
    }

    #[test]
    fn a_program_that_hangs_up_ends_its_work() {
        let lab = lab(false);
        let program = lab.speak();
        lab.entered.recv_timeout(SOON).unwrap();
        assert_eq!(state(&mut lab.ask(2))["state"], "busy");
        assert!(!lab.guests.close());
        drop(program);
        lab.used.recv_timeout(SOON).unwrap();
        assert!(lab.guests.turn.try_lock().is_ok());
        // Its thread may still be letting go of the last of it.
        let until = Instant::now() + SOON;
        while !lab.guests.close() {
            assert!(Instant::now() < until);
            thread::yield_now();
        }
        assert_eq!(state(&mut lab.ask(2))["state"], "dictating");
    }

    #[test]
    fn a_restart_waits_for_an_answer_that_is_not_written_yet() {
        let lab = lab(true);
        let answering = lab.guests.answering();
        // The seat is free for the next one, but the daemon may not leave.
        assert_eq!(state(&mut lab.speak())["state"], "heard");
        lab.used.recv_timeout(SOON).unwrap();
        assert!(!lab.guests.close());
        drop(answering);
        let until = Instant::now() + SOON;
        while !lab.guests.close() {
            assert!(Instant::now() < until);
            thread::yield_now();
        }
    }

    #[test]
    fn a_size_that_makes_no_sense_is_refused() {
        let lab = lab(true);
        for size in [0, 3, MAX_BYTES + 2] {
            assert_eq!(state(&mut lab.ask(size))["state"], "refused");
        }
    }
}
