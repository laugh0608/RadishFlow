//! Local single-line Markdown links and the architecture map use the same
//! repository boundary and anchor index. Links never trigger reads of extra
//! Markdown files outside the public Git inventory.
use super::{
    architecture_map, is_governance_check_excluded_path, markdown_link_targets, markdown_prose,
    percent_decode, repository_relative_link_target, without_inline_code,
};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub(super) fn check_document_links(repo: &Path, paths: &[PathBuf], errors: &mut Vec<String>) {
    let root = match fs::canonicalize(repo) {
        Ok(root) => root,
        Err(error) => {
            errors.push(format!("failed to resolve repository root: {error}"));
            return;
        }
    };
    let mut index = DocumentIndex {
        root,
        anchors: HashMap::new(),
    };
    let mut links = Vec::new();
    for path in paths {
        if is_governance_check_excluded_path(path) || !is_markdown(path) {
            continue;
        }
        let file = repo.join(path);
        if !file.is_file() {
            continue;
        }
        match fs::canonicalize(&file)
            .and_then(|key| fs::read_to_string(&file).map(|text| (key, text)))
        {
            Ok((key, text)) => {
                index.anchors.insert(key, markdown_anchors(&text));
                links.push((path, markdown_link_targets(&text)));
            }
            Err(error) => errors.push(format!(
                "failed to read Markdown file {}: {error}",
                path.display()
            )),
        }
    }
    for (path, targets) in links {
        for (line, target) in targets {
            if let Err(error) = index.check(path, &target) {
                errors.push(format!(
                    "{error} in Markdown link {}:{line} -> {target}",
                    path.display()
                ));
            }
        }
    }
    architecture_map::check(repo, &index, errors);
}

pub(super) struct DocumentIndex {
    root: PathBuf,
    anchors: HashMap<PathBuf, HashSet<String>>,
}

impl DocumentIndex {
    pub(super) fn check(&self, from: &Path, target: &str) -> Result<(), String> {
        let path = if target.starts_with('#') {
            self.root.join(from)
        } else if let Some(relative) = repository_relative_link_target(target) {
            self.root
                .join(from.parent().unwrap_or(Path::new("")))
                .join(percent_decode(&relative)?)
        } else {
            return Ok(());
        };
        let file = fs::canonicalize(&path).map_err(|e| format!("broken relative path ({e})"))?;
        if !file.starts_with(&self.root) {
            return Err("relative link escapes repository".into());
        }
        if !is_markdown(&file) {
            return Ok(());
        }
        let anchors = self
            .anchors
            .get(&file)
            .ok_or("Markdown target outside the document index")?;
        if let Some((_, fragment)) = target.split_once('#')
            && !fragment.is_empty()
        {
            let id = percent_decode(fragment)?;
            if !anchors.contains(&id) {
                return Err(format!("missing Markdown anchor #{id}"));
            }
        }
        Ok(())
    }
}

fn is_markdown(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

// The checked-in documents use ATX headings, plus explicit HTML anchors to
// preserve older links. Number repeated headings after punctuation removal.
fn markdown_anchors(text: &str) -> HashSet<String> {
    let mut headings = HashSet::new();
    let mut explicit = HashSet::new();
    for (_, line) in markdown_prose(text) {
        if line.contains("<a ") {
            let visible = without_inline_code(line);
            for (tag, _) in visible
                .split("<a ")
                .skip(1)
                .filter_map(|s| s.split_once('>'))
            {
                if let Some(value) = attribute(tag, "id").or_else(|| attribute(tag, "name")) {
                    explicit.insert(value.to_owned());
                }
            }
        }
        let line = line.trim_start();
        let level = line.bytes().take_while(|&b| b == b'#').count();
        if !(1..=6).contains(&level) || !line[level..].starts_with([' ', '\t']) {
            continue;
        }
        let mut label = line[level..]
            .trim_end_matches(char::is_whitespace)
            .trim_end_matches('#')
            .trim()
            .to_owned();
        // A linked heading renders its label, not the destination.
        while let Some(start) = label.find("](") {
            let Some(end) = label[start + 2..].find(')') else {
                break;
            };
            label.replace_range(start..start + end + 3, "");
        }
        let base: String = label
            .to_lowercase()
            .chars()
            .filter_map(|ch| match ch {
                ' ' => Some('-'),
                '-' | '_' => Some(ch),
                ch if ch.is_alphanumeric() => Some(ch),
                _ => None,
            })
            .collect();
        let mut slug = base.clone();
        let mut suffix = 0;
        while !headings.insert(slug) {
            suffix += 1;
            slug = format!("{base}-{suffix}");
        }
    }
    headings.extend(explicit);
    headings
}

// Quoted attributes in the repository's static HTML and compatibility anchors.
pub(super) fn attribute<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut input = tag.trim_start();
    while !input.is_empty() {
        let end = input.find(|ch: char| ch == '=' || ch.is_whitespace())?;
        let key = &input[..end];
        input = input[end..].trim_start();
        let Some(value) = input.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote @ ('\'' | '"') = value.chars().next()? else {
            input = value.split_once(char::is_whitespace)?.1.trim_start();
            continue;
        };
        let (contents, rest) = value[1..].split_once(quote)?;
        if key.eq_ignore_ascii_case(name) {
            return Some(contents);
        }
        input = rest.trim_start();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Fixture(PathBuf);

    const MAP_DATA: &str = r##"
<a id="header" href="../topic.md#hello"></a><a href='#header'>Top</a>
<script type="application/json" id="map-data">
[
  {"id":"root","parent":"","upstream":[],"source":"topic.md#hello",
   "title":"Root","stage":"P1","status":"规划","note":"overview"},
  {"id":"first","parent":"root","upstream":[],"source":"topic.md",
   "title":"First","stage":"P2","status":"规划","note":"first step"},
  {"id":"second","parent":"first","upstream":["first"],"source":"topic.md#历史",
   "title":"Second","stage":"P3","status":"规划","note":"second step"}
]
</script>
<script>if (w < 100) f();</script>
"##;

    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let base = std::env::temp_dir().join(format!(
                "rf-docs-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&base).unwrap();
            fs::create_dir_all(base.join("repo/docs/architecture")).unwrap();
            fs::write(base.join("outside.md"), "# External\n").unwrap();
            fs::write(base.join("repo/docs/topic.md"), "# Hello!\n## 历史\n").unwrap();
            Self(base)
        }

        fn check(&self, markdown: &str, html: &str) -> Vec<String> {
            let repo = self.0.join("repo");
            fs::write(repo.join("docs/architecture/architecture-map.html"), html).unwrap();
            fs::write(repo.join("README.md"), markdown).unwrap();
            let mut errors = Vec::new();
            check_document_links(
                &repo,
                &["README.md".into(), "docs/topic.md".into()],
                &mut errors,
            );
            errors
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.0).unwrap();
        }
    }

    #[test]
    fn anchors_preserve_chinese_inline_text_duplicate_suffixes_and_explicit_aliases() {
        let text = concat!(
            "# [Hello](other.md) `A_B` — 标题！\n## Hello A_B  标题 ###\n",
            "<a id='old'></a><a name=\"older\"></a>\n",
            "`<a id='code'>`\n",
            "````md\n## Example\n```\n# Still an example\n````\n",
            "~~~\n<a name='fenced'></a>\n~~~\n",
        );
        assert_eq!(
            markdown_anchors(text),
            HashSet::from([
                "hello-a_b--标题".into(),
                "hello-a_b--标题-1".into(),
                "old".into(),
                "older".into()
            ])
        );
    }

    #[test]
    fn relative_links_validate_paths_local_and_percent_encoded_fragments() {
        let repo = Fixture::new();
        let valid = "# Root\n[a](#root) [b](docs/topic.md?plain=1#%E5%8E%86%E5%8F%B2) [c](docs/topic.md#hello)";
        assert_eq!(repo.check(valid, MAP_DATA), Vec::<String>::new());
        let errors = repo.check(
            "[a](#bad)\n[b](docs/topic.md#gone)\n[c](docs/topic.md#%21%)\n[d](../outside.md)\n[e](missing.md)",
            MAP_DATA,
        );
        assert_eq!(errors.len(), 5, "{errors:?}");
        for (error, reason) in errors.iter().zip([
            "missing Markdown anchor #bad",
            "missing Markdown anchor #gone",
            "percent escape",
            "escapes repository",
            "broken relative path",
        ]) {
            assert!(error.contains(reason), "{error}");
        }
    }

    #[test]
    fn architecture_map_rejects_malformed_script_and_missing_local_sources() {
        let repo = Fixture::new();
        for (from, to, expected) in [
            ("map-data", "wrong-script", "missing map-data"),
            ("[", "!", "invalid map-data JSON"),
            (r#""title":"Root""#, r#""title":" ""#, "empty title"),
            (r#""stage":"P1""#, r#""stage":null"#, "empty stage"),
            (r#""status":"规划","#, "", "empty status"),
            (r#""note":"overview""#, r#""note":123"#, "empty note"),
            ("../topic.md#hello", "../topic.md#bad", "anchor #bad"),
            ("#header", "#unknown", "unknown HTML anchor"),
            (
                "href=\"../topic.md#hello\"",
                "src=\"missing.png\"",
                "broken relative path",
            ),
            ("topic.md#历史", "topic.md#历史记录", "anchor #历史记录"),
            ("topic.md#历史", "unknown.md", "broken relative path"),
            (
                "topic.md#历史",
                "https://example.org/a.md",
                "expected local Markdown",
            ),
        ] {
            let errors = repo.check("", &MAP_DATA.replacen(from, to, 1));
            assert_eq!(errors.len(), 1, "{from} -> {to}: {errors:?}");
            assert!(errors[0].contains(expected), "{errors:?}");
        }
    }

    #[test]
    fn architecture_map_requires_one_root_unique_ids_and_two_acyclic_graphs() {
        let repo = Fixture::new();
        for (from, to, expected) in [
            (r#""id":"first""#, r#""id":"root""#, "duplicate node"),
            (r#""parent":"root""#, r#""parent":"""#, "one root"),
            (
                r#""parent":"root""#,
                r#""parent":"absent""#,
                "unknown parent",
            ),
            (r#""parent":"root""#, r#""parent":"second""#, "parent cycle"),
            (r#"["first"]"#, r#"["first","first"]"#, "duplicate upstream"),
            (r#"["first"]"#, r#"["unknown"]"#, "unknown upstream"),
            (r#"["first"]"#, r#"["second"]"#, "upstream cycle"),
        ] {
            let errors = repo.check("", &MAP_DATA.replacen(from, to, 1));
            assert_eq!(errors.len(), 1, "{from} -> {to}: {errors:?}");
            assert!(errors[0].contains(expected), "{errors:?}");
        }
    }
}
