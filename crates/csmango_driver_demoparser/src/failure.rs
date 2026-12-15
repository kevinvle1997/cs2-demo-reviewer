use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};

use csmango_engine::{DriverError, Reason};
use parser::first_pass::read_bits::DemoParserError;

/// Runs one parser call. The parser decodes untrusted bytes and can panic on
/// them, so a panic is contained here and reported like any other failure.
pub(crate) fn contained<T>(
    parse: impl FnOnce() -> Result<T, DemoParserError>,
) -> Result<T, DriverError> {
    match catch_unwind(AssertUnwindSafe(parse)) {
        Ok(Ok(parsed)) => Ok(parsed),
        Ok(Err(error)) => Err(failure(reason_for(&error))),
        Err(panic) => Err(unclaimed(format!(
            "demoparser2 panicked: {}",
            panic_text(panic.as_ref())
        ))),
    }
}

pub(crate) fn failure(reason: Reason) -> DriverError {
    DriverError { reason }
}

pub(crate) fn unclaimed(text: String) -> DriverError {
    failure(Reason::Unclaimed(text))
}

/// What each demoparser2 error means to us. Everything not named here is a
/// failure no one claims, kept with the library's own text.
fn reason_for(error: &DemoParserError) -> Reason {
    let not_a_cs2_demo = matches!(
        error,
        DemoParserError::Source1DemoError | DemoParserError::UnknownFile
    );
    if not_a_cs2_demo {
        return Reason::NotADemo;
    }
    Reason::Unclaimed(format!("demoparser2: {error}"))
}

fn panic_text(panic: &(dyn Any + Send)) -> &str {
    if let Some(text) = panic.downcast_ref::<&str>() {
        return text;
    }
    if let Some(text) = panic.downcast_ref::<String>() {
        return text;
    }
    "no message"
}
