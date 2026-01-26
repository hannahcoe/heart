use embedded_graphics::{
    Drawable,
    pixelcolor::BinaryColor,
    prelude::{DrawTarget, Point},
    primitives::{PrimitiveStyle, Rectangle, StyledDrawable},
};

use crate::display::{HEIGHT, WIDTH};

#[derive(Default)]
pub struct History {
    pulses: [(u8, bool); Self::SIZE],
    last_delta_ms: u16,
}

impl History {
    const SIZE: usize = 8;

    pub fn push(&mut self, value: u8, output: bool, delta_ms: u16) {
        let len = self.pulses.len();
        self.pulses.copy_within(1..len, 0);
        *self.pulses.last_mut().unwrap() = (value, output);
        self.last_delta_ms = delta_ms;
    }

    pub fn last_pulse(&self) -> &(u8, bool) {
        // Last element always exists as pulses is non-empty
        self.pulses.last().unwrap()
    }

    pub fn last_delta_ms(&self) -> u16 {
        self.last_delta_ms
    }

    pub fn pulse_iter(&self) -> impl Iterator<Item = &(u8, bool)> {
        self.pulses.iter()
    }
}

pub struct BarGraphHistoryDisplay<'h, const BAR_HEIGHT: i32>(pub &'h History);

impl<'h, const BAR_HEIGHT: i32> Drawable for BarGraphHistoryDisplay<'h, BAR_HEIGHT> {
    type Color = BinaryColor;
    type Output = ();
    fn draw<D>(&self, target: &mut D) -> Result<Self::Output, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        const INTERVAL_WIDTH: i32 = WIDTH as i32 / History::SIZE as i32;
        const BAR_WIDTH: i32 = INTERVAL_WIDTH / 2;
        const BAR_SPACE: i32 = INTERVAL_WIDTH - BAR_WIDTH;
        const BAR_START_OFFSET: i32 =
            (WIDTH as i32 - History::SIZE as i32 * INTERVAL_WIDTH + BAR_SPACE) / 2;

        const SENT_STYLE: PrimitiveStyle<BinaryColor> = PrimitiveStyle::with_fill(BinaryColor::On);
        const NOT_SENT_STYLE: PrimitiveStyle<BinaryColor> =
            PrimitiveStyle::with_stroke(BinaryColor::On, 1);

        for (idx, (value, sent)) in self.0.pulse_iter().enumerate() {
            Rectangle::with_corners(
                Point::new(
                    BAR_START_OFFSET + idx as i32 * INTERVAL_WIDTH,
                    HEIGHT as i32,
                ),
                Point::new(
                    BAR_START_OFFSET + idx as i32 * INTERVAL_WIDTH + BAR_WIDTH,
                    HEIGHT as i32 - 1 - (*value as i32 * BAR_HEIGHT / u8::MAX as i32),
                ),
            )
            .draw_styled(&if *sent { SENT_STYLE } else { NOT_SENT_STYLE }, target)?;
        }

        Ok(())
    }
}
