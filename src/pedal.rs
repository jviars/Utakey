//! How the dampers of a piano follow the foot. They don't leave the strings all
//! at once: a little way down they brush them, further down they hardly do. A
//! file and your own pedal are both read this way.

/// Where the sustain pedal of a piano begins to matter, and from where on it
/// holds everything. Between those the dampers touch the strings a little.
pub const TOUCHES: u8 = 24;
pub const HOLDS: u8 = 80;

/// where the foot goes, and when, in seconds: 0 up to 127 all the way down
pub type Foot = Vec<(f32, u8)>;

/// how far the dampers are off the strings, 0 to 1
pub fn lifted(down: u8) -> f32 {
    (down.max(TOUCHES) - TOUCHES).min(HOLDS - TOUCHES) as f32 / (HOLDS - TOUCHES) as f32
}

/// how far down the foot is for them to be this far off
pub fn down_for(lifted: f32) -> u8 {
    TOUCHES + (lifted.clamp(0.0, 1.0) * (HOLDS - TOUCHES) as f32).round() as u8
}

/// how long a note sounds on after its key, in seconds, with the pedal this far
/// down. Nothing where it holds for as long as it is down
pub fn rings_for(down: u8) -> Option<f32> {
    (down < HOLDS).then(|| if down < TOUCHES { 0.0 } else { 0.12 * 30f32.powf(lifted(down)) })
}

/// Until when a note sounds whose key comes up at `up`, with the foot going
/// where `foot` says. At `end` it is over in any case.
pub fn rings_until(foot: &[(f32, u8)], up: f32, end: f32) -> f32 {
    let next = foot.partition_point(|(at, _)| *at <= up);
    let mut down = if next == 0 { 0 } else { foot[next - 1].1 };
    // how much of the note is left, and when
    let (mut left, mut now) = (1.0f32, up);
    for (at, then) in foot[next..].iter().copied().chain([(end, 0)]) {
        if let Some(rings) = rings_for(down) {
            let over = now + rings * left;
            if over <= at || rings == 0.0 {
                return over.min(end.max(up));
            }
            left -= (at - now) / rings;
        }
        (now, down) = (at.max(now), then);
    }
    end.max(up)
}

/// A foot that is this far down from here to there, and here to there. Between
/// two of those the dampers have a moment to do their work.
pub fn steps(mut spans: Vec<(f32, f32)>, down: u8) -> Foot {
    const MOMENT: f32 = 0.05;
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out = Foot::new();
    for (from, to) in spans {
        let last = out.last().map_or(f32::NEG_INFINITY, |last| last.0);
        let from = if from < last { last } else { from.max(last + MOMENT) };
        if from >= to {
            continue;
        }
        // one that began before the last was over goes on from it
        if from == last {
            out.pop();
        } else {
            out.push((from, down));
        }
        out.push((to, 0));
    }
    out
}

/// a foot that only knows up and down
pub fn all_or_nothing(foot: &[(f32, u8)]) -> Foot {
    let mut out = Foot::new();
    for (at, down) in foot {
        let down = if *down >= 64 { 127 } else { 0 };
        if out.last().map_or(0, |last| last.1) != down {
            out.push((*at, down));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_note_sounds_until_the_foot_lets_it_go() {
        let foot = [(1.0, 127), (3.0, 0), (5.0, 100)];
        assert_eq!(rings_until(&foot, 0.5, 9.0), 0.5, "the pedal isn't down yet");
        assert_eq!(rings_until(&foot, 1.0, 9.0), 3.0);
        assert_eq!(rings_until(&foot, 2.0, 9.0), 3.0);
        assert_eq!(rings_until(&foot, 3.0, 9.0), 3.0);
        assert_eq!(rings_until(&foot, 6.0, 9.0), 9.0, "it is never let go");
        assert_eq!(rings_until(&[], 2.0, 9.0), 2.0);
    }

    #[test]
    fn halfway_down_it_dies_away_and_more_of_it_is_left_further_down() {
        let after = |down| rings_until(&[(0.0, down)], 1.0, 100.0) - 1.0;
        assert!(after(20) == 0.0 && after(30) < 0.3 && (0.6..1.4).contains(&after(55)) && after(80) == 99.0);
        // half of it is gone when the foot goes down again, and then it stays
        let half = rings_for(52).unwrap() / 2.0;
        assert_eq!(rings_until(&[(0.0, 52), (1.0 + half, 127), (4.0, 0)], 1.0, 9.0), 4.0);
        // or comes up halfway, and it has only half its time left there
        let over = rings_until(&[(0.0, 66), (1.0 + rings_for(66).unwrap() / 2.0, 40)], 1.0, 9.0);
        assert!((over - 1.0 - (rings_for(66).unwrap() + rings_for(40).unwrap()) / 2.0).abs() < 0.001);
    }

    #[test]
    fn a_foot_goes_up_before_it_goes_down_again() {
        assert_eq!(steps(vec![(4.0, 6.0), (0.0, 2.0), (2.0, 3.0)], 90), [(0.0, 90), (2.0, 0), (2.05, 90), (3.0, 0), (4.0, 90), (6.0, 0)]);
        assert_eq!(steps(vec![(0.0, 2.0), (1.0, 3.0), (1.5, 2.5)], 90), [(0.0, 90), (3.0, 0)], "two at once are one");
    }

    #[test]
    fn a_plain_foot_is_up_or_down() {
        assert_eq!(all_or_nothing(&[(0.0, 10), (1.0, 60), (2.0, 64), (3.0, 90), (4.0, 63), (5.0, 0)]), [(2.0, 127), (4.0, 0)]);
        assert_eq!((lifted(0), lifted(52), lifted(127)), (0.0, 0.5, 1.0));
        assert_eq!((down_for(0.0), down_for(0.5), down_for(1.0)), (TOUCHES, 52, HOLDS));
    }
}
