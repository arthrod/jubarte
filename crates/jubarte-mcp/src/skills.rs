// SPDX-FileCopyrightText: 2026 Jandira Technologies, LLC
//
// SPDX-License-Identifier: Apache-2.0

//! Immutable skill catalog. All filesystem access happens at build time.
use std::{collections::BTreeMap, sync::LazyLock};

use rmcp::{
    ErrorData,
    model::{
        CacheScope, GetSkillResult, ListResourcesResult, ListSkillsResult,
        ReadResourceDirectoryResult, ReadResourceResult, Resource, ResourceContents, Skill,
        SkillFrontmatter, SkillResource, SkillResources,
    },
};

include!(concat!(env!("OUT_DIR"), "/skill.rs"));
const ROOT: &str = "skill://jubarte";
const TTL_MS: u64 = 300_000;

struct Catalog {
    skill: Skill,
    contents: BTreeMap<String, ResourceContents>,
    directories: BTreeMap<String, Vec<Resource>>,
}

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let frontmatter: SkillFrontmatter =
        serde_json::from_str(FRONTMATTER).expect("build verified frontmatter");
    let mut contents = BTreeMap::new();
    let mut directories: BTreeMap<String, BTreeMap<String, Resource>> = BTreeMap::new();
    let mut manifest = Vec::new();
    for &(name, bytes) in FILES {
        let uri = format!("{ROOT}/{name}");
        manifest.push(SkillResource::from_bytes(&uri, bytes));
        contents.insert(
            uri.clone(),
            ResourceContents::text(
                std::str::from_utf8(bytes).expect("build verified UTF-8"),
                &uri,
            )
            .with_mime_type("text/markdown"),
        );
        let mut child = if name == "SKILL.md" {
            Resource::new(&uri, &frontmatter.name).with_description(&frontmatter.description)
        } else {
            Resource::new(&uri, name.rsplit('/').next().unwrap())
        }
        .with_mime_type("text/markdown")
        .with_size(bytes.len() as u64);
        let mut path = name;
        loop {
            let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
            let directory = if parent.is_empty() {
                ROOT.into()
            } else {
                format!("{ROOT}/{parent}")
            };
            directories
                .entry(directory.clone())
                .or_default()
                .insert(child.uri.clone(), child);
            if parent.is_empty() {
                break;
            }
            child = Resource::new(&directory, parent.rsplit('/').next().unwrap())
                .with_mime_type("inode/directory");
            path = parent;
        }
    }
    Catalog {
        skill: Skill::new(
            format!("{ROOT}/SKILL.md"),
            frontmatter,
            SkillResources::Files(manifest),
        ),
        contents,
        directories: directories
            .into_iter()
            .map(|(uri, children)| (uri, children.into_values().collect()))
            .collect(),
    }
});

pub(crate) fn list() -> ListSkillsResult {
    ListSkillsResult::with_all_items(vec![CATALOG.skill.clone()])
        .with_ttl_ms(TTL_MS)
        .with_cache_scope(CacheScope::Public)
}

pub(crate) fn resources() -> ListResourcesResult {
    let manifests = CATALOG.directories[ROOT]
        .iter()
        .filter(|resource| resource.uri == CATALOG.skill.uri)
        .cloned()
        .collect();
    ListResourcesResult::with_all_items(manifests)
        .with_ttl_ms(TTL_MS)
        .with_cache_scope(CacheScope::Public)
}

pub(crate) fn get(uri: &str) -> Result<GetSkillResult, ErrorData> {
    if uri != CATALOG.skill.uri {
        return Err(unknown());
    }
    Ok(GetSkillResult::new(CATALOG.skill.clone())
        .with_ttl_ms(TTL_MS)
        .with_cache_scope(CacheScope::Public))
}

pub(crate) fn read(uri: &str) -> Result<ReadResourceResult, ErrorData> {
    let contents = CATALOG.contents.get(uri).ok_or_else(unknown)?;
    Ok(ReadResourceResult::new(vec![contents.clone()])
        .with_ttl_ms(TTL_MS)
        .with_cache_scope(CacheScope::Public))
}

pub(crate) fn directory(uri: &str) -> Result<ReadResourceDirectoryResult, ErrorData> {
    let children = CATALOG.directories.get(uri).ok_or_else(unknown)?;
    Ok(
        ReadResourceDirectoryResult::with_all_items(children.clone())
            .with_ttl_ms(TTL_MS)
            .with_cache_scope(CacheScope::Public),
    )
}

fn unknown() -> ErrorData {
    ErrorData::invalid_params("unknown skill resource URI", None)
}
