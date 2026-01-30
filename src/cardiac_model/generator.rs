use core::marker::PhantomData;

use crate::cardiac_model::{
    config::{self, ModePlan},
    cycle_model::{Linear, PhaseCycleModel, TransitionCycleModel, TriangleWave},
    types::{Bpm, Volt},
};

use embassy_time::{Duration, Instant};

pub struct Heartbeat {
    /// Time the next beat should happen at
    pub next_beat: Instant,
    pub amplitude: u8,
}

#[derive(Default)]
pub struct HeartbeatGenerator<'a, Mode: ModePlan<'a>> {
    inner: HeartbeatInner<'a, Mode>,
}

impl<'a, Mode: ModePlan<'a>> Iterator for HeartbeatGenerator<'a, Mode> {
    type Item = Heartbeat;

    fn next(&mut self) -> Option<Self::Item> {
        self.inner.next()
    }
}

struct HeartbeatInner<'a, Mode: ModePlan<'a>> {
    mode: Mode,

    next_beat: Instant,
    period: Duration,
    next_amplitude: Volt,

    current_heart_rate: Bpm,
    current_amplitude: Amplitude,

    phase: Phase,
    current_dropout_rate: u8,

    _phantom: PhantomData<&'a ()>,
}

#[allow(dead_code)]
enum Phase {
    Stable,
    Init {
        remaining: u8,
    },
    InState {
        state: CardiacLoadState,
        it: u8,
    },
    Transition {
        from: CardiacLoadState,
        to: CardiacLoadState,
        it: u8,
        duration: u8,
    },
}

impl<'a, Mode: ModePlan<'a> + Default> Default for HeartbeatInner<'a, Mode> {
    fn default() -> Self {
        let (hr, a, dropout_rate) = Mode::default_values();
        let period = hr.to_duration();
        let amplitude = Amplitude {
            amplitude: a,
            direction: AmplitudeDirection::Keep,
            plateau_length: 0,
        };
        Self {
            mode: Mode::default(),
            next_beat: Instant::now(),
            period,
            next_amplitude: a,
            current_heart_rate: hr,
            current_amplitude: amplitude,
            phase: if Mode::IS_STABLE {
                Phase::Stable
            } else {
                Phase::Init {
                    remaining: config::Init::default().duration,
                }
            },
            current_dropout_rate: dropout_rate,
            _phantom: PhantomData,
        }
    }
}

impl<'a, Mode: ModePlan<'a>> HeartbeatInner<'a, Mode> {
    fn step_plan(&mut self) {
        match self.phase {
            Phase::Stable => {
                // nothing to do
            }

            // remain in init
            Phase::Init { remaining } if remaining > 0 => {
                self.phase = Phase::Init {
                    remaining: remaining - 1,
                }
            }

            // enter first scheduled state
            Phase::Init { remaining: _ } => {
                let next = *self.mode.next_state().expect("schedule must yield a state");
                self.current_dropout_rate = next.dropout_rate;
                self.phase = Phase::InState { state: next, it: 0 }
            }

            // end of current state, start transition to next state
            Phase::InState { state, it } if it + 1 >= state.beats_per_phase => {
                let target = state.phase_targets(it);

                self.apply_target(target);

                let to = *self.mode.next_state().expect("schedule must yield a state");
                let duration =
                    CardiacLoadState::transition_duration(self.current_heart_rate, to.hr_bounds.lb);
                self.current_dropout_rate = to.dropout_rate;
                self.phase = Phase::Transition {
                    from: state,
                    to,
                    it: 0,
                    duration,
                }
            }

            // stay in current state
            Phase::InState { state, it } => {
                let target = state.phase_targets(it);
                self.apply_target(target);

                let next_it = it + 1;
                self.phase = Phase::InState { state, it: next_it }
            }

            // end transition, start next state
            Phase::Transition {
                from,
                to,
                it,
                duration,
            } if it + 1 >= duration => {
                let target = from.transition_targets(to, it);

                self.apply_target(target);

                self.phase = Phase::InState { state: to, it: 0 }
            }

            // proceed with transition
            Phase::Transition {
                from,
                to,
                it,
                duration,
            } => {
                self.phase = Phase::Transition {
                    from,
                    to,
                    it: it + 1,
                    duration,
                }
            }
        }
    }

    fn apply_target(&mut self, target: Target) {
        let current_hr = self.current_heart_rate.0 as i16;
        let target_hr = target.bpm.0 as i16;
        let step_limit_hr = config::STEP_LIMIT_HEART_RATE.0 as i16;
        let next_hr_i16 = target_hr.clamp(current_hr - step_limit_hr, current_hr + step_limit_hr);
        let next_hr_u8 = u8::try_from(next_hr_i16).expect("hr calculations exceed expected ranges");
        let next_hr = Bpm(next_hr_u8);

        self.period = next_hr.to_duration();

        self.current_amplitude.update_next(
            target.amplitude,
            config::STEP_LIMIT_AMPLITUDE,
            config::REQUIRED_PLATEAU_AMPLITUDE,
        );
        self.next_amplitude = self.current_amplitude.amplitude;
    }
}

impl<'a, Mode: ModePlan<'a>> Iterator for HeartbeatInner<'a, Mode> {
    type Item = Heartbeat;

    fn next(&mut self) -> Option<Self::Item> {
        let beat_time = self.next_beat;
        self.next_beat += self.period;

        self.step_plan();

        Some(Heartbeat {
            next_beat: beat_time,
            amplitude: self.next_amplitude.0,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) struct HeartRateBounds {
    lb: Bpm,
    ub: Bpm,
}

impl HeartRateBounds {
    #[inline]
    pub(crate) const fn new(lb: u8, ub: u8) -> Self {
        Self {
            lb: Bpm(lb),
            ub: Bpm(ub),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct VoltBounds {
    lb: Volt,
    ub: Volt,
}

impl VoltBounds {
    #[inline]
    pub(crate) const fn new(lb: f32, ub: f32) -> Self {
        Self {
            lb: Volt::from_f32(lb),
            ub: Volt::from_f32(ub),
        }
    }
}

#[derive(Clone, Copy)]
pub struct CardiacLoadState {
    pub(crate) hr_bounds: HeartRateBounds,
    pub(crate) amplitude_bounds: VoltBounds,
    pub(crate) beats_per_phase: u8,
    pub(crate) dropout_rate: u8,
}

impl CardiacLoadState {
    /// Used during a phase.
    fn phase_targets(self, it: u8) -> Target {
        let hr_lb = self.hr_bounds.lb;
        let hr_ub = self.hr_bounds.ub;

        let bpm_u8 = <TriangleWave as PhaseCycleModel>::heart_beat_waves(
            hr_lb,
            hr_ub,
            it,
            self.beats_per_phase,
        )
        .0;

        let a_lb = self.amplitude_bounds.lb;
        let a_ub = self.amplitude_bounds.ub;
        let a_u8 = <TriangleWave as PhaseCycleModel>::amplitude_waves(
            a_lb,
            a_ub,
            it,
            self.beats_per_phase,
        );
        Target {
            bpm: Bpm(bpm_u8),
            amplitude: a_u8,
        }
    }

    /// Used for the transition between two states:
    /// - start at the values at the last iteration of the current state
    /// - end at the goal state's lower bound
    fn transition_targets(self, goal: CardiacLoadState, it: u8) -> Target {
        let hr_from = self.hr_bounds.ub;
        let hr_to = goal.hr_bounds.lb;
        let a_from = self.amplitude_bounds.ub;
        let a_to = goal.amplitude_bounds.lb;
        let d = Self::transition_duration(hr_from, hr_to);

        let bpm = <Linear as TransitionCycleModel>::heart_beat(hr_from, hr_to, it, d);
        let amplitude = <Linear as TransitionCycleModel>::amplitude(a_from, a_to, it, d);
        Target { bpm, amplitude }
    }

    fn transition_duration(from: Bpm, to: Bpm) -> u8 {
        let diff = to.0.abs_diff(from.0);
        let min = (diff + 2) / config::STEP_LIMIT_HEART_RATE.0;
        min + (3 * config::STEP_LIMIT_HEART_RATE.0)
    }
}

struct Target {
    bpm: Bpm,
    amplitude: Volt,
}

struct Amplitude {
    amplitude: Volt,
    direction: AmplitudeDirection,
    plateau_length: u8,
}

enum AmplitudeDirection {
    Up,
    Down,
    Keep,
}

impl Amplitude {
    fn update_next(&mut self, target: Volt, step_limit: Volt, required_plateau: u8) {
        let current = self.amplitude.0 as i16;
        let target = target.0 as i16;
        let step = step_limit.0 as i16;

        let desired_dir = if target > current {
            AmplitudeDirection::Up
        } else if target < current {
            AmplitudeDirection::Down
        } else {
            AmplitudeDirection::Keep
        };

        // If no change is needed, reset to Keep and clear plateau.
        if matches!(desired_dir, AmplitudeDirection::Keep) {
            self.direction = AmplitudeDirection::Keep;
            self.plateau_length = 0;
            return;
        }

        let is_reversal = matches!(
            (&self.direction, &desired_dir),
            (AmplitudeDirection::Up, AmplitudeDirection::Down)
                | (AmplitudeDirection::Down, AmplitudeDirection::Up)
        );

        // If we want to reverse and we aren't already plateauing, start plateau.
        if is_reversal && self.plateau_length == 0 {
            self.plateau_length = required_plateau;
        }

        // Enforce plateau: hold amplitude while counting down.
        if self.plateau_length > 0 {
            self.plateau_length -= 1;

            // When plateau ends, allow reversal on next update by committing direction.
            if self.plateau_length == 0 {
                self.direction = desired_dir;
            }
            return;
        }

        // Step-limited move toward target.
        let next_i16 = target.clamp(current - step, current + step);
        let next_u8 = u8::try_from(next_i16).expect("clamp guarantees u8 range");
        let next = Volt(next_u8);

        // Update direction based on actual movement.
        self.direction = if next.0 > self.amplitude.0 {
            AmplitudeDirection::Up
        } else if next.0 < self.amplitude.0 {
            AmplitudeDirection::Down
        } else {
            AmplitudeDirection::Keep
        };

        self.amplitude = next;
    }
}

pub enum Dropout {
    Beat,
    DontBeat,
}

pub struct DropoutGenerator {
    counter: u32,
    drop_every: u32,
}

impl Default for DropoutGenerator {
    fn default() -> Self {
        Self::new_for_plan::<config::Stable>()
    }
}

impl DropoutGenerator {
    pub fn new(drop_every: u8) -> Self {
        Self {
            counter: 0,
            drop_every: drop_every as u32,
        }
    }
    pub fn new_for_plan<'a, Mode: ModePlan<'a>>() -> Self {
        Self::new(Mode::default_values().2)
    }

    pub fn set_drop_every(&mut self, drop_every: u8) {
        self.drop_every = drop_every as u32;
    }
}

impl Iterator for DropoutGenerator {
    type Item = Dropout;

    fn next(&mut self) -> Option<Self::Item> {
        self.counter += 1;

        if self.drop_every != 0 && self.counter.is_multiple_of(self.drop_every) {
            Some(Dropout::DontBeat)
        } else {
            Some(Dropout::Beat)
        }
    }
}
