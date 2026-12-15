use csmango_engine::{LogEvent, UnixMillis, write_log_line};
use strum::IntoEnumIterator;

#[test]
fn every_log_event_is_written_as_one_line_of_json_with_its_level_and_outcome() {
    for event in LogEvent::iter() {
        let mut written = Vec::new();
        write_log_line(&mut written, UnixMillis(1_797_310_000_000), &event)
            .expect("writing to memory cannot fail");
        let text = String::from_utf8(written).expect("a log line is UTF-8");
        assert_eq!(
            text.matches('\n').count(),
            1,
            "{event:?} is exactly one line"
        );
        let line: serde_json::Value = serde_json::from_str(&text).expect("a log line is JSON");
        for field in ["at_ms", "level", "outcome", "event"] {
            assert!(
                line.get(field).is_some(),
                "{event:?} carries {field}, got: {text}"
            );
        }
    }
}
