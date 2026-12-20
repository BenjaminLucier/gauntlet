//! How well you remember a problem: FSRS-7 (<https://github.com/open-spaced-repetition>) with its
//! default parameters, replayed over the problem's solves.

use std::sync::LazyLock;

use fsrs::{FSRS, MemoryState};
use jiff::{SignedDuration, Timestamp};

use crate::store::Rating;

/// The chance of recall at which a problem comes back.
const TARGET_RECALL: f32 = 0.9;

static SCHEDULER: LazyLock<FSRS> = LazyLock::new(FSRS::default);

/// How a solve went, as FSRS counts it. Every grade but `Again` means you solved it from memory.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grade {
    Again,
    Hard,
    Good,
    Easy,
}

impl From<Rating> for Grade {
    fn from(rating: Rating) -> Grade {
        match rating.value() {
            1 | 2 => Grade::Hard,
            3 | 4 => Grade::Good,
            _ => Grade::Easy,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Memory {
    state: MemoryState,
    last: Timestamp,
    /// When the chance of recall falls to [`TARGET_RECALL`].
    pub due: Timestamp,
}

impl Memory {
    /// What `reviews`, oldest first, leave. `None` without any.
    pub fn replay(reviews: impl IntoIterator<Item = (Timestamp, Grade)>) -> Option<Memory> {
        reviews.into_iter().fold(None, |memory, (at, grade)| {
            Some(Memory::after(memory, at, grade))
        })
    }

    fn after(memory: Option<Memory>, at: Timestamp, grade: Grade) -> Memory {
        let elapsed = memory.map_or(0.0, |m| days_between(m.last, at));
        let next = SCHEDULER
            .next_states_with_elapsed_days(memory.map(|m| m.state), TARGET_RECALL, elapsed)
            .expect("the default parameters keep every state finite");
        let next = match grade {
            Grade::Again => next.again,
            Grade::Hard => next.hard,
            Grade::Good => next.good,
            Grade::Easy => next.easy,
        };
        let interval = SignedDuration::from_secs_f32(next.interval * SECS_PER_DAY);
        Memory {
            state: next.memory,
            last: at,
            due: at.checked_add(interval).unwrap_or(Timestamp::MAX),
        }
    }

    pub fn is_due(&self, now: Timestamp) -> bool {
        self.due <= now
    }

    /// The chance, 0 to 1, that you could solve it now.
    pub fn recall(&self, now: Timestamp) -> f32 {
        SCHEDULER.current_retrievability(self.state, days_between(self.last, now))
    }
}

const SECS_PER_DAY: f32 = 86_400.0;

/// 0 when the clock was set back between the two.
fn days_between(from: Timestamp, to: Timestamp) -> f32 {
    (to.duration_since(from).as_secs_f32() / SECS_PER_DAY).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(n: f32) -> Timestamp {
        Timestamp::constant(1_790_000_000, 0) + SignedDuration::from_secs_f32(n * SECS_PER_DAY)
    }

    fn replay(reviews: &[(f32, Grade)]) -> Memory {
        Memory::replay(reviews.iter().map(|&(d, g)| (day(d), g))).unwrap()
    }

    fn wait(m: &Memory) -> f32 {
        days_between(m.last, m.due)
    }

    #[test]
    fn ratings_become_grades() {
        let grades = Rating::ALL.map(Grade::from);
        assert_eq!(
            grades,
            [
                Grade::Hard,
                Grade::Hard,
                Grade::Good,
                Grade::Good,
                Grade::Easy
            ]
        );
    }

    #[test]
    fn nothing_solved_is_nothing_remembered() {
        assert_eq!(Memory::replay([]), None);
    }

    #[test]
    fn a_better_grade_waits_longer() {
        for before in [&[][..], &[(0.0, Grade::Good)], &[(0.0, Grade::Hard)]] {
            let waits = [Grade::Again, Grade::Hard, Grade::Good, Grade::Easy].map(|grade| {
                let mut reviews = before.to_vec();
                reviews.push((5.0, grade));
                wait(&replay(&reviews))
            });
            assert!(waits.is_sorted_by(|a, b| a < b), "{before:?}: {waits:?}");
        }
    }

    #[test]
    fn it_comes_back_when_recall_falls_to_the_target() {
        let m = replay(&[(0.0, Grade::Good)]);
        assert!(!m.is_due(day(1.0)) && m.recall(day(1.0)) > TARGET_RECALL);
        assert!((m.recall(m.due) - TARGET_RECALL).abs() < 0.001);
        assert!(m.is_due(day(30.0)) && m.recall(day(30.0)) < TARGET_RECALL);
        let again = replay(&[(0.0, Grade::Good), (30.0, Grade::Good)]);
        assert!(
            wait(&again) > wait(&m),
            "each solve from memory lasts longer"
        );
    }

    #[test]
    fn a_clock_set_back_is_no_time_at_all() {
        let back = replay(&[(10.0, Grade::Good), (3.0, Grade::Good)]);
        let same = replay(&[(3.0, Grade::Good), (3.0, Grade::Good)]);
        assert_eq!(back, same);
        assert!(back.recall(day(0.0)) > 0.99);
    }
}
