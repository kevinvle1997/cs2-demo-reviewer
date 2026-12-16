use std::collections::{BTreeMap, BTreeSet};

use strum::EnumIter;

use crate::problem::Problem;

#[derive(Clone, Copy, Debug, PartialEq, Eq, EnumIter)]
pub enum Language {
    English,
}

/// A sentence named by its key, with the facts that fill it.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub key: String,
    pub facts: BTreeMap<String, String>,
}

pub struct Words {
    sentences: BTreeMap<String, String>,
}

pub fn words_in(language: Language) -> Words {
    let catalog = match language {
        Language::English => include_str!("../words/en.toml"),
    };
    let sentences = toml::from_str(catalog)
        .expect("a words file is a flat table of sentences: the words tests hold this");
    Words { sentences }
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

/// What every controller hands back: the answer, and whatever the user
/// should be told beside it, already as sentences in the user's language.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply<T> {
    pub value: T,
    pub sentences: Vec<String>,
}

impl<T> Reply<T> {
    /// A reply with nothing to say beside its answer.
    pub fn of(value: T) -> Self {
        Self {
            value,
            sentences: Vec::new(),
        }
    }
}
