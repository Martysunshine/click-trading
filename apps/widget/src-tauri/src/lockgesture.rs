//! The quick-lock gesture: all three keys pressed together, twice in a row.
//!
//! A pure state machine like [`crate::chords`]: the worker feeds it the pad's key bitmap on
//! every poll, in every mode (normal, widget, trading, locked), and it says when the gesture
//! happened. No device or clock access here, so the timing rules are unit-tested.

use std::time::{Duration, Instant};

use crate::chords::CHORD_WINDOW;

/// All three keys must be down within this long of the first one to count as "together".
/// The same window the combos use, so a lock attempt is never mistaken for a pair combo.
pub const TOGETHER: Duration = CHORD_WINDOW;
/// The second three-key press must come within this long of the first.
pub const AGAIN_WITHIN: Duration = Duration::from_millis(900);

const ALL: u8 = 0b111;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gesture {
    /// All three keys went down together: maybe the first half of the gesture.
    Triple,
    /// The second three-key press in a row: lock, or unlock.
    Toggle,
}

#[derive(Debug, Default)]
pub struct LockGesture {
    /// When the current press began (the first key down after all keys were up).
    started: Option<Instant>,
    /// This press already counted (or was ruled out) as a three-key press.
    counted: bool,
    /// The first three-key press of a possible pair.
    first: Option<Instant>,
}

impl LockGesture {
    /// `down`: keys pressed right now (bit per key). Call on every poll.
    pub fn step(&mut self, down: u8, now: Instant) -> Option<Gesture> {
        if self
            .first
            .is_some_and(|t| now.saturating_duration_since(t) > AGAIN_WITHIN)
        {
            self.first = None;
        }
        if down == 0 {
            self.started = None;
            self.counted = false;
            return None;
        }
        let started = *self.started.get_or_insert(now);
        if down & ALL != ALL || self.counted {
            return None;
        }
        self.counted = true;
        if now.saturating_duration_since(started) > TOGETHER {
            // Rolled onto the third key slowly: an ordinary press, not the gesture.
            return None;
        }
        if self.first.take().is_some() {
            return Some(Gesture::Toggle);
        }
        self.first = Some(now);
        Some(Gesture::Triple)
    }

    /// Forget everything, e.g. after the lock changed by other means.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K1: u8 = 0b001;
    const K2: u8 = 0b010;
    const K3: u8 = 0b100;

    /// Feed a timeline of (milliseconds, keys down), polling every 5 ms; collect what happened.
    fn play(timeline: &[(u64, u8)]) -> Vec<(u64, Gesture)> {
        let t0 = Instant::now();
        let mut g = LockGesture::default();
        let mut out = vec![];
        let end = timeline.last().map_or(0, |x| x.0);
        let (mut down, mut next) = (0, 0);
        for ms in (0..=end).step_by(5) {
            while next < timeline.len() && timeline[next].0 <= ms {
                down = timeline[next].1;
                next += 1;
            }
            if let Some(e) = g.step(down, t0 + Duration::from_millis(ms)) {
                out.push((ms, e));
            }
        }
        out
    }

    #[test]
    fn two_three_key_presses_toggle() {
        let got = play(&[
            (0, ALL),
            (120, 0),
            (400, K1 | K3),
            (420, ALL),
            (520, 0),
            (600, 0),
        ]);
        assert_eq!(got, vec![(0, Gesture::Triple), (420, Gesture::Toggle)]);
    }

    #[test]
    fn the_keys_may_land_a_little_apart() {
        let got = play(&[
            (0, K2),
            (30, K2 | K1),
            (60, ALL),
            (150, 0),
            (300, ALL),
            (400, 0),
        ]);
        assert_eq!(got, vec![(60, Gesture::Triple), (300, Gesture::Toggle)]);
    }

    #[test]
    fn rolling_slowly_onto_the_third_key_is_not_the_gesture() {
        let got = play(&[(0, K1), (300, K1 | K2 | K3), (400, 0), (600, ALL), (700, 0)]);
        // The slow one does not count; the quick one is only a first half.
        assert_eq!(got, vec![(600, Gesture::Triple)]);
    }

    #[test]
    fn the_second_press_must_come_soon_enough() {
        let got = play(&[(0, ALL), (100, 0), (1200, ALL), (1300, 0)]);
        assert_eq!(got, vec![(0, Gesture::Triple), (1200, Gesture::Triple)]);
    }

    #[test]
    fn holding_all_three_counts_once_and_releasing_is_required() {
        // Held for a second: one press. Lifting only one key and pressing it again: no new press.
        let got = play(&[(0, ALL), (500, K1 | K2), (550, ALL), (1000, 0)]);
        assert_eq!(got, vec![(0, Gesture::Triple)]);
    }

    #[test]
    fn single_keys_and_pairs_never_trigger_it() {
        let got = play(&[
            (0, K1),
            (50, 0),
            (100, K1 | K2),
            (150, 0),
            (200, K3),
            (260, 0),
        ]);
        assert!(got.is_empty());
    }

    #[test]
    fn after_a_toggle_a_new_pair_is_needed() {
        let got = play(&[
            (0, ALL),
            (80, 0),
            (200, ALL),
            (280, 0),
            (400, ALL),
            (480, 0),
            (600, 0),
        ]);
        assert_eq!(
            got,
            vec![
                (0, Gesture::Triple),
                (200, Gesture::Toggle),
                (400, Gesture::Triple)
            ]
        );
    }
}
