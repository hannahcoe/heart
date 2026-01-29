use embassy_time::Duration;

/// Beats per Minute
#[derive(Clone, Copy, PartialEq, PartialOrd, Eq, Ord)]
pub struct Bpm(pub u8);

impl Bpm {
    #[inline]
    pub(crate) const fn to_duration(self) -> Duration {
        let millis = 60_000 / (self.0 as u64);
        Duration::from_millis(millis)
    }
}

/// Amplitude as fraction of 5V
#[derive(Clone, Copy, PartialEq, PartialOrd, Eq, Ord)]
pub struct Volt(pub u8);

impl Volt {
    #[inline]
    /// Amplitude as fraction of 5V (0 to 255 ≙ 0V to 5V)
    pub(crate) const fn from_f32(v: f32) -> Self {
        let clamped = v.clamp(0.0, 5.0);
        // 51 = 255/5 = u8::MAX / 5V
        let scaled = clamped * 51.0;
        // round(x) = floor(x + 0.5) for x >= 0
        let result = (scaled + 0.5) as u8;
        Self(result)
    }
}
