//! The one crate that asks the operating system anything.

mod fill;
mod folders;
mod hlae_script;
mod idle;
mod instance;
mod machine;
mod pixels;
mod recorder;
mod settings;
mod updater;
mod video;
mod worker;

pub use fill::{Crop, crop_in, fill_clip, fill_filter, frame_size_in};
pub use folders::open_folder_driver;
pub use hlae_script::{
    HlaePlaces, HlaeScript, RECORD_ENTRY, SCRIPT_FOLDER, ScriptFile, WATCH_ENTRY, hlae_arguments,
    hlae_script, hlae_watch_script, steam_environment,
};
pub use idle::idle_time;
pub use instance::{InstanceLock, hold_instance_lock};
pub use machine::open_machine_driver;
pub use pixels::{PixelMode, draw_at_screen_pixels};
pub use recorder::{
    RecorderPlaces, game_listed_in, install_tools, open_recorder_driver, show_file,
    steam_folder_in, steam_libraries_in, steam_listed_in, steam_sign_ins,
};
pub use settings::{
    back_up_user_data, open_clip_queue_driver, open_habits_driver, open_judgments_driver,
    open_notes_driver, open_settings_driver, settings_file,
};
pub use updater::start_updater;
pub use video::{next_jpeg, open_video_driver};
pub use worker::open_worker_driver;
