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
    let normalized = skill.replace("\r\n", "\n");
    let (_, rest) = normalized
        .split_once("---\n")
        .expect("skill frontmatter start");
    let (frontmatter, _) = rest.split_once("\n---").expect("skill frontmatter end");
    let documents = Yaml::load_from_str(frontmatter).expect("valid skill YAML");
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
}
