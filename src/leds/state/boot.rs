use embassy_time::{Duration, Instant};

use crate::{
    leds::{Leds, color::Color, state::StateUpdate},
    update::Update,
};

#[derive(Default)]
pub struct Boot {
    val: u16,
}

impl Boot {
    const UPDATE_FREQUENCY: Duration = Duration::from_hz(30);
    const UPDATE_DELTA: u16 = 10;
}

impl StateUpdate for Boot {
    fn update(&mut self, _update: Option<Update>, leds: &mut Leds) -> Instant {
        leds.set_all(get_color(self.val));

        self.val += Self::UPDATE_DELTA;
        self.val %= u8::MAX as u16 * 3;

        Instant::now() + Self::UPDATE_FREQUENCY
    }
}

fn get_value<const OFFSET: u16>(val: u16) -> u8 {
    let val = val.wrapping_sub(OFFSET);
    if val <= u8::MAX as u16 {
        val as u8
    } else if val <= u8::MAX as u16 * 2 {
        u8::MAX - (val - u8::MAX as u16) as u8
    } else {
        0
    }
}

fn get_color(mut val: u16) -> Color {
    val += u8::MAX as u16;
    Color {
        r: get_value::<{ u8::MAX as u16 }>(val),
        g: get_value::<{ 2 * u8::MAX as u16 }>(val),
        b: get_value::<{ 3 * u8::MAX as u16 }>(val) + get_value::<0>(val),
    }
}
