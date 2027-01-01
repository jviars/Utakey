//! What you play, wherever that is: it is heard, remembered for a while, and
//! passed on to whoever follows it.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use macroquad::prelude::miniquad;

use super::{App, Screen};
use crate::events::AppEvent;
use crate::input::{Act, Arrived, Dial, Input, Plugged};
use crate::reverb::Room;
use crate::wire::Wire;

/// how your hands and feet are right now
pub struct Hands {
    /// the keys that are down, and how hard they were struck
    pub keys: BTreeMap<u8, u8>,
    pub pedal: u8,
    pub sostenuto: bool,
    pub soft: u8,
    /// how far open the swell is, once there is one
    pub expression: Option<u8>,
    /// when a dial was turned last: they are turned in many small steps, and
    /// not each of them is worth writing to disk
    pub(super) turned: f64,
}

impl Default for Hands {
    fn default() -> Self {
        Hands { keys: BTreeMap::new(), pedal: 0, sostenuto: false, soft: 0, expression: None, turned: 0.0 }
    }
}

/// this much of what you play is remembered
const REMEMBERED: Duration = Duration::from_secs(15 * 60);
/// and after this long without a note, you began something new
const SILENCE: Duration = Duration::from_secs(20);

/// Everything you played in the last minutes, whether or not it was being
/// recorded: the best ones never are.
#[derive(Default)]
pub struct Memory {
    events: VecDeque<(Instant, Input)>,
    /// how many were there before those
    gone: usize,
}

impl Memory {
    fn hear(&mut self, input: Input, at: Instant) {
        if matches!(input, Input::Do(_) | Input::Volume(_)) {
            return;
        }
        // two keyboards may be a hair apart
        let at = self.events.back().map_or(at, |last| last.0.max(at));
        self.events.push_back((at, input));
        while self.events.front().is_some_and(|first| at.duration_since(first.0) > REMEMBERED) {
            self.events.pop_front();
            self.gone += 1;
        }
    }

    /// how many there have ever been
    pub fn count(&self) -> usize {
        self.gone + self.events.len()
    }

    /// those after the first so many
    pub fn after(&self, count: usize) -> impl Iterator<Item = (Instant, Input)> + '_ {
        self.events.iter().skip(count.saturating_sub(self.gone)).copied()
    }

    /// when keys went down after the first so many
    pub fn struck_after(&self, count: usize) -> Vec<Instant> {
        self.after(count).filter(|(_, input)| matches!(input, Input::Key(note) if note.on)).map(|(at, _)| at).collect()
    }

    /// has anything been played?
    pub fn has_music(&self) -> bool {
        self.events.iter().rev().any(|(_, input)| matches!(input, Input::Key(note) if note.on))
    }

    /// What you played last: everything since you were silent for a while.
    pub fn last(&self) -> Vec<(Instant, Input)> {
        let (mut from, mut before) = (self.events.len(), None::<Instant>);
        for (i, (at, input)) in self.events.iter().enumerate().rev() {
            if before.is_some_and(|before| before.duration_since(*at) > SILENCE) {
                break;
            }
            if matches!(input, Input::Key(_)) {
                before = Some(*at);
            }
            if before.is_some() {
                from = i;
            }
        }
        let played: Vec<_> = self.events.iter().skip(from).copied().collect();
        // a foot on a pedal alone is no music
        if played.iter().any(|(_, input)| matches!(input, Input::Key(note) if note.on)) { played } else { Vec::new() }
    }
}

/// a keyboard may be plugged in at any time, so we look this often, in seconds
const LOOK: f64 = 2.0;

impl App {
    /// is what you play to be heard?
    pub fn listens(&self) -> bool {
        self.screen == Screen::Player || self.place.is_some() || self.panels.any(Screen::Library)
    }

    /// Once a frame: the keyboards are taken as you set them up, and new ones
    /// are found.
    pub fn follow_keyboards(&mut self) {
        self.input.set_aloud(self.listens());
        self.input.set_contrary(self.settings.contrary_pedal);
        self.input.set_touch(self.settings.touch);
        self.input.set_roles(&self.settings.controls);
        let now = miniquad::date::now();
        if now - self.looked_at < LOOK || crate::harness::is_running() {
            return;
        }
        let first = self.looked_at == 0.0;
        self.looked_at = now;
        let told = self.follow_outside();
        let Plugged { came, went, .. } = self.input.follow(self.settings.input_device.as_deref());
        if first {
            return;
        }
        if told {
            // the same piano most likely, and that said more
        } else if let Some(name) = came.first() {
            self.say(crate::say!("“{name}” is connected", name = name));
        } else if let Some(name) = went.first() {
            self.say(crate::say!("“{name}” is gone", name = name));
        }
        if !came.is_empty() || !went.is_empty() {
            self.look_for_devices();
        }
    }

    /// Listen to this keyboard only, or to every one of them. False if it is
    /// there and doesn't answer.
    pub fn choose_keyboard(&mut self, name: Option<String>) -> bool {
        self.input.ask_again();
        let news = self.input.follow(name.as_deref());
        if name.as_ref().is_some_and(|name| news.mute.contains(name)) {
            self.input.follow(self.settings.input_device.as_deref());
            return false;
        }
        self.settings.input_device = name;
        self.unsaved = true;
        true
    }

    // ---- a piano that plays the music ----

    /// Send the music to this piano, or keep it here. False if it doesn't answer.
    pub fn play_through(&mut self, name: Option<String>) -> bool {
        self.outside_mute = false;
        if let Some(name) = &name {
            let there = self.outlets.names().contains(name);
            if there && !self.plug_in(name) {
                return false;
            }
        } else {
            self.unplug();
        }
        self.settings.sound_device = name;
        self.unsaved = true;
        true
    }

    /// Light up the keys of this keyboard, or of none. False if it doesn't answer.
    pub fn light_up(&mut self, name: Option<String>) -> bool {
        let index = self.devices.lights.iter().find(|d| Some(&d.name) == name.as_ref()).map(|d| d.index);
        // a key that is lit is a note to it, and would sound among the music
        if name.is_some() && name == self.settings.sound_device {
            self.play_through(None);
        }
        let Ok(name) = self.lights.connect(index) else { return false };
        self.settings.output_device = name;
        self.unsaved = true;
        true
    }

    fn plug_in(&mut self, name: &str) -> bool {
        // a picture needs no sound
        if crate::harness::is_running() {
            return true;
        }
        let Ok(wire) = Wire::connect(name) else { return false };
        if self.lights.connected_name.as_deref() == Some(name) {
            let _ = self.lights.connect(None);
            self.settings.output_device = None;
        }
        self.audio.set_wire(Some(wire));
        self.input.set_outside(Some(name.to_string()));
        self.outside = Some(name.to_string());
        true
    }

    fn unplug(&mut self) {
        if self.outside.take().is_some() {
            self.audio.set_wire(None);
            self.input.set_outside(None);
        }
    }

    /// It may be switched off and on again at any time, and until then the music
    /// plays here. True if there was something to say about it.
    fn follow_outside(&mut self) -> bool {
        self.audio.drop_old_wires();
        let Some(wanted) = self.settings.sound_device.clone() else { return false };
        let there = self.outlets.names().contains(&wanted);
        match &self.outside {
            Some(name) if !there => {
                self.say(crate::say!("“{name}” is gone, so the music plays on this computer", name = name));
                self.unplug();
            }
            None if there && !self.outside_mute => {
                if self.plug_in(&wanted) {
                    self.say(crate::say!("The music plays on “{wanted}”", wanted = wanted));
                } else {
                    self.outside_mute = true;
                    self.say(crate::say!("“{wanted}” didn't answer, so the music plays on this computer", wanted = wanted));
                }
            }
            _ => {
                self.outside_mute &= there;
                return false;
            }
        }
        true
    }

    /// the room the piano stands in, and how much of it is heard
    pub fn room_now(&self) -> (Room, f32) {
        // where there is no piece, none asks for anything
        if self.place.is_some() { (self.settings.room, self.settings.reverb) } else { self.settings.reverb_for(&self.song.score.asks) }
    }

    /// has everything you turn come to rest?
    pub fn at_rest(&self) -> bool {
        miniquad::date::now() - self.hands.turned > 1.0
    }

    /// what you play is heard at once, and followed by whoever asked to
    pub(super) fn sound_and_tell(&mut self, arrived: Arrived) {
        let event = arrived.input;
        self.memory.hear(event, arrived.at);
        if !arrived.sounded {
            self.audio.fingers().play(event);
        }
        match event {
            Input::Key(note) if note.on => _ = self.hands.keys.insert(note.pitch, note.vel),
            Input::Key(note) => _ = self.hands.keys.remove(&note.pitch),
            Input::Pedal(down) => self.hands.pedal = down,
            Input::Sostenuto(down) => self.hands.sostenuto = down,
            Input::Soft(down) => self.hands.soft = down,
            Input::Dial(Dial::Expression, open) => self.hands.expression = Some(open),
            Input::Dial(Dial::Modulation, _) | Input::Bend(_) => {}
            Input::Volume(value) => {
                self.settings.volume = value as f32 / 127.0;
                self.audio.set_volume(self.settings.volume);
                self.hands.turned = miniquad::date::now();
                self.unsaved = true;
            }
            Input::Do(act) => self.button(act),
        }
        if self.host.follows_keys() {
            self.bus.emit(&match event {
                Input::Pedal(down) => AppEvent::Pedal { down: down >= 64 },
                Input::Key(note) if note.on => AppEvent::KeyDown { pitch: note.pitch, velocity: note.vel as f32 / 127.0 },
                Input::Key(note) => AppEvent::KeyUp { pitch: note.pitch },
                _ => return,
            });
        }
    }

    /// a button of your keyboard was pressed
    fn button(&mut self, act: Act) {
        match act {
            Act::Next => self.other_piano(1),
            Act::Previous => self.other_piano(-1),
            // the others are about the music, and here is none
            _ if self.screen == Screen::Library && !self.is_lent() => {}
            Act::Record if self.is_lent() => self.record_song(),
            Act::PlayPause if self.is_playing() => self.pause(),
            Act::PlayPause | Act::Play => self.play(),
            Act::Stop => self.pause(),
            Act::Record => self.toggle_recording(),
        }
    }

    /// the piano that comes after this one in the list, or before it
    pub fn other_piano(&mut self, by: i32) {
        let sounds = &self.registry.sounds;
        let at = sounds.iter().position(|s| s.id == self.settings.sound_id).unwrap_or(0) as i32;
        let next = (at + by).rem_euclid(sounds.len().max(1) as i32) as usize;
        if let Some(sound) = sounds.get(next).filter(|_| sounds.len() > 1) {
            self.settings.sound_id = sound.id.clone();
            self.unsaved = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::InputNote;

    #[test]
    fn what_you_played_last_is_remembered() {
        let start = Instant::now();
        let mut memory = Memory::default();
        let mut hear = |at: u64, input| memory.hear(input, start + Duration::from_secs(at));
        let key = |pitch, on| Input::Key(InputNote { pitch, vel: 80, on });
        hear(0, key(60, true));
        hear(1, key(60, false));
        hear(30, Input::Pedal(127));
        hear(31, key(64, true));
        hear(45, key(64, false));
        hear(46, Input::Pedal(0));
        hear(47, Input::Volume(3));
        assert_eq!((memory.count(), memory.last().len(), memory.after(4).count()), (6, 4, 2));
        // much later the first ones are forgotten, and the count goes on
        memory.hear(key(67, true), start + REMEMBERED + Duration::from_secs(20));
        assert_eq!((memory.count(), memory.events.len(), memory.after(6).count()), (7, 5, 1));
        assert_eq!(memory.last().len(), 1);
        assert!(Memory::default().last().is_empty());
    }
}
