#![no_std]

pub mod cardiac_model;
#[cfg(feature = "firmware")]
pub mod display;
#[cfg(feature = "firmware")]
pub mod leds;
pub mod output;
#[cfg(feature = "firmware")]
pub mod update;
#[cfg(feature = "firmware")]
pub mod web;
#[cfg(feature = "firmware")]
pub mod wifi;
