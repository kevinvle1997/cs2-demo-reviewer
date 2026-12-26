use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use strum::EnumIter;

use crate::problem::Problem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter)]
pub enum Language {
    English,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub key: String,
    pub facts: BTreeMap<String, String>,
}

#[derive(Clone)]
pub struct Words {
    sentences: Arc<BTreeMap<String, String>>,
}

/// A language's words. The file is read the first time it is asked for:
/// a view asks for each row it draws, and what it gets is the one copy.
pub fn words_in(language: Language) -> Words {
    static ENGLISH: OnceLock<Words> = OnceLock::new();
    let (read, catalog) = match language {
        Language::English => (&ENGLISH, include_str!("../words/en.toml")),
    };
    read.get_or_init(|| words_of(catalog)).clone()
}

fn words_of(catalog: &str) -> Words {
    let sentences = toml::from_str(catalog)
        .expect("a words file is a flat table of sentences: the words tests hold this");
    Words {
        sentences: Arc::new(sentences),
    }
}

impl Words {
    pub fn sentence(&self, message: &Message) -> String {
        let template = self
            .sentences
            .get(&message.key)
            .expect("every key code names has a sentence: the words tests hold this");
        message
            .facts
            .iter()
            .fold(template.clone(), |sentence, (name, value)| {
                sentence.replace(&format!("{{{name}}}"), value)
            })
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.sentences.keys().map(String::as_str)
    }

    pub fn placeholders(&self, key: &str) -> Option<BTreeSet<String>> {
        self.sentences
            .get(key)
            .map(|sentence| placeholders_in(sentence))
    }
}

fn placeholders_in(sentence: &str) -> BTreeSet<String> {
    sentence
        .split('{')
        .skip(1)
        .filter_map(|after_brace| after_brace.split_once('}'))
        .map(|(name, _)| name.to_owned())
        .collect()
}

pub fn problem_message(problem: &Problem) -> Message {
    let serde_json::Value::Object(mut fields) =
        serde_json::to_value(problem).expect("a Problem holds only numbers and enums")
    else {
        unreachable!("a Problem is a tagged enum, which serializes to a map")
    };
    let Some(serde_json::Value::String(key)) = fields.remove("key") else {
        unreachable!("a Problem's serde tag is its key")
    };
    let facts = fields
        .into_iter()
        .map(|(name, value)| (name, fact_text(&value)))
        .collect();
    Message { key, facts }
}

fn fact_text(value: &serde_json::Value) -> String {
    match value.as_str() {
        Some(text) => text.to_owned(),
        None => value.to_string(),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply<T> {
    pub value: T,
    pub sentences: Vec<String>,
}

impl<T> Reply<T> {
    pub fn of(value: T) -> Self {
        Self {
            value,
            sentences: Vec::new(),
        }
    }
}

pub(crate) fn matches_text(count: usize) -> String {
    if count == 1 {
        return "1 match".to_owned();
    }
    format!("{count} matches")
}

/// "last 3 matches", and "last match" for one.
pub fn last_matches_text(count: usize) -> String {
    if count == 1 {
        return "last match".to_owned();
    }
    format!("last {count} matches")
}

pub(crate) fn times_text(count: u32) -> String {
    if count == 1 {
        return "1 time".to_owned();
    }
    format!("{count} times")
}
