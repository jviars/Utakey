//! Three buttons at the right end of the top row, where the system draws no
//! title bar: to put the window away, to fill the screen with it and to close
//! it. Here is where they are; the system says what the mouse does with them.

/// how wide the place of each is. They reach up to the top edge, and the last
/// one to the right one, so that a mouse thrown into the corner closes.
const WIDE: f32 = 42.0;
/// from the middle of the last one to the edge of the window
const END: f32 = 31.0;
/// How much of the right end of the top row is theirs
pub const TAKE: f32 = END + WIDE * 2.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Button {
    Minimise,
    Maximise,
    Close,
}

/// what there is to see of them right now
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Buttons {
    /// the one the mouse is on
    pub over: Option<Button>,
    /// and is it pressed?
    pub held: bool,
    /// the window has the whole screen, but for the taskbar
    pub large: bool,
}

impl Button {
    pub const ALL: [Button; 3] = [Button::Minimise, Button::Maximise, Button::Close];

    /// its middle, in a window this wide
    pub fn middle(self, wide: f32) -> f32 {
        wide - END - WIDE * (Button::Close as i32 - self as i32) as f32
    }

    /// which one is here, in a row this tall?
    pub fn at(x: f32, y: f32, wide: f32, tall: f32) -> Option<Button> {
        if y >= tall || x >= wide {
            return None;
        }
        Button::ALL.into_iter().rev().find(|button| x >= button.middle(wide) - WIDE / 2.0).filter(|_| x >= wide - TAKE)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mouse_thrown_into_the_corner_closes() {
        let at = |x, y| Button::at(x, y, 1440.0, 64.0);
        assert_eq!((at(1439.9, 0.0), at(1439.9, 63.0), at(1439.9, 64.0), at(1440.0, 0.0)), (Some(Button::Close), Some(Button::Close), None, None));
        for button in Button::ALL {
            assert_eq!(at(button.middle(1440.0), 32.0), Some(button));
            assert_eq!(at(button.middle(1440.0) - WIDE / 2.0, 32.0), Some(button), "there is nothing between them");
        }
        assert_eq!((at(1440.0 - TAKE, 32.0), at(1440.0 - TAKE - 0.1, 32.0)), (Some(Button::Minimise), None));
    }
}
