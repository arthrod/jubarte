// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

use saphyr::{LoadableYamlNode, Yaml};

// Frontmatter is JSON-compatible YAML. Preserve optional fields as well as
// name/description, with a build error for unsupported YAML values.
fn json(value: &Yaml<'_>, path: &str) -> serde_json::Value {
    if let Some(text) = value.as_str() {
        text.into()
    } else if let Some(map) = value.as_mapping() {
        map.iter()
            .map(|(key, value)| {
                let key = key
                    .as_str()
                    .unwrap_or_else(|| panic!("frontmatter string key at {path}"));
                (key.into(), json(value, &format!("{path}.{key}")))
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    } else if let Some(items) = value.as_vec() {
        items
            .iter()
            .enumerate()
            .map(|(index, item)| json(item, &format!("{path}[{index}]")))
            .collect::<Vec<_>>()
            .into()
    } else if let Some(boolean) = value.as_bool() {
        boolean.into()
    } else if let Some(integer) = value.as_integer() {
        integer.into()
    } else if value.is_null() {
        serde_json::Value::Null
    } else if let Some(number) = value.as_floating_point() {
        serde_json::Number::from_f64(number)
            .unwrap_or_else(|| panic!("non-finite skill frontmatter value at {path}"))
            .into()
    } else {
        panic!("unsupported skill frontmatter value at {path}: {value:?}");
    }
}

pub(crate) fn parse_frontmatter(skill: &str) -> serde_json::Value {
    let mut lines = skill.lines();
    assert_eq!(
        lines.next().map(str::trim_end),
        Some("---"),
        "skill frontmatter start"
    );
    let mut frontmatter = String::new();
    loop {
        let line = lines.next().expect("skill frontmatter end");
        if line.trim_end() == "---" {
            break;
        }
        frontmatter.push_str(line);
        frontmatter.push('\n');
    }
    let documents = Yaml::load_from_str(&frontmatter).expect("valid skill YAML");
    assert_eq!(documents.len(), 1);
    let frontmatter = json(&documents[0], "$");
    assert_eq!(frontmatter["name"], "jubarte");
    assert!(
        !frontmatter["description"]
            .as_str()
            .expect("skill description")
            .is_empty()
    );
    frontmatter
}

// SEP-2640 protocol limits and the stricter package plan budget.
pub(crate) fn validate_limits(files: usize, bytes: u64) {
    assert!(files <= 512, "skill exceeds the 512-file protocol limit");
    assert!(
        bytes <= 16 * 1024 * 1024,
        "skill exceeds the 16 MiB protocol limit"
    );
    assert!(files <= 128, "skill exceeds the 128-file package budget");
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crlf_frontmatter_matches_lf() {
        let lf = "---\nname: jubarte\ndescription: sample\n---\nbody\n";
        assert_eq!(
            parse_frontmatter(lf),
            parse_frontmatter(&lf.replace("\n", "\r\n"))
        );
    }
    #[test]
    fn frontmatter_markers_are_whole_lines() {
        let skill = "---\nname: jubarte\ndescription: text\n---suffix: preserved\n---\nbody";
        assert_eq!(parse_frontmatter(skill)["---suffix"], "preserved");
    }
    #[test]
    #[should_panic(expected = "skill frontmatter start")]
    fn frontmatter_must_start_on_first_line() {
        parse_frontmatter("preamble\n---\nname: jubarte\ndescription: text\n---\n");
    }
    #[test]
    #[should_panic(expected = "skill frontmatter end")]
    fn frontmatter_requires_closing_line() {
        parse_frontmatter("---\nname: jubarte\ndescription: text\n");
    }

    #[test]
    fn yaml_json_scalars() {
        let parsed = parse_frontmatter(
            "---\nname: jubarte\ndescription: text\nlicense: null\nallowed-tools:\nmetadata:\n  values: [1.5, 2, true, false, text, null]\n---\n",
        );
        assert_eq!(parsed["license"], serde_json::Value::Null);
        assert_eq!(parsed["allowed-tools"], serde_json::Value::Null);
        assert_eq!(
            parsed["metadata"]["values"],
            serde_json::json!([1.5, 2, true, false, "text", null])
        );
    }
    #[test]
    #[should_panic(expected = "$.metadata.values[0]")]
    fn yaml_nonfinite_error_has_path() {
        parse_frontmatter(
            "---\nname: jubarte\ndescription: text\nmetadata:\n  values: [.inf]\n---\n",
        );
    }
    #[test]
    #[should_panic(expected = "$.metadata.value")]
    fn yaml_unsupported_error_has_path() {
        parse_frontmatter(
            "---\nname: jubarte\ndescription: text\nmetadata:\n  value: !custom text\n---\n",
        );
    }

    #[test]
    fn limits_accept_boundaries() {
        validate_limits(128, 16 * 1024 * 1024);
    }
    #[test]
    #[should_panic(expected = "512")]
    fn limits_reject_protocol_file_overflow() {
        validate_limits(513, 0);
    }
    #[test]
    #[should_panic(expected = "128")]
    fn limits_reject_package_file_overflow() {
        validate_limits(129, 0);
    }
    #[test]
    #[should_panic(expected = "16 MiB")]
    fn limits_reject_byte_overflow() {
        validate_limits(1, 16 * 1024 * 1024 + 1);
    }
}
