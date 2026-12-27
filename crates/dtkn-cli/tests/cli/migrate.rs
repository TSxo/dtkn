//! `dtkn migrate`.

use std::fs;

use crate::support::{dir, dtkn, fixture, stderr, text};

#[test]
fn migrates_a_document_from_an_earlier_draft() {
    let dir = dir("migrate");
    let (earlier, migrated) = (fixture("earlier.json"), dir.join("migrated.json"));

    let strict = dtkn(&["check", text(&earlier)]);
    let migrate = dtkn(&["migrate", text(&earlier), "--output", text(&migrated)]);
    let checked = dtkn(&["check", text(&migrated)]);
    let again = dtkn(&["migrate", text(&migrated), "--write"]);

    assert_eq!(strict.status.code(), Some(1));
    assert!(stderr(&strict).contains("earlier.json:4:14: color.old: invalid type"));
    assert!(migrate.status.success(), "{}", stderr(&migrate));

    assert_eq!(
        stderr(&migrate).lines().collect::<Vec<_>>(),
        [
            format!(
                "{}:4:14: color.old: rewrote \"#0066ff\" from an earlier draft",
                text(&earlier)
            ),
            format!(
                "{}:7:47: space.small: rewrote \"4px\" from an earlier draft",
                text(&earlier)
            ),
            format!("wrote {} with 2 changes", text(&migrated)),
        ]
    );

    assert!(checked.status.success(), "{}", stderr(&checked));

    assert!(
        stderr(&again).ends_with("needs no change\n"),
        "{}",
        stderr(&again)
    );
}

#[test]
fn places_problems_left_after_migrating_where_they_can_be_fixed() {
    let dir = dir("migrate-places");
    let (compact, resolver) = (dir.join("compact.json"), fixture("tokens.resolver.json"));
    let repeated = dir.join("repeated.json");

    fs::write(
        &compact,
        r#"{"a":{"$type":"number","$value":1},"b":{"$value":"{gone}"}}"#,
    )
    .expect("the document can be written");

    fs::write(
        &repeated,
        "{\n  \"s\": { \"$type\": \"number\", \"$value\": 1 },\n  \"s\": { \"$type\": \"number\", \"$value\": 2 }\n}\n",
    )
    .expect("the document can be written");

    let unchanged = dtkn(&["migrate", text(&compact), "--write"]);
    let printed = dtkn(&["migrate", text(&compact)]);
    let refused = dtkn(&["migrate", text(&resolver)]);
    let duplicated = dtkn(&["migrate", text(&repeated)]);

    let expected = format!("{}:1:41: b: refers to gone", text(&compact));

    assert!(
        stderr(&unchanged).contains(&expected),
        "{}",
        stderr(&unchanged)
    );

    assert!(stderr(&printed).contains(&expected), "{}", stderr(&printed));
    assert_eq!(refused.status.code(), Some(2));

    assert!(
        stderr(&refused).contains("is a resolver document"),
        "{}",
        stderr(&refused)
    );

    assert!(
        stderr(&duplicated).starts_with(&format!(
            "warning: {}:2:3: s: this key is written again later",
            text(&repeated)
        )),
        "{}",
        stderr(&duplicated)
    );
}
