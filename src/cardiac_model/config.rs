use crate::cardiac_model::{
    generator::{CardiacLoadState, HeartRateBounds, VoltBounds},
    types::{Bpm, Volt},
};

// TODO add jitter option to calulcations and toggle in config

/// |ΔHR| ≤ 3 BPM / beat
pub(crate) const STEP_LIMIT_HEART_RATE: Bpm = Bpm(3);
/// |A[n+1] - A[n]| <= 0.15V/beat
pub(crate) const STEP_LIMIT_AMPLITUDE: Volt = Volt(0.15);
/// Amplitude nees to plateu if the direction (increase/decrease) changes
pub(crate) const REQUIRED_PLATEAU_AMPLITUDE: u8 = 2;

const REST: CardiacLoadState = CardiacLoadState {
    hr_bounds: HeartRateBounds::new(60, 90),
    amplitude_bounds: VoltBounds::new(0.85, 1.05),
    beats_per_phase: 120,
    dropout_rate: 13,
};
const SLEEP: CardiacLoadState = CardiacLoadState {
    hr_bounds: HeartRateBounds::new(30, 60),
    amplitude_bounds: VoltBounds::new(0.75, 0.95),
    beats_per_phase: 120,
    dropout_rate: 7,
};
const EXERCISE: CardiacLoadState = CardiacLoadState {
    hr_bounds: HeartRateBounds::new(95, 162),
    amplitude_bounds: VoltBounds::new(0.95, 1.2),
    beats_per_phase: 160,
    dropout_rate: 10,
};

/// If a new state is added it needs to be put in this array.
const STATES: [CardiacLoadState; 3] = [REST, SLEEP, EXERCISE];

pub(crate) struct Init {
    hr: Bpm,
    amplitude: Volt,
    pub(crate) duration: u8,
}

// TODO REMINDER
// We need a transition from Init to the first scheduled phase - if it is random we may not be in
// range
impl Default for Init {
    fn default() -> Self {
        Self {
            hr: Bpm(72),
            amplitude: Volt(0.95),
            duration: 10,
        }
    }
}

/// Can be used at the start of pacemaker development.
mod stable {
    use crate::cardiac_model::{
        generator::CardiacLoadState,
        types::{Bpm, Volt},
    };
    use core::marker::PhantomData;

    pub struct Stable<'a> {
        pub(super) heart_rate: Bpm,
        pub(super) amplitude: Volt,
        pub(super) dropout_rate: u8,

        // Fake lifetime to match the other modes' shape.
        _phantom: PhantomData<&'a ()>,
    }

    // The mode uses the heart_rate and amplitude written here.
    impl<'a> Default for Stable<'a> {
        fn default() -> Self {
            Self {
                heart_rate: Bpm(72),
                amplitude: Volt(0.95),
                // Set to 0 to disable dropouts
                dropout_rate: 10,

                _phantom: PhantomData,
            }
        }
    }

    impl<'a> super::ModePlan<'a> for Stable<'a> {
        const IS_STABLE: bool = true;

        fn default_values() -> (Bpm, Volt, u8) {
            let m = Self::default();
            (m.heart_rate, m.amplitude, m.dropout_rate)
        }

        fn next_state(&mut self) -> Option<&'a CardiacLoadState> {
            None
        }
    }
}

/// The calculations for heart rate and amplitude are based on the given states
/// The order of the states is fixed, as given in [`STATES`].
mod seeded {
    use crate::cardiac_model::{
        generator::CardiacLoadState,
        types::{Bpm, Volt},
    };

    /// A statemachine that starts with init and then iterates in a ring over the states.
    /// The calculations of heart rate, amplitude and dropout are seeded on the values
    /// in the [`CardiacLoadState`]s in states and on their order in schedule.
    pub struct Seeded<'a> {
        init: super::Init,
        /// All configured states for the statemachine.
        states: [CardiacLoadState; super::STATES.len()],
        /// Schedule for the states to be used. After the last the first ist used again.
        schedule: Ring<'a, CardiacLoadState>,
    }

    impl Default for Seeded<'_> {
        /// Adjust the constant values here to change the behaviour.
        fn default() -> Self {
            // Change this to adjust the scheduling, if you change the length you need to adjust the
            // length in the [`Seeded`] struct.
            const SCHEDULE: [CardiacLoadState; 4] =
                [super::REST, super::SLEEP, super::REST, super::EXERCISE];

            Self {
                init: Default::default(),
                states: [super::REST, super::SLEEP, super::EXERCISE],
                schedule: Ring::new(&SCHEDULE),
            }
        }
    }

    impl<'a> super::ModePlan<'a> for Seeded<'a> {
        fn default_values() -> (Bpm, Volt, u8) {
            let m = super::Stable::default();
            (m.heart_rate, m.amplitude, m.dropout_rate)
        }

        fn next_state(&mut self) -> Option<&'a CardiacLoadState> {
            self.schedule.next()
        }
    }

    pub(crate) struct Ring<'a, T> {
        items: &'a [T],
        idx: usize,
    }

    impl<'a, T> Ring<'a, T> {
        const fn new(items: &'a [T]) -> Self {
            Self { items, idx: 0 }
        }
    }

    impl<'a, T> Iterator for Ring<'a, T> {
        type Item = &'a T;

        fn next(&mut self) -> Option<Self::Item> {
            let item = &self.items[self.idx];

            self.idx = (self.idx + 1) % self.items.len();

            Some(item)
        }
    }
}

/// The calculations for heart rate and amplitude are based on the given states.
/// The order of the states is choosen at random.
mod pseudo_random {
    use crate::cardiac_model::{
        config::Init,
        generator::CardiacLoadState,
        types::{Bpm, Volt},
    };

    pub struct PseudoRandom<'a> {
        init: super::Init,
        /// All configured states for the statemachine.
        states: [CardiacLoadState; super::STATES.len()],
        /// Schedule for the states to be used. It picks an element out of states with a pseudorandom
        /// function.
        schedule: PseudoRandomScheduleGenerator<'a>,
    }

    impl Default for PseudoRandom<'_> {
        fn default() -> Self {
            Self {
                init: Default::default(),
                states: super::STATES,
                schedule: PseudoRandomScheduleGenerator::new(&super::STATES),
            }
        }
    }

    struct PseudoRandomScheduleGenerator<'a> {
        states: &'a [CardiacLoadState; super::STATES.len()],
    }

    impl<'a> PseudoRandomScheduleGenerator<'a> {
        const fn new(states: &'a [CardiacLoadState; super::STATES.len()]) -> Self {
            Self { states }
        }
    }

    impl<'a> Iterator for PseudoRandomScheduleGenerator<'a> {
        type Item = &'a CardiacLoadState;

        fn next(&mut self) -> Option<Self::Item> {
            todo!("Choose a random index in the range.");
            let idx = 0;

            let item = &self.states[idx];
            Some(item)
        }
    }

    impl<'a> super::ModePlan<'a> for PseudoRandom<'a> {
        fn default_values() -> (Bpm, Volt, u8) {
            let x = Init::default();
            (x.hr, x.amplitude, 0)
        }

        fn next_state(&mut self) -> Option<&'a CardiacLoadState> {
            self.schedule.next()
        }
    }
}

pub use pseudo_random::PseudoRandom;
pub use seeded::Seeded;
pub use stable::Stable;

#[cfg(any(
    feature = "mode_stable",
    // default to stable-mode
    not(any(
        feature = "mode_stable",
        feature = "mode_seeded",
        feature = "mode_pseudo_random"
    ))
))]
pub type DefaultMode<'a> = Stable<'a>;

#[cfg(feature = "mode_seeded")]
pub type DefaultMode<'a> = Seeded<'a>;

#[cfg(feature = "mode_pseudo_random")]
pub type DefaultMode<'a> = PseudoRandom<'a>;

#[cfg(any(
    all(feature = "mode_stable", feature = "mode_pseudo_random"),
    all(feature = "mode_stable", feature = "mode_seeded"),
    all(feature = "mode_pseudo_random", feature = "mode_seeded"),
))]
compile_error!("Select at most ONE mode feature.");

pub trait ModePlan<'a> {
    const IS_STABLE: bool = false;

    fn default_values() -> (Bpm, Volt, u8);

    fn next_state(&mut self) -> Option<&'a CardiacLoadState> {
        None
    }
}

/// Defaults for the public generators (`HeartbeatGenerator` and `DropoutGenerator`).
///
/// - In `mode_stable`, the values come from the `stable::Static` configuration.
/// - In all other modes, the values come from `Init`.
pub(crate) fn generator_defaults<'a, Mode: ModePlan<'a>>() -> (Bpm, Volt, u8) {
    Mode::default_values()
}
