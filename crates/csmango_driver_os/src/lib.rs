//! The one crate that asks the operating system anything.

mod hlae_script;
mod instance;
mod machine;
mod recorder;
mod settings;
mod worker;

pub use hlae_script::{
    HlaePlaces, HlaeScript, RECORD_ENTRY, SCRIPT_FOLDER, ScriptFile, WATCH_ENTRY, hlae_arguments,
    hlae_script, hlae_watch_script,
};
pub use instance::{InstanceLock, hold_instance_lock};
pub use machine::open_machine_driver;
pub use recorder::{
    RecorderPlaces, game_listed_in, open_recorder_driver, show_file, steam_folder_in,
    steam_libraries_in,
};
pub use settings::{
    back_up_user_data, open_habits_driver, open_judgments_driver, open_notes_driver,
    open_settings_driver, settings_file,
};
pub use worker::open_worker_driver;
