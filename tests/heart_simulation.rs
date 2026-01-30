// #![no_std]
// #![no_main]

// esp_bootloader_esp_idf::esp_app_desc!();

// #[cfg(test)]
// #[embedded_test::tests(executor = esp_rtos::embassy::Executor::new())]
// mod tests {
//     use core::time::Duration;

//     use defmt::assert_eq;
//     use embassy_time::Instant;
//     use heart::{
//         generator::{Dropout, Heartbeat},
//         output::simulate_heart,
//     };

//     #[init]
//     fn init() {
//         let peripherals = esp_hal::init(esp_hal::Config::default());

//         let timg1 = esp_hal::timer::timg::TimerGroup::new(peripherals.TIMG1);
//         let sw_interrupt =
//             esp_hal::interrupt::software::SoftwareInterruptControl::new(peripherals.SW_INTERRUPT);
//         esp_rtos::start(timg1.timer0, sw_interrupt.software_interrupt0);

//         rtt_target::rtt_init_defmt!();
//     }

//     #[test]
//     async fn good_beats() {
//         let mut sent_beats = Vec::new();
//         simulate_heart(
//             async || {
//                 read = true;
//                 0u16
//             },
//             |v| beats.push(v),
//             0,
//             [Heartbeat {
//                 amplitude: 100,
//                 next_beat: Instant::now(),
//             }]
//             .into_iter(),
//             [Dropout::Beat].into_iter(),
//         )
//         .await;
//     }
// }
