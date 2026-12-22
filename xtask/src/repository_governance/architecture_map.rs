//! Offline integrity checks for the self-contained architecture map.
use super::{
    document_links::{DocumentIndex, attribute},
    repository_relative_link_target,
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

const MAP: &str = "docs/architecture/architecture-map.html";

pub(super) fn check(repo: &Path, docs: &DocumentIndex, errors: &mut Vec<String>) {
    match fs::read_to_string(repo.join(MAP)) {
        Ok(text) => {
            if let Err(error) = validate(&text, docs) {
                errors.push(format!("{MAP}: {error}"));
            }
        }
        Err(error) => errors.push(format!("cannot read {MAP}: {error}")),
    }
}

fn validate(text: &str, docs: &DocumentIndex) -> Result<(), String> {
    let mut data = None;
    let mut ids = BTreeSet::new();
    let mut targets = Vec::new();
    let mut remaining = text;
    while let Some((_, after)) = remaining.split_once('<') {
        let Some((tag, rest)) = after.split_once('>') else {
            break;
        };
        remaining = rest;
        let id = attribute(tag, "id");
        if let Some(id) = id {
            ids.insert(id);
        }
        for name in ["href", "src"] {
            if let Some(target) = attribute(tag, name) {
                targets.push(target);
            }
        }
        // Ignore JS and CSS syntax including comparisons and string literals.
        let name = tag.split_whitespace().next().unwrap_or_default();
        if matches!(name, "script" | "style") {
            let (body, rest) = remaining
                .split_once(&format!("</{name}>"))
                .ok_or_else(|| format!("unclosed <{name}>"))?;
            remaining = rest;
            if name == "script" && id == Some("map-data") {
                if attribute(tag, "type") != Some("application/json") || data.is_some() {
                    return Err("expected a single application/json map-data script".into());
                }
                data = Some(body);
            }
        }
    }
    for target in targets {
        if let Some(fragment) = target.strip_prefix('#') {
            if !ids.contains(super::percent_decode(fragment)?.as_str()) {
                return Err(format!("unknown HTML anchor {target}"));
            }
        } else {
            docs.check(Path::new(MAP), target)
                .map_err(|error| format!("link {target}: {error}"))?;
        }
    }
    let nodes: Vec<Value> = serde_json::from_str(data.ok_or("missing map-data script")?)
        .map_err(|e| format!("invalid map-data JSON: {e}"))?;
    validate_nodes(&nodes, docs)
}

type Edges<'a> = BTreeMap<&'a str, BTreeSet<&'a str>>;

fn validate_nodes(nodes: &[Value], docs: &DocumentIndex) -> Result<(), String> {
    let mut parents = Edges::new();
    let mut upstream = Edges::new();
    let mut roots = 0;
    for (i, node) in nodes.iter().enumerate() {
        let id = node["id"]
            .as_str()
            .filter(|id| !id.trim().is_empty() && id.trim() == *id)
            .ok_or_else(|| format!("invalid id at map-data[{i}]"))?;
        if parents.contains_key(id) {
            return Err(format!("duplicate node id {id}"));
        }
        for field in ["title", "stage", "status", "note"] {
            if node[field].as_str().is_none_or(|s| s.trim().is_empty()) {
                return Err(format!("node {id}: missing or empty {field}"));
            }
        }
        let parent = node["parent"]
            .as_str()
            .ok_or_else(|| format!("node {id}: invalid parent"))?;
        if parent.is_empty() {
            roots += 1;
        }
        parents.insert(
            id,
            (!parent.is_empty()).then_some(parent).into_iter().collect(),
        );
        let refs = node["upstream"]
            .as_array()
            .ok_or_else(|| format!("node {id}: invalid upstream"))?;
        let mut links = BTreeSet::new();
        for reference in refs {
            let key = reference
                .as_str()
                .ok_or_else(|| format!("node {id}: invalid upstream id"))?;
            if !links.insert(key) {
                return Err(format!("node {id}: duplicate upstream id {key}"));
            }
        }
        upstream.insert(id, links);

        let source = node["source"]
            .as_str()
            .ok_or_else(|| format!("node {id}: missing source"))?;
        if !repository_relative_link_target(source).is_some_and(|p| p.ends_with(".md")) {
            return Err(format!(
                "node {id}: expected local Markdown source, got {source}"
            ));
        }
        // The viewer builds the URL relative to docs/, one level above the map.
        docs.check(Path::new(MAP), &format!("../{source}"))
            .map_err(|e| format!("node {id}: source {source}: {e}"))?;
    }
    if roots != 1 {
        return Err(format!("expected one root node, found {roots}"));
    }
    validate_edges("parent", parents)?;
    validate_edges("upstream", upstream)
}

// Removing all nodes reachable from the dependency-free set leaves exactly
// cycles and the nodes that depend on them. No recursion on input data.
fn validate_edges(field: &str, mut graph: Edges<'_>) -> Result<(), String> {
    for (id, edges) in &graph {
        for key in edges {
            if !graph.contains_key(key) {
                return Err(format!("node {id}: unknown {field} id {key}"));
            }
        }
    }
    let mut resolved = BTreeSet::new();
    while !graph.is_empty() {
        let before = graph.len();
        graph.retain(|id, edges| {
            if edges.is_subset(&resolved) {
                resolved.insert(*id);
                false
            } else {
                true
            }
        });
        if before == graph.len() {
            return Err(format!("{field} cycle blocks nodes {:?}", graph.keys()));
        }
    }
    Ok(())
}
