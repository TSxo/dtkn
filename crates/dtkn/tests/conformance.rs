//! Run the community group's test suite in `conformance/2025.10`. Each case
//! must give the result in its manifest. Each invalid case must also fail with
//! the error in `conformance/expected.txt`.

use std::collections::BTreeMap;
use std::error::Error;
use std::fs;
use std::path::Path;

use serde_json::Value as Json;

const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/conformance");

/// Read a token document, or a resolver document if `module` is the resolver.
fn outcome(module: &str, text: &str) -> Result<(), String> {
    let result = if module == "resolver" {
        dtkn::Resolver::parse(text).map(drop)
    } else {
        dtkn::parse(text).map(drop)
    };

    result.map_err(|error| error.to_string())
}

/// The text that each invalid case's error must contain, by `module/id`.
fn expected_errors() -> Result<BTreeMap<String, String>, Box<dyn Error>> {
    let text = fs::read_to_string(Path::new(DIR).join("expected.txt"))?;
    let mut errors = BTreeMap::new();

    for line in text
        .lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
    {
        let (key, error) = line
            .split_once(" | ")
            .ok_or_else(|| format!("malformed line: {line}"))?;

        errors.insert(key.to_owned(), error.to_owned());
    }

    Ok(errors)
}

#[test]
fn conformance_suite() -> Result<(), Box<dyn Error>> {
    let mut errors = expected_errors()?;
    let mut wrong = Vec::new();

    for module in ["format", "resolver"] {
        let dir = Path::new(DIR).join("2025.10").join(module);
        let manifest: Json = serde_json::from_str(&fs::read_to_string(dir.join("manifest.json"))?)?;

        for case in manifest["tests"]
            .as_array()
            .ok_or("the manifest has no tests")?
        {
            let (Some(id), Some(input), Some(kind)) = (
                case["id"].as_str(),
                case["input"].as_str(),
                case["type"].as_str(),
            ) else {
                return Err(format!("malformed case: {case}").into());
            };

            let key = format!("{module}/{id}");
            let found = outcome(module, &fs::read_to_string(dir.join(input))?);
            let expected = errors.remove(&key);

            match (kind, &found, &expected) {
                ("PositiveEvaluationTest", Ok(()), None) => {}
                ("PositiveEvaluationTest", _, Some(_)) => {
                    wrong.push(format!("{key}: valid, but listed in expected.txt"));
                }
                ("NegativeEvaluationTest", _, None) => {
                    wrong.push(format!("{key}: invalid, but not listed in expected.txt"));
                }
                ("NegativeEvaluationTest", Err(error), Some(needle)) if error.contains(needle) => {}
                _ => {
                    let wanted = expected.map_or_else(
                        || "valid".to_owned(),
                        |needle| format!("an error containing {needle:?}"),
                    );

                    wrong.push(format!("{key}: expected {wanted}, found {found:?}"));
                }
            }
        }
    }

    for key in errors.keys() {
        wrong.push(format!(
            "{key}: listed in expected.txt, but not in the suite"
        ));
    }

    assert!(wrong.is_empty(), "{}", wrong.join("\n"));

    Ok(())
}
