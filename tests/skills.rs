//! `include_skill!` used from another crate, as a plugin uses it, and the
//! README's example skill (`tests/fixtures/skills/vault-opt-in`).

use deckwatch_plugin_sdk::{include_skill, PluginMetadata, SkillFile};

const VAULT_OPT_IN: &str = include_str!("fixtures/skills/vault-opt-in/SKILL.md");

#[test]
fn include_skill_embeds_skill_md() {
    let skill = include_skill!("tests/fixtures/skills/vault-opt-in");
    assert_eq!(skill.name, "vault-opt-in");
    assert_eq!(skill.files, [SkillFile::new("SKILL.md", VAULT_OPT_IN)]);
    assert_eq!(skill.validate("vault"), Ok(()));
    // A trailing `/` or comma makes no difference.
    assert_eq!(
        include_skill!("tests/fixtures/skills/vault-opt-in/",),
        skill
    );
}

#[test]
fn include_skill_embeds_listed_files() {
    let skill = include_skill!(
        "tests/fixtures/skills/vault-check",
        ["references/annotations.md",],
    );
    assert_eq!(skill.name, "vault-check");
    let paths: Vec<&str> = skill.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(paths, ["SKILL.md", "references/annotations.md"]);
    assert_eq!(
        skill.files[1].content,
        include_str!("fixtures/skills/vault-check/references/annotations.md")
    );
    assert_eq!(skill.validate("vault"), Ok(()));
}

/// The README's `metadata()` example and its test, and the README shows the
/// fixture's `SKILL.md` verbatim.
#[test]
fn readme_example() {
    let metadata = PluginMetadata {
        name: "vault".into(),
        skills: vec![include_skill!("tests/fixtures/skills/vault-opt-in")],
        ..Default::default()
    };
    assert_eq!(metadata.validate_skills(), Ok(()));
    let readme = include_str!("../README.md");
    assert!(
        readme.contains(&format!("```markdown\n{VAULT_OPT_IN}```")),
        "README must show tests/fixtures/skills/vault-opt-in/SKILL.md verbatim"
    );
}
