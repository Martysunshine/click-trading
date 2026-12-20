//! Which keys count as pressed together, and when a held key repeats.
//!
//! A pure state machine: the worker feeds it the pad's key bitmap on every poll and it answers
//! with the press to perform. No device or clock access here, so the rules are unit-tested.
//!
//! Rules:
//! - A key that is part of no combo fires the moment it goes down (no added delay).
//! - A key that could still become a combo waits up to [`CHORD_WINDOW`] for the other key(s);
//!   it fires early if it is released first, or as soon as nothing bigger can form.
//! - A press fires once. Keys still held from it are ignored until released, but other keys
//!   pressed meanwhile are new presses (fast rolling from one key to the next loses nothing).
//! - One key held on its own repeats after [`REPEAT_DELAY`], like a keyboard key.

use std::time::{Duration, Instant};

/// Keys pressed within this window count as pressed together.
pub const CHORD_WINDOW: Duration = Duration::from_millis(100);
/// A key held on its own starts repeating after this long...
pub const REPEAT_DELAY: Duration = Duration::from_millis(450);
/// ...and then repeats this often.
pub const REPEAT_EVERY: Duration = Duration::from_millis(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// These keys went down: one key, or several together.
    Down(u8),
    /// This single key is still held: repeat it, if its action is one that repeats.
    Repeat(u8),
}

#[derive(Debug, Default)]
pub struct Chords {
    /// Keys of a press that is still gathering.
    pending: u8,
    since: Option<Instant>,
    /// Keys whose press was already handled and that are still down.
    spent: u8,
    /// A single key being held, and when it repeats next.
    held: Option<(u8, Instant)>,
}

impl Chords {
    /// Start over. Keys that are down right now do nothing until they are released, so a key
    /// held across a mode change (trading mode ending, a setting changing) never fires late.
    pub fn reset(&mut self, down: u8) {
        *self = Self {
            spent: down,
            ..Self::default()
        };
    }

    /// `down`: keys pressed right now (bit per key). `combos`: the key sets that have a combo
    /// action. Returns at most one press per call; call it on every poll.
    pub fn step(&mut self, down: u8, now: Instant, combos: &[u8]) -> Option<Press> {
        self.spent &= down;
        if self.held.is_some_and(|(mask, _)| down != mask) {
            self.held = None;
        }

        let fresh = down & !self.spent & !self.pending;
        if fresh != 0 {
            if self.pending == 0 {
                self.since = Some(now);
            }
            self.pending |= fresh;
        }

        if self.pending == 0 {
            if let Some((mask, at)) = self.held {
                if now >= at {
                    self.held = Some((mask, now + REPEAT_EVERY));
                    return Some(Press::Repeat(mask));
                }
            }
            return None;
        }

        let since = self.since.unwrap_or(now);
        let lifted = self.pending & !down != 0;
        // Could a key that is still free turn this press into a (bigger) combo?
        let pending = self.pending;
        let spent = self.spent;
        let can_grow = combos
            .iter()
            .any(|&c| c != pending && c & pending == pending && (c & !pending) & spent == 0);
        if can_grow && !lifted && now.saturating_duration_since(since) < CHORD_WINDOW {
            return None;
        }

        self.pending = 0;
        self.since = None;
        self.spent |= pending & down;
        self.held =
            (pending.count_ones() == 1 && down == pending).then(|| (pending, now + REPEAT_DELAY));
        Some(Press::Down(pending))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const K1: u8 = 0b001;
    const K2: u8 = 0b010;
    const K3: u8 = 0b100;

    /// Feed a timeline of (milliseconds, keys down) and collect what fired, with the time.
    fn play(combos: &[u8], timeline: &[(u64, u8)]) -> Vec<(u64, Press)> {
        let t0 = Instant::now();
        let mut c = Chords::default();
        let mut out = vec![];
        let end = timeline.last().map_or(0, |x| x.0);
        let mut down = 0;
        let mut next = 0;
        // Poll every 5 ms, like the worker does (it polls every ~8 ms).
        for ms in (0..=end).step_by(5) {
            while next < timeline.len() && timeline[next].0 <= ms {
                down = timeline[next].1;
                next += 1;
            }
            if let Some(p) = c.step(down, t0 + Duration::from_millis(ms), combos) {
                out.push((ms, p));
            }
        }
        out
    }

    fn downs(v: &[(u64, Press)]) -> Vec<u8> {
        v.iter()
            .filter_map(|(_, p)| match p {
                Press::Down(m) => Some(*m),
                Press::Repeat(_) => None,
            })
            .collect()
    }

    #[test]
    fn without_combos_a_key_fires_at_once() {
        let got = play(&[], &[(0, K1), (40, 0)]);
        assert_eq!(got, vec![(0, Press::Down(K1))]);
    }

    #[test]
    fn a_key_outside_every_combo_is_not_delayed() {
        let got = play(&[K1 | K2], &[(0, K3), (40, 0)]);
        assert_eq!(got, vec![(0, Press::Down(K3))]);
    }

    #[test]
    fn a_key_inside_a_combo_waits_for_its_partner() {
        // Held past the window: fires alone when the window closes.
        let got = play(&[K1 | K2], &[(0, K1), (200, 0)]);
        assert_eq!(got, vec![(100, Press::Down(K1))]);
        // A quick tap fires on release, without waiting out the window.
        let got = play(&[K1 | K2], &[(0, K1), (30, 0), (100, 0)]);
        assert_eq!(got, vec![(30, Press::Down(K1))]);
    }

    #[test]
    fn two_keys_within_the_window_are_a_combo() {
        let got = play(&[K1 | K2], &[(0, K1), (30, K1 | K2), (120, 0)]);
        assert_eq!(got, vec![(30, Press::Down(K1 | K2))]);
        // Released one after the other: still one press, nothing fires on the way up.
        let got = play(
            &[K1 | K2],
            &[(0, K2), (25, K1 | K2), (90, K1), (140, 0), (200, 0)],
        );
        assert_eq!(downs(&got), vec![K1 | K2]);
    }

    #[test]
    fn two_keys_apart_are_two_presses() {
        let got = play(
            &[K1 | K2],
            &[(0, K1), (60, 0), (150, K2), (200, 0), (300, 0)],
        );
        assert_eq!(downs(&got), vec![K1, K2]);
    }

    #[test]
    fn rolling_onto_the_next_key_does_not_lose_it() {
        // K1 still down when K2 arrives, well after the window.
        let got = play(
            &[K1 | K2],
            &[(0, K1), (150, K1 | K2), (220, K2), (300, 0), (400, 0)],
        );
        assert_eq!(downs(&got), vec![K1, K2]);
    }

    #[test]
    fn a_held_key_cannot_join_a_later_combo() {
        // K2 already fired and is held; K1 then fires on its own, immediately.
        let got = play(&[K1 | K2], &[(0, K2), (200, K1 | K2), (300, 0)]);
        assert_eq!(got[0], (100, Press::Down(K2)));
        assert_eq!(got[1], (200, Press::Down(K1)));
    }

    #[test]
    fn a_pair_without_a_combo_fires_as_that_pair_right_away() {
        // Only K1+K2 is a combo. K2 waits (K1 could join); K3 joining settles it.
        let got = play(&[K1 | K2], &[(0, K2), (20, K2 | K3), (100, 0)]);
        assert_eq!(got, vec![(20, Press::Down(K2 | K3))]);
    }

    #[test]
    fn three_keys() {
        let all = K1 | K2 | K3;
        // With a three-key combo, the pair waits for the third key.
        let got = play(
            &[K1 | K2, all],
            &[(0, K1), (20, K1 | K2), (45, all), (150, 0)],
        );
        assert_eq!(got, vec![(45, Press::Down(all))]);
        // No third key: the pair fires when the window closes.
        let got = play(&[K1 | K2, all], &[(0, K1), (20, K1 | K2), (150, 0)]);
        assert_eq!(got, vec![(100, Press::Down(K1 | K2))]);
        // Without a three-key combo the pair fires at once, and the third key is its own press.
        let got = play(&[K1 | K2], &[(0, K1), (20, K1 | K2), (45, all), (150, 0)]);
        assert_eq!(downs(&got), vec![K1 | K2, K3]);
    }

    #[test]
    fn a_single_held_key_repeats_but_a_combo_does_not() {
        let got = play(&[], &[(0, K1), (600, 0), (700, 0)]);
        assert_eq!(got[0], (0, Press::Down(K1)));
        assert_eq!(got[1], (450, Press::Repeat(K1)));
        assert!(got.len() >= 3 && got[2..].iter().all(|(_, p)| *p == Press::Repeat(K1)));
        assert!(got.last().unwrap().0 < 600);

        let got = play(&[K1 | K2], &[(0, K1 | K2), (900, 0)]);
        assert_eq!(got, vec![(0, Press::Down(K1 | K2))]);
    }

    #[test]
    fn keys_down_at_reset_stay_quiet_until_released() {
        let t0 = Instant::now();
        let mut c = Chords::default();
        c.reset(K1);
        assert_eq!(c.step(K1, t0, &[]), None);
        assert_eq!(c.step(K1, t0 + Duration::from_secs(2), &[]), None);
        assert_eq!(c.step(0, t0 + Duration::from_secs(3), &[]), None);
        assert_eq!(
            c.step(K1, t0 + Duration::from_secs(4), &[]),
            Some(Press::Down(K1))
        );
    }
}
