use display_interface::DisplayError;
use embassy_futures::select::{Either, select};
use embassy_time::{Instant, Timer};
use embedded_graphics::{
    Drawable,
    prelude::{DrawTargetExt, Point, Size},
    primitives::Rectangle,
};
use esp_hal::{
    Async,
    gpio::AnyPin,
    i2c::{
        self,
        master::{AnyI2c, I2c},
    },
    time::Rate,
};
use ssd1306::{
    I2CDisplayInterface, Ssd1306Async,
    mode::{BufferedGraphicsModeAsync, DisplayConfigAsync},
    prelude::{DisplayRotation, I2CInterface},
    size::DisplaySize128x64,
};

use crate::display::{screen::Screen, update::Updatable};

mod history;
mod screen;
mod update;

pub use update::Update;
pub use update::channel::*;

type HardwareDisplay<'a> = Ssd1306Async<
    I2CInterface<I2c<'a, Async>>,
    DisplaySize128x64,
    BufferedGraphicsModeAsync<DisplaySize128x64>,
>;

pub const WIDTH: u32 = 72;
pub const HEIGHT: u32 = 40;
const OFFSET_X: i32 = 28;
const OFFSET_Y: i32 = 24;

pub struct Display<'a> {
    display: HardwareDisplay<'a>,
    screen: Screen,
}

impl<'a> Display<'a> {
    pub async fn new(
        i2c: AnyI2c<'a>,
        scl: AnyPin<'a>,
        sda: AnyPin<'a>,
    ) -> Result<Self, DisplayError> {
        let i2c = I2c::new(
            i2c,
            i2c::master::Config::default().with_frequency(Rate::from_khz(400)),
        )
        .unwrap()
        .with_scl(scl)
        .with_sda(sda)
        .into_async();
        let mut display = Ssd1306Async::new(
            I2CDisplayInterface::new(i2c),
            DisplaySize128x64,
            DisplayRotation::Rotate0,
        )
        .into_buffered_graphics_mode();
        display.init().await?;

        Ok(Self {
            display,
            screen: Default::default(),
        })
    }

    pub async fn draw(&mut self) -> Result<(), DisplayError> {
        self.display.clear_buffer();

        let mut target = self.display.cropped(&Rectangle::new(
            Point::new(OFFSET_X, OFFSET_Y),
            Size::new(WIDTH, HEIGHT),
        ));
        self.screen.draw(&mut target)?;

        self.display.flush().await?;
        Ok(())
    }

    pub async fn start(&mut self) -> Result<(), DisplayError> {
        let mut update_receiver = UPDATE_CHANNEL.subscriber().unwrap();
        let mut update_value = None;
        loop {
            let next_update = self.screen.update(update_value.take());
            // HACK: This is somehow needed, otherwise execution may freeze at the await below?
            let next_update = Instant::from_millis(next_update.as_millis());
            self.draw().await?;
            if let Either::Second(update) =
                select(Timer::at(next_update), update_receiver.next_message_pure()).await
            {
                update_value = Some(update);
            }
        }
    }
}
