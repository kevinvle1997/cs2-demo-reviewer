//! Who the user is, worked out without asking: the Steam account that last
//! signed in on this PC, or the one player who is in every demo imported.

use crate::index::MatchRow;
use crate::settings::{MeFound, Settings};
use crate::types::SteamId;

/// A Steam account as Steam's own list of sign-ins names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamAccount {
    pub steam_id: SteamId,
    /// The name the account shows in Steam, which a demo may not use.
    pub name: String,
}

/// Who the app takes the user to be, worked out without asking.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeGuess {
    pub steam_id: SteamId,
    pub found: MeFound,
    /// Steam's name for the account, when Steam is how it was found.
    pub name: Option<String>,
}

/// What the app may take the user to be: the account signed in to Steam
/// on this PC, or else the one player in every match. `None` once the user
/// has said who they are, or that the app's guess was wrong.
pub fn guess_me(
    settings: &Settings,
    signed_in: Option<&SteamAccount>,
    rows: &[MatchRow],
) -> Option<MeGuess> {
    if settings.my_steam_id.is_some() || settings.me_guess_off {
        return None;
    }
    if let Some(account) = signed_in {
        return Some(MeGuess {
            steam_id: account.steam_id,
            found: MeFound::SteamSignIn,
            name: (!account.name.is_empty()).then(|| account.name.clone()),
        });
    }
    Some(MeGuess {
        steam_id: player_in_every_match(rows)?,
        found: MeFound::InEveryMatch,
        name: None,
    })
}

/// One account's entry in `loginusers.vdf`, as it is read.
#[derive(Default)]
struct Entry {
    steam_id: u64,
    name: String,
    most_recent: bool,
    timestamp: u64,
}

/// The account that signed in last, from the text of Steam's
/// `config/loginusers.vdf`: the one marked `MostRecent`, or else the one
/// with the latest `Timestamp`. `None` for text that lists no account.
pub fn signed_in_account(vdf: &str) -> Option<SteamAccount> {
    let entries = vdf_entries(vdf);
    let latest = entries.iter().max_by_key(|entry| entry.timestamp);
    let entry = entries.iter().find(|entry| entry.most_recent).or(latest)?;
    Some(SteamAccount {
        steam_id: SteamId(entry.steam_id),
        name: entry.name.clone(),
    })
}

/// Every account block: a quoted 17 digit Steam ID, then its keys.
fn vdf_entries(vdf: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in vdf.lines() {
        let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        match quoted.as_slice() {
            [id] if is_steam_id(id) => entries.push(Entry {
                steam_id: id.parse().unwrap_or_default(),
                ..Entry::default()
            }),
            [key, value] => {
                if let Some(entry) = entries.last_mut() {
                    keep_value(entry, key, value);
                }
            }
            _ => {}
        }
    }
    entries
}

fn keep_value(entry: &mut Entry, key: &str, value: &str) {
    match key.to_ascii_lowercase().as_str() {
        "personaname" => entry.name = value.to_owned(),
        "mostrecent" => entry.most_recent = value == "1",
        "timestamp" => entry.timestamp = value.parse().unwrap_or_default(),
        _ => {}
    }
}

/// A 64 bit Steam ID of a person: 17 digits starting 7656.
fn is_steam_id(text: &str) -> bool {
    text.len() == 17 && text.starts_with("7656") && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// The one player who is in every match. `None` for fewer than two
/// matches, or when more than one player, or none, is in all of them.
pub fn player_in_every_match(rows: &[MatchRow]) -> Option<SteamId> {
    let (first, rest) = rows.split_first().filter(|(_, rest)| !rest.is_empty())?;
    let mut everywhere = first.lines.iter().map(|line| line.steam_id).filter(|id| {
        rest.iter()
            .all(|row| row.lines.iter().any(|line| line.steam_id == *id))
    });
    let steam_id = everywhere.next()?;
    everywhere.next().is_none().then_some(steam_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_ACCOUNTS: &str = r#""users"
{
	"76561198000000001"
	{
		"AccountName"		"old_login"
		"PersonaName"		"Old Me"
		"RememberPassword"		"1"
		"MostRecent"		"0"
		"Timestamp"		"1700000000"
	}
	"76561198000000002"
	{
		"AccountName"		"main_login"
		"PersonaName"		"darkness01"
		"MostRecent"		"1"
		"Timestamp"		"1600000000"
	}
}
"#;

    #[test]
    fn the_most_recent_account_wins_over_a_later_timestamp() {
        let account = signed_in_account(TWO_ACCOUNTS).expect("an account");
        assert_eq!(account.steam_id, SteamId(76_561_198_000_000_002));
        assert_eq!(account.name, "darkness01");
    }

    #[test]
    fn without_most_recent_the_latest_timestamp_wins() {
        let vdf = TWO_ACCOUNTS.replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
        let account = signed_in_account(&vdf).expect("an account");
        assert_eq!(account.steam_id, SteamId(76_561_198_000_000_001));
    }

    #[test]
    fn a_user_who_said_who_they_are_is_not_guessed() {
        let account = signed_in_account(TWO_ACCOUNTS);
        let chosen = Settings {
            my_steam_id: Some(SteamId(1)),
            ..Settings::default()
        };
        assert_eq!(guess_me(&chosen, account.as_ref(), &[]), None);
        let declined = Settings {
            me_guess_off: true,
            ..Settings::default()
        };
        assert_eq!(guess_me(&declined, account.as_ref(), &[]), None);
        let guess = guess_me(&Settings::default(), account.as_ref(), &[]).expect("a guess");
        assert_eq!(guess.found, MeFound::SteamSignIn);
        assert_eq!(guess.name.as_deref(), Some("darkness01"));
    }

    #[test]
    fn text_without_accounts_names_nobody() {
        assert_eq!(signed_in_account(""), None);
        assert_eq!(signed_in_account("\"users\"\n{\n}\n"), None);
    }
}
