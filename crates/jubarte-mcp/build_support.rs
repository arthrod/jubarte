// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

use saphyr::{LoadableYamlNode, Yaml};

// Frontmatter is JSON-compatible YAML. Preserve optional fields as well as
// name/description, with a build error for unsupported YAML values.
fn json(value: &Yaml<'_>) -> serde_json::Value {
    if let Some(text) = value.as_str() {
        text.into()
    } else if let Some(map) = value.as_mapping() {
        map.iter()
            .map(|(key, value)| {
                (
                    key.as_str().expect("frontmatter string key").into(),
                    json(value),
                )
            })
            .collect::<serde_json::Map<_, _>>()
            .into()
    } else if let Some(items) = value.as_vec() {
        items.iter().map(json).collect::<Vec<_>>().into()
    } else if let Some(boolean) = value.as_bool() {
        boolean.into()
    } else if let Some(integer) = value.as_integer() {
        integer.into()
    } else {
        panic!("unsupported skill frontmatter value: {value:?}");
    }
}

pub(crate) fn parse_frontmatter(skill: &str) -> serde_json::Value {
    let mut lines = skill.lines();
    assert_eq!(lines.next().map(str::trim_end), Some("---"), "skill frontmatter start");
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
    let frontmatter = json(&documents[0]);
    assert_eq!(frontmatter["name"], "jubarte");
    assert!(
        !frontmatter["description"]
            .as_str()
            .expect("skill description")
            .is_empty()
    );
    frontmatter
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

}
