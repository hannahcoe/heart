/// Beats per Minute
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(crate) struct Bpm(pub u8);

impl Bpm {
    #[inline] // TODO check type
    pub(crate) const fn to_period_ms(self) -> u32 {
        60_000 / (self.0 as u32)
    }
}

/// Amplitude as fraction of 5V
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub(crate) struct Volt(pub f32);

impl Volt {
    #[inline]
    /// Amplitude as fraction of 5V (0 to 255 ≙ 0V to 5V)
    pub(crate) const fn to_u8(self) -> u8 {
        let clamped = self.0.clamp(0.0, 5.0);
        // 51 = 255/5 = u8::MAX / 5V
        let scaled = clamped * 51.0;
        // round(x) = floor(x + 0.5) for x >= 0
        (scaled + 0.5) as u8
    }
}
