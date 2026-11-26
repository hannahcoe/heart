#![no_std]
#![no_main]
#![deny(
    clippy::mem_forget,
    reason = "mem::forget is generally not safe to do with esp_hal types, especially those \
    holding buffers for the duration of a data transfer."
)]
#![deny(clippy::large_stack_frames)]

use alloc::boxed::Box;
use defmt::{debug, error, info, warn};
use embassy_executor::Spawner;
use embassy_time::Timer;
#[cfg(feature = "mock-pacemaker")]
use embassy_time::{Duration, Instant};
#[cfg(not(feature = "mock-pacemaker"))]
use esp_hal::analog::adc::{Adc, AdcCalCurve, AdcConfig, Attenuation};
use esp_hal::clock::CpuClock;
use esp_hal::gpio::AnyPin;
use esp_hal::i2c::master::AnyI2c;
use esp_hal::interrupt;
use esp_hal::ledc::channel::{self, ChannelHW, ChannelIFace};
use esp_hal::ledc::{
    LSGlobalClkSource, Ledc, LowSpeed,
    timer::{self, TimerIFace},
};
use esp_hal::peripherals::{ADC1, GPIO2, LEDC, RMT};
use esp_hal::rmt::{Rmt, TxChannelConfig, TxChannelCreator};
use esp_hal::time::Rate;
use esp_hal::timer::timg::TimerGroup;
use heart::cardiac_model::generator::{DropoutGenerator, HeartbeatGenerator};
use heart::display::Display;
use heart::leds::LedManager;
use heart::leds::driver::{LedDriver, PL9823};
use heart::update::Update;
use heart::update::channel::UPDATE_CHANNEL;
use heart::{cardiac_model, output, wifi};
use panic_rtt_target as _;

extern crate alloc;

#[cfg(feature = "mock-pacemaker")]
struct PacemakerMock {
    dropout_active: core::cell::Cell<bool>,
    amplitude: core::cell::Cell<u8>,
    pulse_started: core::cell::Cell<Option<Instant>>,
}

#[cfg(feature = "mock-pacemaker")]
impl PacemakerMock {
    const fn new() -> Self {
        Self {
            dropout_active: core::cell::Cell::new(false),
            amplitude: core::cell::Cell::new(0),
            pulse_started: core::cell::Cell::new(None),
        }
    }

    fn update(&self, amplitude: u8, heartbeat_output: bool) {
        self.amplitude.set(amplitude);
        self.dropout_active.set(!heartbeat_output);
        self.pulse_started.set(None);
    }

    fn read(&self) -> u16 {
        if !self.dropout_active.get() {
            return 0;
        }

        let now = Instant::now();
        let started = match self.pulse_started.get() {
            Some(started) => started,
            None => {
                self.pulse_started.set(Some(now));
                now
            }
        };

        if now.saturating_duration_since(started) < Duration::from_millis(60) {
            (self.amplitude.get() as u16) << 8
        } else {
            0
        }
    }
}

// This creates a default app-descriptor required by the esp-idf bootloader.
// For more information see: <https://docs.espressif.com/projects/esp-idf/en/stable/esp32/api-reference/system/app_image_format.html#application-description>
esp_bootloader_esp_idf::esp_app_desc!();

#[allow(
    clippy::large_stack_frames,
    reason = "it's not unusual to allocate larger buffers etc. in main"
)]
#[esp_rtos::main]
async fn main(spawner: Spawner) {
    // generator version: 1.1.0

    rtt_target::rtt_init_defmt!();

    let config = esp_hal::Config::default().with_cpu_clock(CpuClock::max());
    let peripherals = esp_hal::init(config);

    esp_alloc::heap_allocator!(#[esp_hal::ram(reclaimed)] size: 66320);

    let timg0 = TimerGroup::new(peripherals.TIMG0);
    let sw_interrupt =
        esp_hal::interrupt::software::SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
    esp_rtos::start(timg0.timer0, sw_interrupt.software_interrupt0);

    info!("Embassy initialized!");

    wifi::start_wifi(&spawner, peripherals.WIFI).await;

    // standard spawner
    let _ = spawner;

    let priority_executor = Box::leak(Box::new(esp_rtos::embassy::InterruptExecutor::new(
        sw_interrupt.software_interrupt1,
    )));

    if let Err(e) = spawner.spawn(leds_task(peripherals.RMT, peripherals.GPIO10.into())) {
        error!("Failed to start leds task: {:?}", e);
    }

    if let Err(e) = spawner.spawn(display_task(
        peripherals.I2C0.into(),
        peripherals.GPIO6.into(),
        peripherals.GPIO5.into(),
    )) {
        error!("Failed to start display task: {:?}", e);
    }

    // Wait two seconds for everything (including pacemaker) to initialize
    Timer::after_secs(2).await;

    let priority_spawner = priority_executor.start(interrupt::Priority::Priority15);
    priority_spawner.must_spawn(output_task(
        peripherals.LEDC,
        peripherals.GPIO3.into(),
        peripherals.ADC1,
        peripherals.GPIO2,
    ));
}

#[embassy_executor::task]
async fn leds_task(rmt: RMT<'static>, pin: AnyPin<'static>) {
    let freq = Rate::from_mhz(80);
    let rmt = match Rmt::new(rmt, freq) {
        Ok(rmt) => rmt,
        Err(e) => {
            error!("Failed to initialize remote peripheral: {:?}", e);
            return;
        }
    }
    .into_async();
    let tx_config = TxChannelConfig::default().with_clk_divider(8);
    let channel = match rmt.channel0.configure_tx(pin, tx_config) {
        Ok(channel) => channel,
        Err(e) => {
            error!("Failed to configure transmit channel for LEDs: {:?}", e);
            return;
        }
    };

    let driver = LedDriver::<PL9823>::new(channel);
    let mut leds = LedManager::new(driver);

    if let Err(e) = leds.start().await {
        error!("LEDs task crashed: {:?}", e);
    }
}

#[embassy_executor::task]
async fn display_task(i2c: AnyI2c<'static>, scl: AnyPin<'static>, sda: AnyPin<'static>) {
    let mut display = Display::new(i2c, scl, sda).await;
    let display = match display.as_mut() {
        Ok(display) => display,
        Err(e) => {
            error!("Failed to initialize display: {:?}", e);
            return;
        }
    };
    info!("Initialized display");

    if let Err(e) = display.start().await {
        error!("Display task crashed: {:?}", e);
    }
}

pub fn v_into_percentage(v: u16, v_max: u16) -> u16 {
    if v >= v_max {
        // would otherwise overflow; clamp to MAX instead
        if v > v_max {
            warn!(
                "Read higher than expected value on ADC input: V = {}, V_max = {}",
                v, v_max
            );
        }
        return u16::MAX;
    }
    (((v as u32) << 16) / (v_max as u32)) as u16
}

#[embassy_executor::task]
async fn output_task(
    ledc: LEDC<'static>,
    output_pin: AnyPin<'static>,
    _adc: ADC1<'static>,
    _input_pin: GPIO2<'static>,
) {
    #[cfg(not(feature = "mock-pacemaker"))]
    const V_REF: u16 = 1550; // Maximum input voltage in mV at filtered divider

    #[cfg(not(feature = "mock-pacemaker"))]
    let mut config = AdcConfig::new();
    #[cfg(not(feature = "mock-pacemaker"))]
    let mut input_pin =
        config.enable_pin_with_cal::<_, AdcCalCurve<_>>(_input_pin, Attenuation::_6dB);
    #[cfg(not(feature = "mock-pacemaker"))]
    let mut adc = Adc::new(_adc, config).into_async();
    #[cfg(not(feature = "mock-pacemaker"))]
    let mut read = async || v_into_percentage(adc.read_oneshot(&mut input_pin).await, V_REF);
    #[cfg(feature = "mock-pacemaker")]
    let mock_pacemaker = PacemakerMock::new();
    #[cfg(feature = "mock-pacemaker")]
    let mut read = async || mock_pacemaker.read();

    #[cfg(feature = "mock-pacemaker")]
    warn!("Mock pacemaker enabled; GPIO2 input is ignored");

    let mut ledc = Ledc::new(ledc);
    ledc.set_global_slow_clock(LSGlobalClkSource::APBClk);

    let mut ls_timer0 = ledc.timer::<LowSpeed>(timer::Number::Timer0);
    ls_timer0
        .configure(timer::config::Config {
            duty: timer::config::Duty::Duty8Bit,
            clock_source: timer::LSClockSource::APBClk,
            frequency: Rate::from_khz(312),
        })
        .unwrap();

    let mut channel0 = ledc.channel(channel::Number::Channel0, output_pin);
    channel0
        .configure(channel::config::Config {
            timer: &ls_timer0,
            duty_pct: 100,
            drive_mode: esp_hal::gpio::DriveMode::PushPull,
        })
        .unwrap();
    let mut write = |v| {
        channel0.set_duty_hw(v as u32);
        debug!("Set duty to {}", v);
    };

    let display_update = UPDATE_CHANNEL.immediate_publisher();

    let death = output::simulate_heart_with_events(
        &mut read,
        &mut write,
        v_into_percentage(1500, 5000),
        HeartbeatGenerator::<cardiac_model::config::DefaultMode<'static>>::default(),
        DropoutGenerator::default(),
        |delta, value, output| {
            #[cfg(feature = "mock-pacemaker")]
            mock_pacemaker.update(value, output);

            display_update.publish_immediate(Update::NewBeat {
                value,
                output,
                delta_ms: delta.as_millis() as u16,
            })
        },
        heart::web::record_simulation_event,
    )
    .await;

    display_update.publish_immediate(Update::Death(death));

    info!("Died: {}", death);
}
