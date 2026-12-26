//! Checking a decoded value against the ranges the specification gives.

/// The result of checking a value, with a message if it is not valid.
pub type Check = Result<(), String>;

/// Check that `value` is a finite number. `what` names it in the message.
pub fn finite(value: f64, what: &str) -> Check {
    if value.is_finite() {
        Ok(())
    } else {
        Err(format!("{what} must be a finite number"))
    }
}

/// Check that `value` is from `low` to `high`. `what` names it in the message.
pub fn within(value: f64, low: f64, high: f64, what: &str) -> Check {
    if (low..=high).contains(&value) {
        Ok(())
    } else {
        Err(format!("{what} must be from {low} to {high}"))
    }
}
