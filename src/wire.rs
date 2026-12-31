//! The music played by a piano of your own: what the computer would sound goes
//! down the cable to it instead. The notes are handed over by the thread that
//! makes the sound, which must never wait for anyone, so another one carries
//! them and lets each go at the moment it is due.

use std::collections::VecDeque;
use std::sync::mpsc::{channel, sync_channel, Receiver, RecvTimeoutError, SyncSender};
use std::time::{Duration, Instant};

const NAME: &str = "utakey";

/// a message, and when it is to be there
type Due = (Instant, [u8; 3]);

/// The way to a piano. All it plays is on its first channel, since many listen
/// to no other.
pub struct Wire {
    to: SyncSender<Due>,
    /// the keys that each of our own channels has down. They share the keys
    /// over there, so one that lets go mustn't cut off another
    down: Box<[u128; 16]>,
}

impl Wire {
    /// Connect to the piano of this name.
    pub fn connect(name: &str) -> Result<Wire, String> {
        let (to, from) = sync_channel(4096);
        let (ready, answer) = channel();
        let name = name.to_string();
        let carries = move || match open(&name) {
            Ok(mut piano) => {
                let _ = ready.send(Ok(()));
                carry(from, |message| _ = piano.send(message));
            }
            Err(why) => _ = ready.send(Err(why)),
        };
        std::thread::Builder::new().name("utakey-wire".into()).spawn(carries).map_err(|e| e.to_string())?;
        answer.recv_timeout(Duration::from_secs(3)).map_err(|_| "it didn't answer".to_string())??;
        Ok(Wire::into(to))
    }

    fn into(to: SyncSender<Due>) -> Wire {
        Wire { to, down: Box::new([0; 16]) }
    }

    /// what doesn't fit is lost, which is better than a sound that stops
    fn send(&self, at: Instant, message: [u8; 3]) {
        let _ = self.to.try_send((at, message));
    }

    pub fn note_on(&mut self, channel: i32, pitch: i32, vel: i32, at: Instant) {
        self.down[channel as usize & 15] |= 1 << (pitch & 127);
        self.send(at, [0x90, (pitch & 127) as u8, vel.clamp(1, 127) as u8]);
    }

    pub fn note_off(&mut self, channel: i32, pitch: i32, at: Instant) {
        let key = 1u128 << (pitch & 127);
        let ours = &mut self.down[channel as usize & 15];
        if *ours & key == 0 {
            return;
        }
        *ours &= !key;
        if self.down.iter().all(|others| others & key == 0) {
            self.send(at, [0x80, (pitch & 127) as u8, 0]);
        }
    }

    pub fn release_channel(&mut self, channel: i32, at: Instant) {
        let ours = self.down[channel as usize & 15];
        (0..128).filter(|pitch| ours >> pitch & 1 == 1).for_each(|pitch| self.note_off(channel, pitch, at));
    }

    pub fn release_all(&mut self, at: Instant) {
        (0..16).for_each(|channel| self.release_channel(channel, at));
    }
}

/// Send each message when it is due, until nobody has any more. Then every key
/// is let go of, whatever became of the one who struck it.
fn carry(from: Receiver<Due>, mut send: impl FnMut(&[u8])) {
    let mut waiting: VecDeque<Due> = VecDeque::new();
    let mut down = 0u128;
    loop {
        let got = match waiting.front() {
            None => from.recv().map_err(|_| RecvTimeoutError::Disconnected),
            Some((at, _)) => from.recv_timeout(nap(at.saturating_duration_since(Instant::now()))),
        };
        match got {
            // what you play yourself is due sooner than the song is
            Ok(due) => {
                let place = waiting.partition_point(|(at, _)| *at <= due.0);
                waiting.insert(place, due);
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        while let Some((_, message)) = waiting.front().copied().filter(|(at, _)| *at <= Instant::now()) {
            waiting.pop_front();
            let key = 1u128 << (message[1] & 127);
            down = if message[0] == 0x90 { down | key } else { down & !key };
            send(&message);
        }
    }
    for pitch in (0..128u8).filter(|pitch| down >> pitch & 1 == 1) {
        send(&[0x80, pitch, 0]);
    }
    // the pedal up, and everything off, for one that lost count
    send(&[0xB0, 64, 0]);
    send(&[0xB0, 123, 0]);
}

/// How long to sleep with this much left. A system that saves power wakes us a
/// good while after a long sleep, but only just after a short one.
fn nap(left: Duration) -> Duration {
    const NEAR: Duration = Duration::from_millis(15);
    if left > NEAR { left - NEAR } else { left.min(Duration::from_millis(1)) }
}

fn open(name: &str) -> Result<midir::MidiOutputConnection, String> {
    let output = midir::MidiOutput::new(NAME).map_err(|e| e.to_string())?;
    let port = output.ports().into_iter().find(|port| output.port_name(port).is_ok_and(|n| n == name)).ok_or("it is gone")?;
    output.connect(&port, "utakey-out").map_err(|e| e.to_string())
}

/// everything there is to send notes to
#[derive(Default)]
pub struct Outlets {
    /// kept, since asking the system who is there takes one
    asker: Option<midir::MidiOutput>,
}

impl Outlets {
    pub fn names(&mut self) -> Vec<String> {
        if self.asker.is_none() {
            self.asker = midir::MidiOutput::new(NAME).ok();
        }
        let Some(asker) = &self.asker else { return Vec::new() };
        let mut names: Vec<String> = asker.ports().iter().filter_map(|port| asker.port_name(port).ok()).collect();
        // on Linux our own ways in are among them, and one that leads nowhere
        names.retain(|name| !name.contains(NAME) && !name.starts_with("Midi Through"));
        names
    }
}

/// Are the way in and the way out of these names two ends of the same piano?
/// Each system names them a little differently.
pub fn same_piano(one: &str, other: &str) -> bool {
    let plain = |name: &str| {
        let words = name.to_lowercase();
        let words = words.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty() && w.parse::<u32>().is_err());
        words.filter(|w| !["midi", "in", "out", "input", "output", "port"].contains(w)).collect::<Vec<_>>().join(" ")
    };
    one == other || plain(one) == plain(other) && !plain(one).is_empty()
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// a wire that leads to a test
    pub fn loose() -> (Wire, Receiver<Due>) {
        let (to, from) = sync_channel(4096);
        (Wire::into(to), from)
    }

    fn sent(from: &Receiver<Due>) -> Vec<[u8; 3]> {
        from.try_iter().map(|(_, message)| message).collect()
    }

    #[test]
    fn two_hands_on_one_key_let_go_of_it_together() {
        let (mut wire, from) = loose();
        let now = Instant::now();
        wire.note_on(0, 60, 80, now);
        wire.note_on(1, 60, 90, now);
        wire.note_off(0, 60, now);
        assert_eq!(sent(&from), [[0x90, 60, 80], [0x90, 60, 90]], "the other hand still holds it");
        wire.note_off(1, 60, now);
        wire.note_off(1, 60, now);
        assert_eq!(sent(&from), [[0x80, 60, 0]], "and once is enough");
        wire.note_on(0, 60, 0, now);
        wire.note_on(1, 64, 200, now);
        wire.release_channel(1, now);
        assert_eq!(sent(&from), [[0x90, 60, 1], [0x90, 64, 127], [0x80, 64, 0]]);
        wire.release_all(now);
        assert_eq!(sent(&from), [[0x80, 60, 0]]);
    }

    #[test]
    fn everything_is_there_when_it_is_due() {
        let (mut wire, from) = loose();
        let start = Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        wire.note_on(0, 60, 80, after(40));
        wire.note_on(0, 64, 80, after(60));
        // struck by hand, before what was handed over earlier
        wire.note_on(2, 72, 80, after(20));
        let got = std::thread::spawn(move || {
            let mut got = Vec::new();
            carry(from, |message| got.push((start.elapsed().as_millis() as u64, message.to_vec())));
            got
        });
        std::thread::sleep(Duration::from_millis(100));
        drop(wire);
        let got = got.join().unwrap();
        let notes: Vec<u8> = got.iter().take(3).map(|(_, message)| message[1]).collect();
        assert_eq!(notes, [72, 60, 64]);
        for ((at, _), due) in got.iter().zip([20, 40, 60]) {
            assert!((due..due + 15).contains(at), "due after {due} and there after {at}");
        }
        // nothing is left sounding once it is unplugged
        let end: Vec<_> = got[3..].iter().map(|(_, message)| message.clone()).collect();
        assert_eq!(end, [vec![0x80, 60, 0], vec![0x80, 64, 0], vec![0x80, 72, 0], vec![0xB0, 64, 0], vec![0xB0, 123, 0]]);
    }

    #[test]
    fn a_piano_is_known_from_both_ends() {
        assert!(same_piano("Digital Piano", "Digital Piano"));
        assert!(same_piano("Digital Piano MIDI IN", "Digital Piano MIDI OUT"));
        assert!(same_piano("Digital Piano:Digital Piano MIDI 1 20:0", "Digital Piano:Digital Piano MIDI 1 20:1"));
        assert!(!same_piano("Digital Piano", "Small Keys"));
        assert!(!same_piano("MIDI 1", "MIDI 2"));
    }
}
