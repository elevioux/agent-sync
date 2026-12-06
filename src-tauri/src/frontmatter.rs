//! Lightweight YAML frontmatter helpers for SKILL.md (no full YAML crate).

use std::collections::HashMap;

pub const AGENT_SYNC_KEY: &str = "agentSync";

/// Required skill frontmatter fields (Agent Skills spec).
pub struct SkillFrontmatter {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// True when top-level frontmatter contains `agentSync: true` (also accepts yes/1).
pub fn has_agent_sync_marker(content: &str) -> bool {
    let Some((map, _)) = split_frontmatter(content) else {
        return false;
    };
    map.iter().any(|(k, v)| {
        k == AGENT_SYNC_KEY
            && matches!(
                unquote(v).to_ascii_lowercase().as_str(),
                "true" | "yes" | "1"
            )
    })
}

/// Read the skill's required frontmatter fields.
pub fn skill_frontmatter(content: &str) -> Option<SkillFrontmatter> {
    let (yaml, _) = split_raw_frontmatter(content)?;
    let fields = scalar_fields(yaml);
    Some(SkillFrontmatter {
        name: fields.get("name").cloned(),
        description: fields.get("description").cloned(),
    })
}

/// Ensure `agentSync: true` is present in frontmatter.
/// Only that line is added or replaced; all other content is preserved.
pub fn ensure_agent_sync_marker(content: &str) -> String {
    if let Some((yaml_start, yaml_end, close_start)) = frontmatter_bounds(content) {
        let yaml = &content[yaml_start..yaml_end];
        let mut updated = String::new();
        let mut replaced = false;
        for line in yaml.split_inclusive('\n') {
            let text = line.trim_end_matches(['\r', '\n']);
            if !replaced
                && text.starts_with(AGENT_SYNC_KEY)
                && text[AGENT_SYNC_KEY.len()..].trim_start().starts_with(':')
            {
                updated.push_str(AGENT_SYNC_KEY);
                updated.push_str(": true");
                updated.push_str(line_ending(line));
                replaced = true;
            } else {
                updated.push_str(line);
            }
        }
        if !replaced {
            if !updated.is_empty() && !updated.ends_with('\n') {
                updated.push('\n');
            }
            updated.push_str(AGENT_SYNC_KEY);
            updated.push_str(": true");
        }
        if !updated.ends_with('\n') {
            updated.push('\n');
        }

        let mut out = String::with_capacity(content.len() + 24);
        out.push_str(&content[..yaml_start]);
        out.push_str(&updated);
        out.push_str(&content[close_start..]);
        return out;
    }

    let body = content.trim_start_matches('\u{feff}');
    let mut out = String::from("---\n");
    out.push_str(AGENT_SYNC_KEY);
    out.push_str(": true\n---\n");
    if !body.is_empty() {
        if !body.starts_with('\n') {
            out.push('\n');
        }
        out.push_str(body);
    }
    out
}

fn frontmatter_bounds(content: &str) -> Option<(usize, usize, usize)> {
    let bom_len = if content.starts_with('\u{feff}') {
        '\u{feff}'.len_utf8()
    } else {
        0
    };
    let text = &content[bom_len..];
    if !text.starts_with("---") {
        return None;
    }
    let after_open = text.get(3..)?;
    let newline_len = if after_open.starts_with("\r\n") {
        2
    } else if after_open.starts_with('\n') {
        1
    } else {
        return None;
    };
    let yaml_start = bom_len + 3 + newline_len;
    let rest = &text[3 + newline_len..];
    let (yaml_rel_end, close_rel_start) = if let Some(i) = rest.find("\n---\r\n") {
        (i, i + 1)
    } else if let Some(i) = rest.find("\n---\n") {
        (i, i + 1)
    } else if rest.starts_with("---\r\n") || rest.starts_with("---\n") {
        (0, 0)
    } else {
        return None;
    };
    Some((
        yaml_start,
        yaml_start + yaml_rel_end,
        bom_len + 3 + newline_len + close_rel_start,
    ))
}

fn split_raw_frontmatter(content: &str) -> Option<(&str, &str)> {
    let (yaml_start, yaml_end, close_start) = frontmatter_bounds(content)?;
    let after_close = &content[close_start..];
    let close_len = if after_close.starts_with("---\r\n") {
        "---\r\n".len()
    } else if after_close.starts_with("---\n") {
        "---\n".len()
    } else {
        return None;
    };
    Some((
        &content[yaml_start..yaml_end],
        &content[close_start + close_len..],
    ))
}

fn split_frontmatter(content: &str) -> Option<(Vec<(String, String)>, String)> {
    let (yaml, body) = split_raw_frontmatter(content)?;
    let mut map = Vec::new();
    for line in yaml.lines() {
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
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

/// Read `name` / `description` from the top level, including quoted and block scalars.
fn scalar_fields(yaml: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let mut lines = yaml.lines().peekable();
    while let Some(line) = lines.next() {
        if line.starts_with(' ') || line.starts_with('\t') {
            continue;
        }
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if key != "name" && key != "description" {
            continue;
        }
        let value = value.trim();
        if value.starts_with('|') || value.starts_with('>') {
            let folded = value.starts_with('>');
            let mut parts: Vec<String> = Vec::new();
            while let Some(next) = lines.peek() {
                if next.trim().is_empty() {
                    parts.push(String::new());
                    lines.next();
                    continue;
                }
                if !(next.starts_with(' ') || next.starts_with('\t')) {
                    break;
                }
                if let Some(next) = lines.next() {
                    parts.push(next.trim().to_string());
                }
            }
            while parts.last().is_some_and(|part| part.is_empty()) {
                parts.pop();
            }
            let joined = if folded {
                parts.join(" ")
            } else {
                parts.join("\n")
            };
            out.insert(key.to_string(), joined);
        } else {
            out.insert(key.to_string(), unquote(value));
        }
    }
    out
}

fn unquote(value: &str) -> String {
    let trimmed = value.trim();
    if let Some(rest) = trimmed.strip_prefix('"') {
        if let Some(end) = rest.find('"') {
            return rest[..end].to_string();
        }
    }
    if let Some(rest) = trimmed.strip_prefix('\'') {
        if let Some(end) = rest.find('\'') {
            return rest[..end].to_string();
        }
    }
    trimmed
        .split(" #")
        .next()
        .unwrap_or(trimmed)
        .trim()
        .to_string()
}

fn line_ending(line: &str) -> &'static str {
    if line.ends_with("\r\n") {
        "\r\n"
    } else if line.ends_with('\n') {
        "\n"
    } else {
        ""
    }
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
    fn nested_agent_sync_is_not_top_level_marker() {
        let raw = "---\nname: demo\nmetadata:\n  agentSync: true\n---\n";
        assert!(!has_agent_sync_marker(raw));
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

    #[test]
    fn ensure_replaces_existing_marker_only() {
        let raw = "---\nname: demo\nagentSync: false\n---\nbody\n";
        let out = ensure_agent_sync_marker(raw);
        assert!(out.contains("agentSync: true"));
        assert!(!out.contains("agentSync: false"));
        assert!(out.contains("name: demo"));
        assert!(out.ends_with("body\n"));
    }

    #[test]
    fn ensure_preserves_nested_frontmatter() {
        let raw = "---\nname: demo\ndescription: >\n  line one\n  line two\nmetadata:\n  owner: team # keep\n# comment\n---\n\nbody\n";
        let out = ensure_agent_sync_marker(raw);
        assert!(has_agent_sync_marker(&out));
        assert!(out.contains("description: >"));
        assert!(out.contains("metadata:\n  owner: team # keep"));
        assert!(out.contains("# comment"));
        assert!(out.ends_with("body\n"));
    }

    #[test]
    fn skill_frontmatter_reads_scalars_and_quotes() {
        let raw = "---\nname: \"demo\"\ndescription: 'A demo skill.'\n---\n";
        let meta = skill_frontmatter(raw).unwrap();
        assert_eq!(meta.name.as_deref(), Some("demo"));
        assert_eq!(meta.description.as_deref(), Some("A demo skill."));
    }

    #[test]
    fn skill_frontmatter_reads_block_description() {
        let raw = "---\nname: demo\ndescription: >\n  line one\n  line two\n---\n";
        let meta = skill_frontmatter(raw).unwrap();
        assert_eq!(meta.description.as_deref(), Some("line one line two"));
    }

    #[test]
    fn skill_frontmatter_strips_inline_comments() {
        let raw = "---\nname: demo # display\ndescription: A skill. # routing\n---\n";
        let meta = skill_frontmatter(raw).unwrap();
        assert_eq!(meta.name.as_deref(), Some("demo"));
        assert_eq!(meta.description.as_deref(), Some("A skill."));
    }

    #[test]
    fn skill_frontmatter_requires_delimiters() {
        assert!(skill_frontmatter("# no frontmatter\n").is_none());
    }
}
