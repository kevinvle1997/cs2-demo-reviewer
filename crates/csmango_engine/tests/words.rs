use std::collections::BTreeSet;

use csmango_engine::{Language, Problem, last_matches_text, problem_message, words_in};
use strum::IntoEnumIterator;

#[test]
fn every_problem_has_a_sentence_that_takes_exactly_its_facts() {
    let words = words_in(Language::English);
    for problem in Problem::iter() {
        let message = problem_message(&problem);
        let facts: BTreeSet<String> = message.facts.keys().cloned().collect();
        assert_eq!(
            words.placeholders(&message.key),
            Some(facts),
            "words/en.toml has a sentence for {} with one placeholder per fact",
            message.key
        );
    }
}

#[test]
fn a_problem_sentence_has_its_facts_filled_in() {
    let words = words_in(Language::English);
    let problem = Problem::DemoTooLarge {
        megabytes: 3000,
        limit_megabytes: 2048,
    };
    let sentence = words.sentence(&problem_message(&problem));
    assert!(
        sentence.contains("3000 MB") && sentence.contains("2048 MB"),
        "both sizes appear in the sentence, got: {sentence}"
    );
    assert!(
        !sentence.contains('{'),
        "no placeholder is left unfilled, got: {sentence}"
    );
}

#[test]
fn every_language_has_every_key_with_the_same_placeholders() {
    let english = words_in(Language::English);
    for language in Language::iter() {
        let words = words_in(language);
        assert_eq!(
            words.keys().collect::<Vec<_>>(),
            english.keys().collect::<Vec<_>>(),
            "{language:?} has the same keys as English"
        );
        for key in english.keys() {
            assert_eq!(
                words.placeholders(key),
                english.placeholders(key),
                "{language:?} fills {key} from the same facts as English"
            );
        }
    }
}

#[test]
fn one_match_is_said_in_the_singular() {
    assert_eq!(last_matches_text(1), "last match");
    assert_eq!(last_matches_text(5), "last 5 matches");
}
