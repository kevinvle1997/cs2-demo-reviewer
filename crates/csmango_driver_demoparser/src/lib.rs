//! The one crate that touches demoparser2. Its types and errors stop here.

mod driver;
mod failure;
mod request;

pub use driver::open_demo_driver;
