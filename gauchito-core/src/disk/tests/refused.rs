use std::path::Path;

use crate::disk::Refused;

#[test]
fn every_refusal_is_a_word_of_the_errors_page() {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/content/concepts/errors.md");
    let page = std::fs::read_to_string(page).unwrap();
    let every = [
        Refused::Missing,
        Refused::NotAFile,
        Refused::NotAFolder,
        Refused::Changed,
        Refused::ReadOnly,
        Refused::NoFolder,
        Refused::Exists,
        Refused::InsideItself,
    ];

    for refused in every {
        assert!(page.contains(&format!("| `'{refused}'` |")), "'{refused}' is not in the table of errors.md");
    }
}
