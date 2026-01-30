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
use embassy_time::{Duration, Timer};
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
use heart::{cardiac_model, output};
use panic_rtt_target as _;

extern crate alloc;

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

    let radio_init = esp_radio::init().expect("Failed to initialize Wi-Fi/BLE controller");
    let (mut _wifi_controller, _interfaces) =
        esp_radio::wifi::new(&radio_init, peripherals.WIFI, Default::default())
            .expect("Failed to initialize Wi-Fi controller");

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
    adc: ADC1<'static>,
    input_pin: GPIO2<'static>,
) {
    const V_REF: u16 = 1550; // Maximum input voltage in mV at filtered divider

    let mut config = AdcConfig::new();
    let mut input_pin =
        config.enable_pin_with_cal::<_, AdcCalCurve<_>>(input_pin, Attenuation::_6dB);
    let mut adc = Adc::new(adc, config).into_async();
    let mut read = async || v_into_percentage(adc.read_oneshot(&mut input_pin).await, V_REF);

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

    let death = output::simulate_heart(
        &mut read,
        &mut write,
        v_into_percentage(1500, 5000),
        HeartbeatGenerator::<cardiac_model::config::DefaultMode<'static>>::default(),
        DropoutGenerator::default(),
        |delta, value, output| {
            display_update.publish_immediate(Update::NewBeat {
                value,
                output,
                delta_ms: delta.as_millis() as u16,
            })
        },
    )
    .await;

    display_update.publish_immediate(Update::Death(death));

    info!("Died: {}", death);
}
