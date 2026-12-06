//! Lightweight YAML frontmatter helpers for SKILL.md (no full YAML crate).

pub const AGENT_SYNC_KEY: &str = "agentSync";

/// True when frontmatter contains `agentSync: true` (also accepts yes/1).
pub fn has_agent_sync_marker(content: &str) -> bool {
    let Some((map, _)) = split_frontmatter(content) else {
        return false;
    };
    map.iter().any(|(k, v)| {
        k == AGENT_SYNC_KEY && matches!(v.as_str(), "true" | "True" | "TRUE" | "yes" | "1")
    })
}

/// Ensure `agentSync: true` is present in frontmatter. Source body otherwise preserved.
pub fn ensure_agent_sync_marker(content: &str) -> String {
    if let Some((mut map, body)) = split_frontmatter(content) {
        upsert_agent_sync(&mut map);
        return join_frontmatter(&map, &body);
    }
    let mut map = Vec::new();
    upsert_agent_sync(&mut map);
    let body = content.trim_start_matches('\u{feff}');
    join_frontmatter(&map, body)
}

fn upsert_agent_sync(map: &mut Vec<(String, String)>) {
    if let Some((_, v)) = map.iter_mut().find(|(k, _)| k == AGENT_SYNC_KEY) {
        *v = "true".into();
    } else {
        map.push((AGENT_SYNC_KEY.into(), "true".into()));
    }
}

fn split_frontmatter(content: &str) -> Option<(Vec<(String, String)>, String)> {
    let text = content.trim_start_matches('\u{feff}');
    if !text.starts_with("---") {
        return None;
    }
    let after_open = text.get(3..)?;
    let after_open = after_open
        .strip_prefix("\r\n")
        .or_else(|| after_open.strip_prefix('\n'))?;

    let (yaml, body) = if let Some(i) = after_open.find("\n---\r\n") {
        (&after_open[..i], &after_open[i + "\n---\r\n".len()..])
    } else if let Some(i) = after_open.find("\n---\n") {
        (&after_open[..i], &after_open[i + "\n---\n".len()..])
    } else if after_open.starts_with("---\r\n") {
        ("", &after_open["---\r\n".len()..])
    } else if after_open.starts_with("---\n") {
        ("", &after_open["---\n".len()..])
    } else {
        return None;
    };

    let mut map = Vec::new();
    for line in yaml.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        map.push((k.trim().to_string(), v.trim().to_string()));
    }
    Some((map, body.to_string()))
}

fn join_frontmatter(map: &[(String, String)], body: &str) -> String {
    let mut out = String::from("---\n");
    for (k, v) in map {
        out.push_str(k);
        out.push(':');
        if !v.is_empty() {
            out.push(' ');
            out.push_str(v);
        }
        out.push('\n');
    }
    out.push_str("---\n");
    if body.is_empty() {
        return out;
    }
    if body.starts_with('\n') {
        out.push_str(body);
    } else {
        out.push('\n');
        out.push_str(body);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_marker_in_existing_frontmatter() {
        let raw = "---\nname: ui-ux\nagentSync: true\n---\n\nbody\n";
        assert!(has_agent_sync_marker(raw));
    }

    #[test]
    fn missing_marker_without_frontmatter() {
        assert!(!has_agent_sync_marker("# skill\n"));
    }

    #[test]
    fn ensure_adds_frontmatter_when_absent() {
        let out = ensure_agent_sync_marker("# skill\n");
        assert!(has_agent_sync_marker(&out));
        assert!(out.contains("# skill"));
        assert!(out.starts_with("---\n"));
    }

    #[test]
    fn ensure_preserves_other_keys() {
        let raw = "---\nname: ui-ux\ndescription: rules\n---\n\nbody\n";
        let out = ensure_agent_sync_marker(raw);
        assert!(out.contains("name: ui-ux"));
        assert!(out.contains("description: rules"));
        assert!(has_agent_sync_marker(&out));
        assert!(out.contains("body"));
    }
}
