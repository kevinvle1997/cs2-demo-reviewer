//! The one crate that touches demoparser2. Its types and errors stop here.

mod driver;
mod events;
mod failure;
mod projectiles;
mod request;
mod samples;

pub use driver::open_demo_driver;
