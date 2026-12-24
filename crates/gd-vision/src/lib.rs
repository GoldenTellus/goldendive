//! Vision grounding parsing, coordinate conversion and token metering.
#![forbid(unsafe_code)]

pub mod grounding;
pub mod meter;

pub use grounding::{
    image_size, parse_pair, parse_pairs, parse_yes, to_pixels, Convention, ImageSize, PixelPoint,
};
pub use meter::TokenMeter;
