//! The one crate that asks the operating system anything.

mod instance;
mod machine;
mod settings;
mod worker;

pub use instance::{InstanceLock, hold_instance_lock};
pub use machine::open_machine_driver;
pub use settings::{open_judgments_driver, open_settings_driver};
pub use worker::open_worker_driver;
