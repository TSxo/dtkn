//! Print what `dtkn check` finds, for people or for other tools.

use std::fmt::Write as _;

use clap::ValueEnum;
use dtkn::Rule;
use serde::Serialize;

use crate::failure::Failure;

/// How to print what a check finds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, ValueEnum)]
pub enum Style {
    /// One line for each problem.
    #[default]
    Text,

    /// A JSON list, for other tools.
    Json,

    /// GitHub Actions commands, which mark each problem on the pull request.
    Github,
}

/// How serious a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    /// The document does not follow the specification.
    Error,

    /// Found by a lint rule. The document is valid, but this is probably a
    /// mistake.
    Warning,

    /// A value converted from an earlier draft.
    Note,
}

/// One thing that a check found.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize)]
pub struct Diagnostic {
    /// Whether it is an error, a warning, or a note.
    pub severity: Severity,

    /// The file it is in, if any.
    pub file: Option<String>,

    /// The line, starting from 1, if known.
    pub line: Option<usize>,

    /// The character in the line, starting from 1, if known.
    pub column: Option<usize>,

    /// The dotted path of the token or group, if any.
    pub path: Option<String>,

    /// The name of the lint rule, such as `duplicate-key`, or of the kind of
    /// note.
    pub code: Option<&'static str>,

    /// The lint rule that found it, if one did.
    #[serde(skip)]
    pub rule: Option<Rule>,

    /// For a resolver document, the contexts it was found with, such as
    /// `theme=dark, size=large`.
    pub inputs: Option<String>,

    /// What was found.
    pub message: String,

    /// The line to print for people, without the severity.
    #[serde(skip)]
    pub text: String,
}

impl Diagnostic {
    /// A diagnostic for one problem or note.
    pub fn of(severity: Severity, problem: &dtkn::Problem) -> Self {
        let position = problem.position();

        Self {
            severity,
            file: problem.file().map(str::to_owned),
            line: position.map(|position| position.line),
            column: position.map(|position| position.column),
            path: Some(problem.path().to_owned()).filter(|path| !path.is_empty()),
            code: problem.code(),
            rule: problem.rule(),
            inputs: None,
            message: problem.message().to_owned(),
            text: problem.to_string(),
        }
    }

    /// A warning about the configuration, not a document. `rule` is the rule it
    /// is about.
    pub fn about(rule: Rule, message: String) -> Self {
        Self {
            severity: Severity::Warning,
            file: None,
            line: None,
            column: None,
            path: None,
            code: Some(rule.name()),
            rule: Some(rule),
            inputs: None,
            text: message.clone(),
            message,
        }
    }

    /// The errors to report for a failure. An invalid document has one for each
    /// problem. Any other failure has one.
    pub fn failed(failure: &Failure, file: &str) -> Vec<Self> {
        if let Failure::Invalid(error) = failure {
            return error
                .problems()
                .iter()
                .map(|problem| Self::of(Severity::Error, problem))
                .collect();
        }

        let message = match failure {
            Failure::File { error, .. } => error.to_string(),
            failure => failure.to_string(),
        };

        vec![Self {
            severity: Severity::Error,
            file: Some(file.to_owned()),
            line: None,
            column: None,
            path: None,
            code: None,
            rule: None,
            inputs: None,
            text: failure.to_string(),
            message,
        }]
    }

    /// Say which contexts this was found with.
    pub fn with(mut self, inputs: Option<String>) -> Self {
        self.inputs = inputs;

        self
    }
}

/// Print as text. Warnings and notes start with their severity, and end with
/// their code. An error from a lint rule also ends with its code.
pub fn text(diagnostics: &[Diagnostic]) -> String {
    let mut text = String::new();
    let mut inputs = None;

    for diagnostic in diagnostics {
        if let Some(described) = &diagnostic.inputs
            && inputs != Some(described)
        {
            let _ = writeln!(text, "with {described}:");
        }

        inputs = diagnostic.inputs.as_ref();

        let label = match diagnostic.severity {
            Severity::Error => "",
            Severity::Warning => "warning: ",
            Severity::Note => "note: ",
        };

        let code = match (diagnostic.severity, diagnostic.code) {
            (Severity::Warning | Severity::Note, Some(code)) => format!(" [{code}]"),
            (Severity::Error, Some(code)) if diagnostic.rule.is_some() => format!(" [{code}]"),
            _ => String::new(),
        };

        let _ = writeln!(text, "{label}{}{code}", diagnostic.text);
    }

    text
}

/// Print as a JSON list, with one object for each finding.
pub fn json(diagnostics: &[Diagnostic]) -> String {
    format!("{:#}\n", serde_json::json!(diagnostics))
}

/// Print as GitHub Actions commands, such as `::error
/// file=tokens.json,line=4,col=15,title=dtkn::color.text: …`.
pub fn github(diagnostics: &[Diagnostic]) -> String {
    let mut text = String::new();

    for diagnostic in diagnostics {
        let command = match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Note => "notice",
        };

        let mut properties = Vec::new();

        if let Some(file) = &diagnostic.file {
            properties.push(format!("file={}", property(file)));
        }

        if let Some(line) = diagnostic.line {
            properties.push(format!("line={line}"));
        }

        if let Some(column) = diagnostic.column {
            properties.push(format!("col={column}"));
        }

        let title = diagnostic
            .code
            .map_or_else(|| "dtkn".to_owned(), |code| format!("dtkn {code}"));

        properties.push(format!("title={}", property(&title)));

        let mut message = String::new();

        if let Some(inputs) = &diagnostic.inputs {
            let _ = write!(message, "with {inputs}: ");
        }

        if let Some(path) = &diagnostic.path {
            let _ = write!(message, "{path}: ");
        }

        message.push_str(&diagnostic.message);

        let _ = writeln!(
            text,
            "::{command} {}::{}",
            properties.join(","),
            data(&message)
        );
    }

    text
}

/// Escape the message of a GitHub Actions command.
fn data(text: &str) -> String {
    text.replace('%', "%25")
        .replace('\r', "%0D")
        .replace('\n', "%0A")
}

/// Escape a property of a GitHub Actions command. It needs more escaping than
/// the message, because of its separators.
fn property(text: &str) -> String {
    data(text).replace(':', "%3A").replace(',', "%2C")
}

#[cfg(test)]
mod tests {
    use dtkn::Rule;

    use super::{Diagnostic, Severity, github, json, text};

    fn warning() -> Diagnostic {
        Diagnostic {
            severity: Severity::Warning,
            file: Some("a,b.json".to_owned()),
            line: Some(4),
            column: Some(15),
            path: Some("color.text".to_owned()),
            code: Some("deprecated-reference"),
            rule: Some(Rule::DeprecatedReference),
            inputs: Some("theme=dark".to_owned()),
            message: "refers to old, 100% deprecated".to_owned(),
            text: "a,b.json:4:15: color.text: refers to old, 100% deprecated".to_owned(),
        }
    }

    #[test]
    fn writes_text_with_severity_code_and_inputs() {
        assert_eq!(
            text(&[warning()]),
            "with theme=dark:\nwarning: a,b.json:4:15: color.text: refers to old, 100% deprecated \
             [deprecated-reference]\n"
        );
    }

    #[test]
    fn writes_a_denied_lint_as_an_error_with_its_code() {
        let denied = Diagnostic {
            severity: Severity::Error,
            inputs: None,
            ..warning()
        };

        assert_eq!(
            text(&[denied]),
            "a,b.json:4:15: color.text: refers to old, 100% deprecated [deprecated-reference]\n"
        );
    }

    #[test]
    fn writes_json_without_the_text_form() {
        let written: serde_json::Value = serde_json::from_str(&json(&[warning()])).expect("JSON");

        assert_eq!(written[0]["severity"], "warning");
        assert_eq!(written[0]["line"], 4);
        assert_eq!(written[0].get("text"), None);
    }

    #[test]
    fn escapes_github_workflow_commands() {
        assert_eq!(
            github(&[warning()]),
            "::warning file=a%2Cb.json,line=4,col=15,title=dtkn deprecated-reference::with \
             theme=dark: color.text: refers to old, 100%25 deprecated\n"
        );
    }
}
