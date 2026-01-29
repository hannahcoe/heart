use core::marker::PhantomData;

use esp_hal::{
    Async,
    gpio::Level,
    rmt::{self, Channel, PulseCode, Tx},
};

use crate::leds::color::Color;

pub struct LedDriver<O: ToBytes<Color>> {
    channel: Channel<'static, Async, Tx>,
    _order: PhantomData<O>,
}

pub trait ToBytes<T> {
    fn get_values(value: &T) -> impl IntoIterator<Item = u8>;
}

impl<T, O: ToBytes<T>> ToBytes<&T> for O {
    fn get_values(value: &&T) -> impl IntoIterator<Item = u8> {
        Self::get_values(*value)
    }
}

pub struct Ws2812b();
impl ToBytes<Color> for Ws2812b {
    fn get_values(value: &Color) -> impl IntoIterator<Item = u8> {
        [value.g, value.r, value.b]
    }
}

pub struct PL9823();
impl ToBytes<Color> for PL9823 {
    fn get_values(value: &Color) -> impl IntoIterator<Item = u8> {
        [value.r, value.g, value.b]
    }
}

struct Ws2812Like<T>(T);

impl<T> Ws2812Like<T> {
    // Expects 10 MHz frequency
    const T0H: u16 = 4;
    const T0L: u16 = 8;
    const T1H: u16 = 8;
    const T1L: u16 = 4;

    const _0: PulseCode = PulseCode::new(Level::High, Self::T0H, Level::Low, Self::T0L);
    const _1: PulseCode = PulseCode::new(Level::High, Self::T1H, Level::Low, Self::T1L);
}

impl Ws2812Like<u8> {
    pub fn insert_pulse_code<'a>(&'_ self, target: &'a mut [PulseCode]) -> &'a mut [PulseCode] {
        let mut bits = self.0.reverse_bits();
        for out in &mut target[..8] {
            *out = if (bits & 1) == 1 { Self::_1 } else { Self::_0 };
            bits >>= 1;
        }
        &mut target[8..]
    }
}

impl<T> Ws2812Like<T> {
    pub fn insert_pulse_codes<'a, O: ToBytes<T>>(
        &'_ self,
        mut target: &'a mut [PulseCode],
    ) -> &'a mut [PulseCode] {
        for v in O::get_values(&self.0) {
            target = Ws2812Like(v).insert_pulse_code(target);
        }
        target
    }
}

pub const fn min_buffer_size(len: usize) -> usize {
    len * 8 * 3 + 1
}

impl<O: ToBytes<Color>> LedDriver<O> {
    pub fn new(channel: Channel<'static, Async, Tx>) -> Self {
        Self {
            channel,
            _order: PhantomData,
        }
    }

    pub async fn send_colors<const N: usize>(
        &mut self,
        colors: &[Color],
    ) -> Result<(), rmt::Error> {
        debug_assert!(
            colors.len() * 8 * 3 < N,
            "N does not fit whole sequence! Set to at least len * 8 * 3 + 1"
        );

        let mut output = [PulseCode::end_marker(); N];
        let mut current = output.as_mut_slice();
        for c in colors {
            current = Ws2812Like(c).insert_pulse_codes::<O>(current);
        }

        self.channel
            .transmit(&output[..colors.len() * 8 * 3 + 1])
            .await
    }
}
