use crate::cardiac_model::{
    config,
    types::{Bpm, Volt},
};

const STEP_LIMIT_HR: Bpm = config::STEP_LIMIT_HEART_RATE;
const STEP_LIMIT_A: Volt = config::STEP_LIMIT_AMPLITUDE;
const REQ_PLATEAU_A: u8 = config::REQUIRED_PLATEAU_AMPLITUDE;

/// Simulate the waves seen in an ECG during a CardiacLoadState.
pub(crate) trait PhaseCycleModel {
    /// Introduce variance in the heart beat
    fn heart_beat_waves(lb: Bpm, ub: Bpm, it: u8, n: u8) -> Bpm;
    /// Introduce cycles in the amplitude
    /// If the direction changes the amplitude must plateu for [`A_REQ_PLATEAU`] beats.
    fn amplitude_waves(lb: Volt, ub: Volt, it: u8, n: u8) -> Volt;
    // TODO need to uphold plateau invariant!!!
}

/// The triangle function is a comparable easy function to go from a lower bound to an
/// upper bound and back. See: https://en.wikipedia.org/wiki/Triangle_wave
pub(crate) struct TriangleWave;

impl PhaseCycleModel for TriangleWave {
    fn heart_beat_waves(lb: Bpm, ub: Bpm, it: u8, n: u8) -> Bpm {
        // Shift the waves during a phase, so we do get partial waves.
        let shift = n.saturating_add(n / 10);
        let (lb, ub) = if ub <= lb { (ub.0, lb.0) } else { (lb.0, ub.0) };
        let result = TriangleWave::calc(lb, ub, it, shift);
        Bpm(result)
    }

    fn amplitude_waves(lb: Volt, ub: Volt, it: u8, n: u8) -> Volt {
        // Shift the waves during a phase, so we do get partial waves.
        // This is intentionally different from the shift in heart_beat_waves()
        // to decouple the behaviour of the heart rate and the amplitude.
        let shift = n.saturating_add(n / 7);
        let (lb, ub) = if ub <= lb {
            (ub.to_u8(), lb.to_u8())
        } else {
            (lb.to_u8(), ub.to_u8())
        };
        let result = TriangleWave::calc(lb, ub, it, shift);
        Volt(result.into())
    }
}

impl TriangleWave {
    fn calc(lb: u8, ub: u8, it: u8, n: u8) -> u8 {
        // lb/ub: inclusive bounds
        // it: current beat index (assumed 0-based; if 1-based, waveform is phase-shifted)
        // n: total beats (assumed >= 80)
        debug_assert!(
            80 <= n,
            "Every Phase should have a sufficient number of beats to display \
                their behaviour."
        );
        debug_assert!(lb <= ub);

        if lb == ub {
            return lb;
        }

        // Choose k (number of repeats) from n by targeting a period ≈ 20 beats.
        // For 80 <= n this yields period >= ~17 and keeps the triangle smooth enough.
        let k = (n + 10) / 20; // k = round(n / 20) with integer math

        // Period length in beats for the repeating triangle.
        // (Remainder beats are fine; modulo keeps repetition across the whole state.)
        let period = n / k;
        let half = period / 2;

        // Phase within the current period
        let phase = it % period;

        // Triangle parameters
        let range: u16 = (ub - lb) as u16;

        let value_u16 = if phase < half {
            // Rising edge: lb .. ub
            lb as u16 + (range * phase as u16) / (half as u16)
        } else {
            // Falling edge: ub .. lb
            let denom = period - half;
            let down_phase = phase - half;
            ub as u16 - (range * down_phase as u16) / (denom as u16)
        };

        #[cfg(debug_assertions)]
        {
            let v_u8 = Result::expect(
                value_u16.try_into(),
                "Mistake in the calculations.\
                Per construction this value should not be able to over/under flow.",
            );
            debug_assert!(lb <= v_u8 && v_u8 <= ub);
        }

        value_u16 as u8
    }
}

/// Transition between to phases
pub(crate) trait TransitionCycleModel {
    /// Transition the heart read.
    /// Upholds the transition invariant change per step <= [`STEP_LIMIT_HR`]
    fn heart_beat(start: Bpm, finish: Bpm, it: u8, n: u8) -> Bpm;

    /// Transition the amplitude.
    /// Upholds the transition invariant change per step <= [`STEP_LIMIT_A`]
    /// and the plateau [`REQ_PLATEAU_A`] if a change in direction occurs.
    fn amplitude(start: Volt, finish: Volt, it: u8, n: u8) -> Volt;
}

/// Straight linear transition.
pub(crate) struct Linear;

impl TransitionCycleModel for Linear {
    fn heart_beat(start: Bpm, finish: Bpm, it: u8, n: u8) -> Bpm {
        let result = Linear::calc(start.0, finish.0, STEP_LIMIT_HR.0, it, n);
        Bpm(result)
    }

    fn amplitude(start: Volt, finish: Volt, it: u8, n: u8) -> Volt {
        let result = Linear::calc(start.to_u8(), finish.to_u8(), STEP_LIMIT_A.to_u8(), it, n);
        Volt(result.into())
    }
}

impl Linear {
    fn calc(start: u8, finish: u8, max_step_limit: u8, it: u8, n: u8) -> u8 {
        debug_assert!(it <= n);
        if n == 0 {
            debug_assert!(
                (start).abs_diff(finish) <= max_step_limit,
                "If the transition takes 0 beats \
                then in must be less or equal to the max step limit!"
            );
            return start;
        }

        let start_i = start as i16;
        let finish_i = finish as i16;
        let it_i = it as i16;
        let n_i = n as i16;

        let interpolated = start_i + (finish_i - start_i) * it_i / n_i;

        // Step size relative to start
        let step_i = interpolated - start_i;

        // Clamp step size to HR_STEP_LIMIT (both directions)
        let max_i = max_step_limit as i16;
        let clamped_step = step_i.clamp(-max_i, max_i);

        let step = clamped_step.unsigned_abs() as u8;
        debug_assert!(step <= max_step_limit);
        debug_assert!(start <= step && step <= finish);
        step
    }
}
