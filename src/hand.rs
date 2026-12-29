//! A mouse and a keyboard for an extension that may use the whole app: it asks
//! for a click, and for a few frames the app listens to this instead of the
//! real ones. Everything on the screen can be reached that way, except what
//! only you should answer; see `cards::asks_you`.

use std::collections::VecDeque;

use macroquad::prelude::*;
use serde_json::Value;

use crate::keys;
use crate::ui::Pointer;

/// what follows a press may still be on its way in for this long, in seconds
const SETTLE: f32 = 0.45;
/// and then the mouse rests where it is for a moment, so that a picture shows
/// what is under it. A real mouse that moves takes over at once
const RESTS: f32 = 1.0;
/// frames a drag is spread over
const DRAG: usize = 12;

/// who asked for something, and the number on the request
pub type Asker = (String, Option<Value>);

#[derive(Debug, PartialEq)]
enum Step {
    Move(Vec2),
    Press(bool),
    Wheel(f32),
    Key(KeyCode, bool),
    Text(String),
    Wait(f32),
    /// that was all of it
    Tell(Asker),
}

#[derive(Default)]
pub struct Hand {
    steps: VecDeque<Step>,
    pointer: Pointer,
    keys: Vec<KeyCode>,
    /// it has the mouse and the keyboard right now
    holds: bool,
    /// how long the mouse still rests, and where the real one was meanwhile
    rests: f32,
    real: Vec2,
    done: Vec<Asker>,
}

impl Hand {
    pub fn click(&mut self, at: Vec2, to: Option<Vec2>, by: Asker) {
        self.steps.extend([Step::Move(at), Step::Press(true)]);
        if let Some(to) = to {
            self.steps.extend((1..=DRAG).map(|i| Step::Move(at.lerp(to, i as f32 / DRAG as f32))));
        }
        self.steps.push_back(Step::Press(false));
        self.finish(by);
    }

    pub fn point(&mut self, at: Vec2, by: Asker) {
        self.steps.push_back(Step::Move(at));
        self.finish(by);
    }

    /// `down` is how many points further down the page to look
    pub fn scroll(&mut self, at: Vec2, down: f32, by: Asker) {
        self.steps.extend([Step::Move(at), Step::Wheel(-down)]);
        self.finish(by);
    }

    pub fn write(&mut self, text: String, by: Asker) {
        self.steps.push_back(Step::Text(text));
        self.finish(by);
    }

    pub fn press(&mut self, key: KeyCode, by: Asker) {
        self.steps.extend([Step::Key(key, true), Step::Key(key, false)]);
        self.finish(by);
    }

    fn finish(&mut self, by: Asker) {
        self.steps.extend([Step::Wait(SETTLE), Step::Tell(by)]);
    }

    /// once a frame: what the mouse is doing, for the app
    pub fn take(&mut self, real: Pointer, dt: f32) -> Pointer {
        self.pointer.wheel = 0.0;
        while let Some(Step::Tell(_)) = self.steps.front() {
            let Some(Step::Tell(by)) = self.steps.pop_front() else { break };
            self.done.push(by);
        }
        if self.steps.is_empty() {
            if std::mem::take(&mut self.holds) {
                keys::let_go();
                (self.rests, self.real) = (RESTS, real.at);
            }
            self.rests -= dt;
            let resting = self.rests > 0.0 && real.at == self.real && !real.down && real.wheel == 0.0;
            if !resting {
                self.rests = 0.0;
                return real;
            }
            return Pointer { at: self.pointer.at, ..real };
        }
        self.holds = true;
        let mut letters = String::new();
        // one thing a frame, so that a press and its release are never one
        match self.steps.pop_front() {
            Some(Step::Move(at)) => self.pointer.at = at,
            Some(Step::Press(down)) => self.pointer.down = down,
            Some(Step::Wheel(by)) => self.pointer.wheel = by,
            Some(Step::Key(key, true)) => self.keys.push(key),
            Some(Step::Key(key, false)) => self.keys.retain(|k| *k != key),
            Some(Step::Text(text)) => letters = text,
            Some(Step::Wait(left)) if left > dt => self.steps.push_front(Step::Wait(left - dt)),
            _ => {}
        }
        keys::play(self.keys.clone(), letters);
        self.pointer
    }

    /// those whose wish has been carried out since last time
    pub fn done(&mut self) -> Vec<Asker> {
        std::mem::take(&mut self.done)
    }

    /// Let go of everything at once; returns those who won't get what they
    /// asked for.
    pub fn stop(&mut self) -> Vec<Asker> {
        (self.pointer.down, self.keys, self.rests) = (false, Vec::new(), 0.0);
        let left = std::mem::take(&mut self.steps);
        left.into_iter().filter_map(|step| if let Step::Tell(by) = step { Some(by) } else { None }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_is_a_move_a_press_and_a_release() {
        let mut hand = Hand::default();
        let real = Pointer { at: vec2(1.0, 1.0), ..Default::default() };
        assert_eq!(hand.take(real, 0.1).at, real.at);
        hand.click(vec2(30.0, 40.0), None, ("a".into(), None));
        let seen: Vec<_> = (0..3).map(|_| hand.take(real, 0.1)).map(|p| (p.at.x, p.down)).collect();
        assert_eq!(seen, [(30.0, false), (30.0, true), (30.0, false)]);
        // it stays there until what it pressed has had time to show
        assert!(hand.done().is_empty() && hand.take(real, 0.1).at.x == 30.0);
        let back = (0..20).find(|_| hand.take(real, 0.1).at == real.at);
        assert!(back.is_some() && hand.done().len() == 1);
    }

    #[test]
    fn a_real_mouse_takes_over_at_once() {
        let mut hand = Hand::default();
        let real = Pointer::default();
        hand.point(vec2(30.0, 40.0), ("a".into(), None));
        while hand.done().is_empty() {
            hand.take(real, 0.1);
        }
        assert_eq!(hand.take(real, 0.1).at.x, 30.0, "it rests there for the picture");
        let moved = Pointer { at: vec2(2.0, 0.0), ..real };
        assert!(hand.take(moved, 0.1).at == moved.at && hand.take(moved, 0.1).at == moved.at);
    }

    #[test]
    fn it_can_be_stopped_with_the_button_down() {
        let mut hand = Hand::default();
        let real = Pointer::default();
        hand.click(vec2(5.0, 5.0), Some(vec2(50.0, 5.0)), ("a".into(), None));
        (0..4).for_each(|_| _ = hand.take(real, 0.1));
        assert_eq!(hand.stop(), [("a".to_string(), None)]);
        assert!(!hand.take(real, 0.1).down && hand.done().is_empty());
    }
}
