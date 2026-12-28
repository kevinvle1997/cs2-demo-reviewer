//! Looks for new Premier and Competitive matches on the clock's tick, and
//! queues the demos a look downloaded.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use csmango_driver_download::open_download_driver;
use csmango_driver_os::{open_folder_driver, open_premier_record_driver, open_steam_match_driver};
use csmango_engine::{
    Failed, LogEvent, LookEvery, Need, PREMIER_FIRST_LOOK, PcNow, Problem, Reply, Settings,
    next_premier_look, premier_look_after_game, unmet_need,
};
use csmango_feature_import::{
    PremierDrivers, PremierLook, PremierLookController, PremierLookRequest, PremierSetupDrivers,
    queue_downloaded_demos, set_up_premier,
};

use super::{Store, StoreEvent, StoreMessage, keep_its_words, sentence};
use crate::log_file::{append_log, now};

/// Demos a look downloaded wait here for their import, and are removed
/// once it is done: the library keeps its own copy.
const PREMIER_FOLDER: &str = "downloads/premier";
/// The helper asks through Steam, and with CS2 open the two would share
/// one connection to the game coordinator.
const PREMIER_NEEDS: [Need; 2] = [Need::GameClosed, Need::SteamOpen];
const SET_UP_DONE: &str = "Steam helper ready.";
const WAITS_FOR_GAME: &str = "Looks once CS2 is closed.";
const WAITS_FOR_STEAM: &str = "Looks once Steam is open.";

#[derive(Default)]
pub(super) struct Premier {
    looking: bool,
    setting_up: bool,
    /// When the next look is due, in milliseconds since 1970. Set at the
    /// first tick.
    next_look_ms: Option<u64>,
    game_was_running: bool,
    last: Option<LastLook>,
    told: Option<PremierShown>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LastLook {
    /// In milliseconds since 1970.
    pub(crate) at_ms: u64,
    pub(crate) said: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PremierShown {
    pub(crate) set_up: bool,
    pub(crate) setting_up: bool,
    pub(crate) looking: bool,
    pub(crate) last: Option<LastLook>,
    /// Why no look runs now, while one is due.
    pub(crate) waiting: Option<&'static str>,
}

pub(super) struct PremierLookEnded {
    pub(super) looked: Result<Reply<PremierLook>, Failed>,
    pub(super) ran: Duration,
}

impl Store {
    fn premier_folder(&self) -> PathBuf {
        self.data_folder.join(PREMIER_FOLDER)
    }

    fn premier_is_set_up(&self) -> bool {
        open_steam_match_driver(&self.data_folder).is_installed()
    }

    /// On the clock's tick, after the watched folders: the PC's state is
    /// the tick's.
    pub(super) fn premier_tick(&mut self, settings: &Settings) {
        let now_ms = now().0;
        let pc = self.activity.pc;
        let first_look = if settings.premier.no_look_at_start {
            next_premier_look(now_ms, false, settings.premier.look_every)
        } else {
            now_ms + u64::try_from(PREMIER_FIRST_LOOK.as_millis()).unwrap_or(0)
        };
        let mut due = self.activity.premier.next_look_ms.unwrap_or(first_look);
        // A look made sooner by a shorter interval chosen since comes as
        // soon as that interval says.
        if let Some(last) = &self.activity.premier.last {
            due = due.min(next_premier_look(
                last.at_ms,
                false,
                settings.premier.look_every,
            ));
        }
        let game_closed = self.activity.premier.game_was_running && !pc.game_running;
        if game_closed {
            due = premier_look_after_game(now_ms, due);
        }
        self.activity.premier.next_look_ms = Some(due);
        self.activity.premier.game_was_running = pc.game_running;
        let is_due = now_ms >= due;
        let may_look =
            settings.premier.on && !self.activity.premier.looking && self.premier_is_set_up();
        if may_look && is_due && unmet_need(&PREMIER_NEEDS, &pc).is_none() {
            self.start_premier_look(settings);
        }
        self.tell_premier(settings);
    }

    /// Asked from Settings: the next tick looks, once the PC allows it.
    pub(super) fn look_for_premier_now(&mut self) {
        self.activity.premier.next_look_ms = Some(now().0);
        let Some(settings) = self.settings_or_say() else {
            return;
        };
        let pc = self.activity.pc;
        let may_look = !self.activity.premier.looking && self.premier_is_set_up();
        if may_look && unmet_need(&PREMIER_NEEDS, &pc).is_none() {
            self.start_premier_look(&settings);
        }
        self.tell_premier(&settings);
    }

    fn start_premier_look(&mut self, settings: &Settings) {
        self.activity.premier.looking = true;
        let request = LookRequest {
            data_folder: self.data_folder.clone(),
            into: self.premier_folder(),
            settings: settings.clone(),
        };
        let failed = StoreMessage::PremierLooked(Box::new(PremierLookEnded {
            looked: Err(Problem::Unexpected.into()),
            ran: Duration::ZERO,
        }));
        self.on_a_thread("premier look", failed, move |work| {
            let started = Instant::now();
            let looked = look_for_premier_matches(&request);
            let ended = PremierLookEnded {
                looked,
                ran: started.elapsed(),
            };
            let _ = work.send(StoreMessage::PremierLooked(Box::new(ended)));
        });
    }

    pub(super) fn premier_looked(&mut self, ended: PremierLookEnded) {
        self.activity.premier.looking = false;
        let now_ms = now().0;
        self.log_premier_look(&ended);
        let (said, waiting) = match ended.looked {
            Ok(reply) => {
                let look = reply.value;
                self.queue_premier_demos(look.downloaded);
                let said_too = look.problem.as_ref().map(sentence);
                let mut said = reply.sentences;
                said.extend(said_too);
                (said, look.waiting > 0)
            }
            Err(failed) => {
                keep_its_words(&failed, &self.data_folder);
                (vec![sentence(&failed.problem)], false)
            }
        };
        let every = self
            .settings_or_say()
            .map_or_else(LookEvery::default, |settings| settings.premier.look_every);
        self.activity.premier.next_look_ms = Some(next_premier_look(now_ms, waiting, every));
        self.activity.premier.last = Some(LastLook {
            at_ms: now_ms,
            said,
        });
        if let Some(settings) = self.settings_or_say() {
            self.tell_premier(&settings);
        }
    }

    fn queue_premier_demos(&mut self, demos: Vec<PathBuf>) {
        if demos.is_empty() {
            return;
        }
        match queue_downloaded_demos(self.index.as_ref(), demos) {
            Ok(_) => self.tell_imports(),
            Err(problem) => self.say(&problem),
        }
        self.start_a_job_if_none_runs();
    }

    /// A downloaded demo is the library's once imported.
    pub(super) fn let_go_of_premier_demo(&self, demo: &Path) {
        if demo.starts_with(self.premier_folder()) {
            let _ = open_folder_driver(None).remove_file(demo);
        }
    }

    pub(super) fn set_up_premier(&mut self) {
        if self.activity.premier.setting_up {
            return;
        }
        self.activity.premier.setting_up = true;
        let data_folder = self.data_folder.clone();
        let failed = StoreMessage::PremierSetUp(Err(Problem::Unexpected.into()));
        self.on_a_thread("premier setup", failed, move |work| {
            let download = open_download_driver();
            let steam = open_steam_match_driver(&data_folder);
            let drivers = PremierSetupDrivers {
                steam: steam.as_ref(),
                download: download.as_ref(),
            };
            let _ = work.send(StoreMessage::PremierSetUp(set_up_premier(drivers)));
        });
        if let Some(settings) = self.settings_or_say() {
            self.tell_premier(&settings);
        }
    }

    pub(super) fn premier_set_up(&mut self, done: Result<(), Failed>) {
        self.activity.premier.setting_up = false;
        let said = match done {
            Ok(()) => SET_UP_DONE.to_owned(),
            Err(failed) => {
                keep_its_words(&failed, &self.data_folder);
                sentence(&failed.problem)
            }
        };
        self.activity.premier.last = Some(LastLook {
            at_ms: now().0,
            said: vec![said],
        });
        if let Some(settings) = self.settings_or_say() {
            self.tell_premier(&settings);
        }
    }

    /// Tells the window what changed, and nothing on a tick that changed
    /// nothing.
    pub(super) fn tell_premier(&mut self, settings: &Settings) {
        let shown = PremierShown {
            set_up: self.premier_is_set_up(),
            setting_up: self.activity.premier.setting_up,
            looking: self.activity.premier.looking,
            last: self.activity.premier.last.clone(),
            waiting: settings
                .premier
                .on
                .then(|| waiting_line(&self.activity.pc))
                .flatten(),
        };
        if self.activity.premier.told.as_ref() != Some(&shown) {
            self.activity.premier.told = Some(shown.clone());
            self.tell(StoreEvent::Premier(shown));
        }
    }

    fn log_premier_look(&self, ended: &PremierLookEnded) {
        let count = |count: usize| u16::try_from(count).unwrap_or(u16::MAX);
        let ran_ms = u32::try_from(ended.ran.as_millis()).unwrap_or(u32::MAX);
        let event = match &ended.looked {
            Ok(reply) => LogEvent::PremierLooked {
                listed: count(reply.value.listed),
                codes_walked: count(reply.value.codes_walked),
                downloaded: count(reply.value.downloaded.len()),
                waiting: count(reply.value.waiting),
                settled: count(reply.value.settled),
                ran_ms,
                problem: reply.value.problem.clone(),
            },
            Err(failed) => LogEvent::PremierLooked {
                listed: 0,
                codes_walked: 0,
                downloaded: 0,
                waiting: 0,
                settled: 0,
                ran_ms,
                problem: Some(failed.problem.clone()),
            },
        };
        append_log(&self.data_folder, &event);
    }
}

fn waiting_line(pc: &PcNow) -> Option<&'static str> {
    match unmet_need(&PREMIER_NEEDS, pc)? {
        Need::GameClosed => Some(WAITS_FOR_GAME),
        Need::SteamOpen => Some(WAITS_FOR_STEAM),
        Need::Idle(_) | Need::NothingFullScreen => None,
    }
}

struct LookRequest {
    data_folder: PathBuf,
    into: PathBuf,
    settings: Settings,
}

fn look_for_premier_matches(request: &LookRequest) -> Result<Reply<PremierLook>, Failed> {
    let steam = open_steam_match_driver(&request.data_folder);
    let download = open_download_driver();
    let folders = open_folder_driver(None);
    let record = open_premier_record_driver(&request.data_folder);
    let controller = PremierLookController {
        drivers: PremierDrivers {
            steam: steam.as_ref(),
            download: download.as_ref(),
            folders: folders.as_ref(),
            record: record.as_ref(),
        },
    };
    controller.look(&PremierLookRequest {
        settings: &request.settings.premier,
        me: request.settings.my_steam_id,
        into: &request.into,
        now_s: now().0 / 1000,
    })
}
