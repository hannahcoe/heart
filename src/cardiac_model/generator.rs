use core::marker::PhantomData;

use crate::cardiac_model::{
    config,
    config::ModePlan,
    cycle_model::{Linear, PhaseCycleModel, TransitionCycleModel, TriangleWave},
    types::{Bpm, Volt},
};

pub use embassy_time::{Duration, Instant};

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
    amplitude: Volt,

    phase: Phase,
    current_dropout_rate: u8,

    _phantom: PhantomData<&'a ()>,
}

#[allow(dead_code)]
enum Phase {
    Stable, // stable mode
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
        let (hr, amplitude, dropout_rate) = Mode::default_values();
        let period = Duration::from_millis(hr.to_period_ms() as u64);
        Self {
            mode: Mode::default(),
            next_beat: Instant::now(),
            period,
            amplitude,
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
    // TODO something strange with init and states unused in mode_seeded
    fn step_plan(&mut self) {
        match self.phase {
            Phase::Stable => {
                // nothing to do
            }

            Phase::Init { mut remaining } => {
                if remaining > 0 {
                    remaining -= 1;
                    self.phase = Phase::Init { remaining };
                    return;
                }

                // enter first scheduled state
                let next = *self.mode.next_state().expect("schedule must yield a state");
                self.current_dropout_rate = next.dropout_rate;
                self.phase = Phase::InState { state: next, it: 0 };
            }

            Phase::InState { state, it } => {
                let target = state.phase_targets(it);

                self.apply_target(target);

                let next_it = it + 1;
                if next_it >= state.beats_per_phase {
                    // transition to next state
                    let to = *self.mode.next_state().expect("schedule must yield a state");
                    // TODO use current instead of ub
                    let duration =
                        CardiacLoadState::transition_duration(state.hr_bounds.ub, to.hr_bounds.lb);
                    self.current_dropout_rate = to.dropout_rate;
                    self.phase = Phase::Transition {
                        from: state,
                        to,
                        it: 0,
                        duration,
                    };
                } else {
                    self.phase = Phase::InState { state, it: next_it };
                }
            }

            Phase::Transition {
                from,
                to,
                it,
                duration,
            } => {
                let target = from.transition_targets(to, it);

                self.apply_target(target);

                let next_it = it + 1;
                if next_it >= duration {
                    self.phase = Phase::InState { state: to, it: 0 };
                } else {
                    self.phase = Phase::Transition {
                        from,
                        to,
                        it: next_it,
                        duration,
                    };
                }
            }
        }
    }

    fn apply_target(&mut self, target: Target) {
        // For now: direct set.
        // TODO enforce per-beat step limits + plateau here.
        self.amplitude = target.amplitude;
        self.period = Duration::from_millis(target.bpm.to_period_ms() as u64);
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
            amplitude: self.amplitude.to_u8(),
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
            lb: Volt(lb),
            ub: Volt(ub),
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
    /// Used in the phases defined in config.rs
    fn phase_targets(self, it: u8) -> Target {
        let hr_lb = self.hr_bounds.lb;
        let hr_ub = self.hr_bounds.ub;
        let a_lb = self.amplitude_bounds.lb;
        let a_ub = self.amplitude_bounds.ub;

        let bpm_u8 = hr_lb.0
            + (hr_ub.0 - hr_lb.0)
                * <TriangleWave as PhaseCycleModel>::heart_beat_waves(
                    hr_lb,
                    hr_ub,
                    it,
                    self.beats_per_phase,
                )
                .0;
        let a_u8 = a_lb.to_u8()
            + (a_ub.to_u8() - a_lb.to_u8())
                * <TriangleWave as PhaseCycleModel>::amplitude_waves(
                    a_lb,
                    a_ub,
                    it,
                    self.beats_per_phase,
                )
                .to_u8();
        Target {
            bpm: Bpm(bpm_u8),
            amplitude: Volt(a_u8 as f32),
        }
    }

    /// Used for the transition between two states:
    /// - start at the current state's upper bound
    /// - end at the goal state's lower bound
    fn transition_targets(self, goal: CardiacLoadState, it: u8) -> Target {
        // TODO this does not work, need to be current hr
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
