use embassy_time::{Duration, Instant};
use embedded_graphics::{
    Drawable,
    mono_font::{
        MonoTextStyle,
        ascii::{FONT_5X8, FONT_9X15},
    },
    pixelcolor::BinaryColor,
    prelude::{DrawTarget, Point},
    text::{Alignment, Baseline, Text, TextStyleBuilder},
};
use heapless::{String, format};

use crate::{
    display::{
        HEIGHT, Update, WIDTH,
        history::{BarGraphHistoryDisplay, History},
    },
    update::Updatable,
};

#[derive(Default)]
pub struct GraphScreen {
    dead: bool,
    blink_timer: u8,
    history: History,
}

const INFO_FONT: MonoTextStyle<'static, BinaryColor> =
    MonoTextStyle::new(&FONT_5X8, BinaryColor::On);

const FACE_FONT: MonoTextStyle<'static, BinaryColor> =
    MonoTextStyle::new(&FONT_9X15, BinaryColor::On);

const BAR_HEIGHT: i32 = HEIGHT as i32 - 2 * FONT_5X8.character_size.height as i32 - 1;

const BLINK_TIME_CLOSED: u8 = 3;
const BLINK_TIME: u8 = 30;

impl Drawable for GraphScreen {
    type Color = BinaryColor;
    type Output = ();
    fn draw<D>(&self, target: &mut D) -> Result<Self::Output, D::Error>
    where
        D: DrawTarget<Color = Self::Color>,
    {
        BarGraphHistoryDisplay::<BAR_HEIGHT>(&self.history).draw(target)?;

        let (current_voltage, is_sending) = self.history.last_pulse();
        let current_voltage = *current_voltage as u32 * 5000u32 / u8::MAX as u32;

        let info = format!(15; "{:>4} mV\n{:>4} ms", current_voltage, self.history.last_delta_ms());
        let info = info.as_ref().map(String::as_str).unwrap_or("?");
        Text::with_baseline(info, Point::zero(), INFO_FONT, Baseline::Top).draw(target)?;

        Text::with_text_style(
            if self.dead {
                "X_X"
            } else if !is_sending {
                "*_*"
            } else if self.blink_timer < BLINK_TIME_CLOSED {
                "-_-"
            } else {
                "^_^"
            },
            Point::new(WIDTH as i32 - 1, 0),
            FACE_FONT,
            TextStyleBuilder::new()
                .alignment(Alignment::Right)
                .baseline(Baseline::Top)
                .build(),
        )
        .draw(target)?;

        Ok(())
    }
}

impl Updatable for GraphScreen {
    fn update(&mut self, value: Option<Update>) -> Instant {
        match value {
            Some(Update::Death(_)) => self.dead = true,
            Some(Update::NewBeat {
                value,
                output,
                delta_ms,
            }) => {
                self.history.push(value, output, delta_ms);
            }
            _ => {}
        };

        self.blink_timer = self.blink_timer.wrapping_sub(1);
        if self.blink_timer >= BLINK_TIME || !self.history.last_pulse().1 {
            self.blink_timer = BLINK_TIME;
        }

        Instant::now() + Duration::from_millis(100)
    }
}
