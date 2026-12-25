use crate::index::MatchRow;
use crate::settings::{MeFound, Settings};
use crate::types::SteamId;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SteamAccount {
    pub steam_id: SteamId,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MeGuess {
    pub steam_id: SteamId,
    pub found: MeFound,
    pub name: Option<String>,
}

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

#[derive(Default)]
struct Entry {
    steam_id: u64,
    name: String,
    most_recent: bool,
    timestamp: u64,
}

pub fn signed_in_account(vdf: &str) -> Option<SteamAccount> {
    let entries = vdf_entries(vdf);
    let latest = entries.iter().max_by_key(|entry| entry.timestamp);
    let entry = entries.iter().find(|entry| entry.most_recent).or(latest)?;
    Some(SteamAccount {
        steam_id: SteamId(entry.steam_id),
        name: entry.name.clone(),
    })
}

fn vdf_entries(vdf: &str) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for line in vdf.lines() {
        let quoted: Vec<&str> = line.split('"').skip(1).step_by(2).collect();
        match quoted.as_slice() {
            [id] if is_steam_id(id) => entries.push(Entry {
                steam_id: id
                    .parse()
                    .expect("a Steam ID is 17 digits, which fit a u64"),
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

fn is_steam_id(text: &str) -> bool {
    text.len() == 17 && text.starts_with("7656") && text.bytes().all(|byte| byte.is_ascii_digit())
}

fn player_in_every_match(rows: &[MatchRow]) -> Option<SteamId> {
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
        assert_eq!(
            account.steam_id,
            SteamId(76_561_198_000_000_002),
            "the account marked most recent"
        );
        assert_eq!(account.name, "darkness01", "with its persona name");
    }

    #[test]
    fn without_most_recent_the_latest_timestamp_wins() {
        let vdf = TWO_ACCOUNTS.replace("\"MostRecent\"\t\t\"1\"", "\"MostRecent\"\t\t\"0\"");
        let account = signed_in_account(&vdf).expect("an account");
        assert_eq!(
            account.steam_id,
            SteamId(76_561_198_000_000_001),
            "the account with the later timestamp"
        );
    }

    #[test]
    fn a_user_who_said_who_they_are_is_not_guessed() {
        let account = signed_in_account(TWO_ACCOUNTS);
        let chosen = Settings {
            my_steam_id: Some(SteamId(1)),
            ..Settings::default()
        };
        assert_eq!(
            guess_me(&chosen, account.as_ref(), &[]),
            None,
            "a chosen Steam ID is not guessed over"
        );
        let declined = Settings {
            me_guess_off: true,
            ..Settings::default()
        };
        assert_eq!(
            guess_me(&declined, account.as_ref(), &[]),
            None,
            "a user who turned guessing off is not guessed"
        );
        let guess = guess_me(&Settings::default(), account.as_ref(), &[]).expect("a guess");
        assert_eq!(
            guess.found,
            MeFound::SteamSignIn,
            "the guess comes from Steam's sign-in"
        );
        assert_eq!(
            guess.name.as_deref(),
            Some("darkness01"),
            "under the signed-in name"
        );
    }

    #[test]
    fn text_without_accounts_names_nobody() {
        assert_eq!(signed_in_account(""), None, "an empty file");
        assert_eq!(
            signed_in_account("\"users\"\n{\n}\n"),
            None,
            "a file with no accounts"
        );
    }
}
