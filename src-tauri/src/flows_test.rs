//! Headless acceptance flows (no GUI). Caught by `cargo test` / `npm run check`.

use crate::apply;
use crate::import_asset::{import_mcp_to, import_skill_to, save_mcp_to, save_rule_to};
use crate::models::{AgentKind, ApplyStatus, AssetInfo, AssetKind, McpManifest, Runtime};
use crate::scan;
use std::fs;
use std::path::Path;

fn write_skill_fixture(parent: &Path, name: &str) {
    let skill = parent.join(name);
    fs::create_dir_all(&skill).unwrap();
    fs::write(
        skill.join("SKILL.md"),
        format!("---\nname: {name}\ndescription: Fixture skill.\n---\n\n# {name}\n"),
    )
    .unwrap();
}

#[test]
fn flow_import_scan_apply_skill_and_mcp() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo");
    let skills = repo.join("skills");
    fs::create_dir_all(&skills).unwrap();

    let src_skill = tmp.path().join("incoming-skill");
    write_skill_fixture(tmp.path(), "incoming-skill");
    import_skill_to(&repo, &src_skill, false).unwrap();

    save_mcp_to(
        &repo,
        &McpManifest {
            name: "demo".into(),
            transport: None,
            command: Some("echo".into()),
            args: vec!["ok".into()],
            env: Default::default(),
            url: None,
            headers: Default::default(),
            auth_type: Some("none".into()),
            auth_hint: None,
            ..Default::default()
        },
        false,
    )
    .unwrap();

    save_rule_to(&repo, "agents-core", "# core rules\n", false).unwrap();
    save_rule_to(&repo, "extra", "# extra\n", false).unwrap();

    let mcp_file = tmp.path().join("other.json");
    fs::write(
        &mcp_file,
        r#"{"mcpServers":{"other":{"type":"stdio","command":"echo","args":["x"]}}}"#,
    )
    .unwrap();
    import_mcp_to(&repo, &mcp_file, false).unwrap();

    let assets = scan::scan_repo(&repo).unwrap();
    let names: Vec<_> = assets
        .iter()
        .map(|asset| format!("{:?}:{}", asset.kind, asset.name))
        .collect::<Vec<_>>();
    assert!(names.iter().any(|name| name == "Skill:incoming-skill"));
    assert!(names.iter().any(|name| name == "Mcp:demo"));
    assert!(names.iter().any(|name| name == "Mcp:other"));
    assert!(names.iter().any(|name| name == "Rule:agents-core"));
    assert!(names.iter().any(|name| name == "Rule:extra"));

    let project = tmp.path().join("project");
    fs::create_dir_all(&project).unwrap();

    let skill = assets
        .iter()
        .find(|asset| asset.kind == AssetKind::Skill && asset.name == "incoming-skill")
        .unwrap();
    let skill_toggle = apply::apply_asset(
        &repo,
        skill,
        &AgentKind::Cursor,
        &Runtime::Native,
        Some(&project),
        true,
    );
    assert_eq!(
        skill_toggle.status,
        ApplyStatus::On,
        "unexpected {:?} {:?}",
        skill_toggle.status,
        skill_toggle.message
    );
    let applied_skill = project
        .join(".cursor")
        .join("skills")
        .join("incoming-skill");
    assert!(applied_skill.join("SKILL.md").is_file());
    let stamped = fs::read_to_string(applied_skill.join("SKILL.md")).unwrap();
    assert!(crate::frontmatter::has_agent_sync_marker(&stamped));

    let mcp = assets
        .iter()
        .find(|asset| asset.kind == AssetKind::Mcp && asset.name == "demo")
        .unwrap();
    let mcp_toggle = apply::apply_asset(
        &repo,
        mcp,
        &AgentKind::Cursor,
        &Runtime::Native,
        Some(&project),
        true,
    );
    assert_eq!(mcp_toggle.status, ApplyStatus::On);
    let cfg = fs::read_to_string(project.join(".cursor").join("mcp.json")).unwrap();
    assert!(cfg.contains("\"demo\""));
    assert!(cfg.contains("_agentSync"));

    let blocked = project.join(".cursor").join("skills").join("blocked");
    fs::create_dir_all(&blocked).unwrap();
    fs::write(blocked.join("owned.txt"), "mine").unwrap();
    write_skill_fixture(&skills, "blocked");
    let blocked_asset = AssetInfo {
        id: "skill:blocked".into(),
        name: "blocked".into(),
        kind: AssetKind::Skill,
        relative_path: "skills/blocked".into(),
        auth_type: None,
        detail: None,
    };
    let skipped = apply::apply_asset(
        &repo,
        &blocked_asset,
        &AgentKind::Cursor,
        &Runtime::Native,
        Some(&project),
        true,
    );
    assert_eq!(skipped.status, ApplyStatus::Skipped);
    assert!(blocked.join("owned.txt").exists());
}

#[test]
fn flow_agent_runtime_pairs_are_distinct() {
    let native = Runtime::Native;
    let wsl = Runtime::Wsl {
        distro: "Ubuntu".into(),
    };
    assert_ne!(native, wsl);
    assert_ne!((AgentKind::Codex, native.clone()), (AgentKind::Codex, wsl));
}
