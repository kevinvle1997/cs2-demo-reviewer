use std::path::PathBuf;
use std::time::{Duration, Instant};

use csmango_driver_download::open_download_driver;
use csmango_driver_os::downloads_folder;
use csmango_engine::{
    FaceitAsk, FaceitMatch, Failed, ListDays, LogEvent, MatchRow, Problem, Settings, SteamId,
    UnixMillis, faceit_matches, faceit_not_imported, read_settings,
};

use super::{Store, StoreEvent, StoreMessage, keep_its_words, now, sentence};
use crate::log_file::append_log;

/// What the Matches screen shows of the user's FACEIT matches.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FaceitShown {
    pub(crate) looking: bool,
    /// The matches with no stored demo, newest first, from the last look
    /// that worked.
    pub(crate) new: Vec<FaceitMatch>,
    /// How many matches of the last month that look found in all.
    pub(crate) found: usize,
    pub(crate) looked_at: Option<UnixMillis>,
    /// Why the last look failed, when it did.
    pub(crate) said: Option<String>,
    /// Where a browser saves the demo, which is watched once the user asks
    /// for one.
    pub(crate) downloads: Option<PathBuf>,
}

pub(super) struct FaceitLook {
    asked: Asked,
    looked: Result<Vec<FaceitMatch>, Failed>,
    took: Duration,
}

/// The key and the player a look was made with. Another pair is looked
/// for at once.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    api_key: String,
    me: SteamId,
}

#[derive(Default)]
pub(super) struct Faceit {
    looking: bool,
    last_asked: Option<Asked>,
    last_try: Option<Instant>,
    found: Vec<FaceitMatch>,
    looked_at: Option<UnixMillis>,
    said: Option<String>,
}

impl Faceit {
    fn forget_the_list(&mut self) {
        // A look on its way still ends, and says it has.
        let Self {
            looking: _,
            last_asked,
            last_try,
            found,
            looked_at,
            said,
        } = self;
        *last_asked = None;
        *last_try = None;
        found.clear();
        *looked_at = None;
        *said = None;
    }
}

fn asked_of(settings: &Settings) -> Option<Asked> {
    Some(Asked {
        api_key: settings.faceit.api_key.clone()?,
        me: settings.my_steam_id?,
    })
}

impl Store {
    /// Looks at once when the key or the player changed, and as often as
    /// the user asked after.
    pub(super) fn faceit_tick(&mut self, settings: &Settings) {
        let Some(asked) = asked_of(settings) else {
            return self.forget_faceit();
        };
        let is_another = self.faceit.last_asked.as_ref() != Some(&asked);
        let every = settings.faceit.look_every.interval();
        let is_due = match (self.faceit.last_try, every) {
            (None, _) => true,
            (Some(tried), Some(every)) => tried.elapsed() >= every,
            (Some(_), None) => false,
        };
        if is_another || is_due {
            self.look_at_faceit(asked);
        }
    }

    pub(super) fn check_faceit_now(&mut self) {
        let Some(settings) = self.settings_or_say() else {
            return;
        };
        if let Some(asked) = asked_of(&settings) {
            self.look_at_faceit(asked);
        }
    }

    fn forget_faceit(&mut self) {
        if self.faceit.last_asked.is_none() && self.faceit.found.is_empty() {
            return;
        }
        self.faceit.forget_the_list();
        self.tell_faceit(&[]);
    }

    fn look_at_faceit(&mut self, asked: Asked) {
        if self.faceit.looking {
            return;
        }
        self.faceit.looking = true;
        self.faceit.last_asked = Some(asked.clone());
        self.faceit.last_try = Some(Instant::now());
        let failed = StoreMessage::FaceitLooked(Box::new(FaceitLook {
            asked: asked.clone(),
            looked: Err(Problem::Unexpected.into()),
            took: Duration::ZERO,
        }));
        self.on_a_thread("faceit", failed, move |work| {
            let started = Instant::now();
            let download = open_download_driver();
            let ask = FaceitAsk {
                api_key: &asked.api_key,
                me: asked.me,
            };
            let looked = faceit_matches(ask, download.as_ref());
            let look = FaceitLook {
                asked,
                looked,
                took: started.elapsed(),
            };
            let _ = work.send(StoreMessage::FaceitLooked(Box::new(look)));
        });
        self.tell_faceit_with_the_index();
    }

    pub(super) fn faceit_looked(&mut self, look: FaceitLook) {
        self.faceit.looking = false;
        let rows = self.index.matches().unwrap_or_default();
        self.log_faceit_look(&look, &rows);
        // A look made with a key the user has since changed says nothing
        // about the new one, which is looked for next.
        if self.faceit.last_asked.as_ref() != Some(&look.asked) {
            return self.tell_faceit(&rows);
        }
        match look.looked {
            Ok(found) => {
                self.faceit.found = found;
                self.faceit.looked_at = Some(now());
                self.faceit.said = None;
            }
            Err(failed) => {
                keep_its_words(&failed, &self.data_folder);
                self.faceit.said = Some(sentence(&failed.problem));
            }
        }
        self.tell_faceit(&rows);
    }

    fn log_faceit_look(&self, look: &FaceitLook, rows: &[MatchRow]) {
        let (matches, not_imported) = match &look.looked {
            Ok(found) => (found.len(), faceit_not_imported(found, rows).len()),
            Err(_) => (0, 0),
        };
        let event = LogEvent::FaceitLooked {
            matches: u16::try_from(matches).unwrap_or(u16::MAX),
            not_imported: u16::try_from(not_imported).unwrap_or(u16::MAX),
            took_ms: u32::try_from(look.took.as_millis()).unwrap_or(u32::MAX),
            problem: look
                .looked
                .as_ref()
                .err()
                .map(|failed| failed.problem.clone()),
        };
        append_log(&self.data_folder, &event);
    }

    /// Nothing is said of FACEIT to a user who gave no key.
    pub(super) fn tell_faceit_when_listed(&self, rows: &[MatchRow]) {
        if self.faceit.last_asked.is_some() {
            self.tell_faceit(rows);
        }
    }

    pub(super) fn tell_faceit_with_the_index(&self) {
        let rows = self.index.matches().unwrap_or_default();
        self.tell_faceit(&rows);
    }

    /// The matches found that started within the days the user lists.
    fn faceit_listed(&self) -> Vec<FaceitMatch> {
        let days = read_settings(self.files.settings.as_ref()).map_or_else(
            |_| ListDays::default(),
            |settings| settings.faceit.list_days,
        );
        let now = now();
        let found = self.faceit.found.iter();
        found
            .filter(|found| days.lists(found.started, now))
            .cloned()
            .collect()
    }

    /// Told again whenever the list of matches changes, so a match drops
    /// off once its demo is imported.
    fn tell_faceit(&self, rows: &[MatchRow]) {
        let faceit = &self.faceit;
        self.tell(StoreEvent::Faceit(Box::new(FaceitShown {
            looking: faceit.looking,
            new: faceit_not_imported(&self.faceit_listed(), rows),
            found: faceit.found.len(),
            looked_at: faceit.looked_at,
            said: faceit.said.clone(),
            downloads: downloads_folder(),
        })));
    }
}
