mod architecture_map;
mod document_links;

use serde_json::Value;
use std::{
    collections::{HashMap, HashSet},
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

const REQUIRED_FILES: &[&str] = &[
    ".editorconfig",
    ".gitattributes",
    ".gitignore",
    ".github/ISSUE_TEMPLATE/config.yml",
    ".github/PULL_REQUEST_TEMPLATE.md",
    ".github/rulesets/README.md",
    ".github/rulesets/master-protection.json",
    ".github/workflows/pr-check.yml",
    ".github/workflows/release-check.yml",
    ".github/workflows/rust-compatibility.yml",
    "AGENTS.md",
    "CLAUDE.md",
    "CODE_OF_CONDUCT.md",
    "CONTRIBUTING.md",
    "Cargo.toml",
    "Cargo.lock",
    "LICENSE",
    "README.md",
    "SECURITY.md",
    "docs/README.md",
    "docs/STANDARDS.md",
    "docs/adr/0001-branch-and-pr-governance.md",
    "docs/status/current.md",
    "rust-toolchain.toml",
    "scripts/check-repo.ps1",
    "scripts/check-repo.sh",
    "xtask/src/repository_governance.rs",
];

const GOVERNANCE_CHECK_EXCLUDED_PREFIXES: &[&str] = &["adapters/reference/"];
const CLAUDE_POINTER: &str = "# Claude Code Entry\n\nSee @AGENTS.md\n";

pub(crate) fn check_repository_governance(
    repo_root: &Path,
    base_ref: Option<&str>,
) -> Result<(), io::Error> {
    // Stop before reading or reporting any mistakenly tracked private content.
    crate::private_resources::check_private_resources(repo_root)?;
    let paths = repository_files(repo_root)?;
    let mut errors = Vec::new();

    check_required_files(repo_root, &mut errors);
    check_json_files(repo_root, &paths, &mut errors);
    document_links::check_document_links(repo_root, &paths, &mut errors);
    let baseline = baseline_docs(repo_root, base_ref)?;
    check_doc_frontmatter(repo_root, &paths, &baseline, &mut errors);
    check_agent_files(repo_root, &mut errors);
    check_branch_sync_contract(repo_root, &mut errors);
    check_issue_template_contract(repo_root, &mut errors);
    check_ruleset_contract(repo_root, &mut errors);
    check_workflow_contract(repo_root, &mut errors);
    check_pull_request_template_contract(repo_root, &mut errors);
    check_diff(repo_root, base_ref, &mut errors)?;

    if errors.is_empty() {
        println!(
            "Repository governance checks passed ({} files inspected).",
            paths.len()
        );
        return Ok(());
    }

    for error in &errors {
        eprintln!("{error}");
    }

    Err(io::Error::other("repository governance checks failed"))
}

fn repository_files(repo_root: &Path) -> Result<Vec<PathBuf>, io::Error> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .arg("ls-files")
        .arg("--cached")
        .arg("--others")
        .arg("--exclude-standard")
        .arg("-z")
        .output()?;

    if !output.status.success() {
        return Err(io::Error::other("failed to enumerate repository files"));
    }

    let mut paths = output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|item| !item.is_empty())
        .map(|item| {
            let relative = String::from_utf8(item.to_vec())
                .map_err(|_| io::Error::other("git returned a non-UTF-8 file path"))?;
            Ok(PathBuf::from(relative))
        })
        .collect::<Result<Vec<_>, io::Error>>()?;
    paths.sort();
    Ok(paths)
}

fn check_required_files(repo_root: &Path, errors: &mut Vec<String>) {
    for relative_path in REQUIRED_FILES {
        if !repo_root.join(relative_path).is_file() {
            errors.push(format!("missing required governance file: {relative_path}"));
        }
    }
}

fn check_json_files(repo_root: &Path, paths: &[PathBuf], errors: &mut Vec<String>) {
    for relative_path in paths {
        if is_governance_check_excluded_path(relative_path)
            || relative_path.extension().and_then(|value| value.to_str()) != Some("json")
        {
            continue;
        }

        let full_path = repo_root.join(relative_path);
        if !full_path.is_file() {
            continue;
        }

        let content = match fs::read_to_string(&full_path) {
            Ok(content) => content,
            Err(error) => {
                errors.push(format!(
                    "failed to read JSON file {}: {error}",
                    relative_path.display()
                ));
                continue;
            }
        };

        if let Err(error) = serde_json::from_str::<Value>(&content) {
            errors.push(format!("invalid JSON {}: {error}", relative_path.display()));
        }
    }
}

fn markdown_prose(content: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut fence_marker: Option<(char, usize)> = None;
    content.lines().enumerate().filter(move |(_, line)| {
        let trimmed = line.trim_start();
        if let Some(marker @ ('~' | '`')) = trimmed.chars().next() {
            let length = trimmed.bytes().take_while(|&b| b == marker as u8).count();
            if let Some((opening, min_length)) = fence_marker {
                if marker == opening && length >= min_length && trimmed[length..].trim().is_empty()
                {
                    fence_marker = None;
                }
                return false;
            }
            if length >= 3 {
                fence_marker = Some((marker, length));
                return false;
            }
        }
        fence_marker.is_none()
    })
}

fn markdown_link_targets(content: &str) -> Vec<(usize, String)> {
    let mut targets = Vec::new();
    for (line_index, line) in markdown_prose(content) {
        let visible_line = without_inline_code(line);
        let mut remaining = visible_line.as_str();
        while let Some(link_start) = remaining.find("](") {
            let after_open = &remaining[link_start + 2..];
            let Some((target, consumed)) = parse_inline_link_target(after_open) else {
                break;
            };
            if !target.is_empty() {
                targets.push((line_index + 1, target));
            }
            remaining = &after_open[consumed..];
        }
    }

    targets
}

fn without_inline_code(line: &str) -> String {
    let mut visible = String::with_capacity(line.len());
    let mut in_code = false;

    for character in line.chars() {
        if character == '`' {
            in_code = !in_code;
            visible.push(' ');
        } else if in_code {
            visible.push(' ');
        } else {
            visible.push(character);
        }
    }

    visible
}

fn parse_inline_link_target(after_open: &str) -> Option<(String, usize)> {
    let trimmed = after_open.trim_start();
    let leading_whitespace = after_open.len() - trimmed.len();

    if let Some(angle_target) = trimmed.strip_prefix('<') {
        let end = angle_target.find('>')?;
        let closing_parenthesis = angle_target[end + 1..].find(')')?;
        let consumed = leading_whitespace + 1 + end + 1 + closing_parenthesis + 1;
        return Some((angle_target[..end].to_string(), consumed));
    }

    let end = trimmed.find(')')?;
    let target_with_title = &trimmed[..end];
    let target = target_with_title
        .split_ascii_whitespace()
        .next()
        .unwrap_or_default()
        .to_string();
    Some((target, leading_whitespace + end + 1))
}

fn repository_relative_link_target(target: &str) -> Option<String> {
    let target = target.trim();
    if target.is_empty()
        || target.starts_with('#')
        || target.starts_with('/')
        || target.starts_with("mailto:")
        || target.starts_with("data:")
        || target.contains("://")
    {
        return None;
    }

    let end = target.find(['#', '?']).unwrap_or(target.len());
    let path = &target[..end];
    (!path.is_empty()).then(|| path.to_string())
}

fn percent_decode(value: &str) -> Result<String, String> {
    let bytes = value.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] != b'%' {
            decoded.push(bytes[index]);
            index += 1;
            continue;
        }

        if index + 2 >= bytes.len() {
            return Err("truncated percent escape".to_string());
        }
        let high =
            hex_value(bytes[index + 1]).ok_or_else(|| "invalid percent escape".to_string())?;
        let low =
            hex_value(bytes[index + 2]).ok_or_else(|| "invalid percent escape".to_string())?;
        decoded.push((high << 4) | low);
        index += 3;
    }

    String::from_utf8(decoded).map_err(|_| "decoded target is not UTF-8".to_string())
}

fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        b'A'..=b'F' => Some(value - b'A' + 10),
        _ => None,
    }
}

fn is_governance_check_excluded_path(relative_path: &Path) -> bool {
    let normalized = relative_path.to_string_lossy().replace('\\', "/");
    GOVERNANCE_CHECK_EXCLUDED_PREFIXES
        .iter()
        .any(|prefix| normalized.starts_with(prefix))
}

// Compare the working tree (including new untracked docs) with the same baseline
// used by PR governance. A renamed document at a new path is a new entry.
fn baseline_docs(repo_root: &Path, base_ref: Option<&str>) -> io::Result<HashSet<PathBuf>> {
    let base = if let Some(base_ref) = base_ref {
        let output = git(repo_root, &["merge-base", "--", base_ref, "HEAD"])?;
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "cannot resolve documentation merge base for {base_ref}"
            )));
        }
        String::from_utf8(output.stdout).map_err(|_| io::Error::other("invalid merge base"))?
    } else {
        String::from("HEAD")
    };
    let tree = git(
        repo_root,
        &[
            "ls-tree",
            "-r",
            "-z",
            "--name-only",
            base.trim(),
            "--",
            "docs",
        ],
    )?;
    if !tree.status.success() {
        return Err(io::Error::other(format!(
            "cannot inspect documentation tree at {}",
            base.trim()
        )));
    }
    let paths = std::str::from_utf8(&tree.stdout)
        .map_err(|_| io::Error::other("git returned a non-UTF-8 documentation path"))?;
    Ok(paths.split_terminator('\0').map(PathBuf::from).collect())
}

fn requires_maintenance(path: &Path) -> bool {
    !matches!(
        path.file_name().and_then(|name| name.to_str()),
        Some("AGENTS.md" | "CLAUDE.md" | "README.md" | "CHANGELOG.md" | "SKILL.md")
    ) && !["docs/third-party", "docs/third_party", "docs/generated"]
        .iter()
        .any(|dir| path.starts_with(dir))
}

fn check_doc_frontmatter(
    repo_root: &Path,
    paths: &[PathBuf],
    baseline: &HashSet<PathBuf>,
    errors: &mut Vec<String>,
) {
    for relative_path in paths {
        if is_governance_check_excluded_path(relative_path)
            || !relative_path.starts_with("docs")
            || relative_path.extension().and_then(|value| value.to_str()) != Some("md")
        {
            continue;
        }

        let full_path = repo_root.join(relative_path);
        if !full_path.is_file() {
            continue;
        }

        let content = match fs::read_to_string(&full_path) {
            Ok(content) => content,
            Err(error) => {
                errors.push(format!(
                    "failed to read Markdown file {}: {error}",
                    relative_path.display()
                ));
                continue;
            }
        };

        validate_doc_frontmatter(
            relative_path,
            &content,
            !baseline.contains(relative_path),
            errors,
        );
    }
}

fn validate_doc_frontmatter(
    relative_path: &Path,
    content: &str,
    is_new: bool,
    errors: &mut Vec<String>,
) {
    let fields = parse_doc_frontmatter(content).unwrap_or_default();
    let path = relative_path.display();
    if is_new && requires_maintenance(relative_path) && !fields.contains_key("maintenance") {
        errors.push(format!(
            "new Markdown document {path} requires maintenance in frontmatter"
        ));
    }

    match fields.get("maintenance").map(String::as_str) {
        None | Some("frozen" | "living" | "normative") => {}
        Some(value) => errors.push(format!("invalid maintenance in {path}: {value:?}")),
    }

    let status = fields.get("status").map(String::as_str);
    match status {
        None | Some("open" | "partial" | "done" | "blocked" | "closed") => {}
        Some(value) => errors.push(format!("invalid status in {path}: {value:?}")),
    }

    let needs_status_note = matches!(status, Some("partial" | "blocked"));
    if needs_status_note && fields.get("statusNote").is_none_or(String::is_empty) {
        let value = status.unwrap_or_default();
        errors.push(format!(
            "status {value} in {path} requires non-empty statusNote"
        ));
    }

    if let Some(status_note) = fields.get("statusNote") {
        if status.is_none() {
            errors.push(format!("frontmatter statusNote in {path} requires status"));
        }
        if status_note.is_empty() && !needs_status_note {
            errors.push(format!(
                "frontmatter statusNote in {path} must be non-empty"
            ));
        }
    }

    match fields.get("authority").map(String::as_str) {
        None | Some("reference") => {}
        Some(value) => errors.push(format!("invalid authority in {path}: {value:?}")),
    }

    let lifecycle = fields.get("projectLifecycle").map(String::as_str);
    match lifecycle {
        None | Some("active" | "maintenance" | "paused" | "frozen") => {}
        Some(value) => errors.push(format!("invalid projectLifecycle in {path}: {value:?}")),
    }

    let needs_lifecycle_note = matches!(lifecycle, Some("paused" | "frozen"));
    if needs_lifecycle_note && fields.get("lifecycleNote").is_none_or(String::is_empty) {
        let value = lifecycle.unwrap_or_default();
        errors.push(format!(
            "projectLifecycle {value} in {path} requires non-empty lifecycleNote"
        ));
    }

    if let Some(lifecycle_note) = fields.get("lifecycleNote") {
        if lifecycle.is_none() {
            errors.push(format!(
                "frontmatter lifecycleNote in {path} requires projectLifecycle"
            ));
        }
        if lifecycle_note.is_empty() && !needs_lifecycle_note {
            errors.push(format!(
                "frontmatter lifecycleNote in {path} must be non-empty"
            ));
        }
    }
}

fn parse_doc_frontmatter(content: &str) -> Option<HashMap<String, String>> {
    let rest = content
        .strip_prefix("---\n")
        .or_else(|| content.strip_prefix("---\r\n"))?;
    let mut fields = HashMap::new();
    let mut closed = false;

    for line in rest.lines() {
        if line == "---" {
            closed = true;
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || line.starts_with([' ', '\t']) {
            continue;
        }
        let Some((key, raw_value)) = line.split_once(':') else {
            continue;
        };
        let key = key.trim();
        if !key.is_empty() {
            fields.insert(key.to_string(), unquote_frontmatter_value(raw_value));
        }
    }

    closed.then_some(fields)
}

fn unquote_frontmatter_value(raw_value: &str) -> String {
    let trimmed = raw_value.trim();
    for quote in ['"', '\''] {
        let unquoted = trimmed
            .strip_prefix(quote)
            .and_then(|value| value.strip_suffix(quote));
        if let Some(inner) = unquoted {
            return inner.trim().to_string();
        }
    }
    trimmed.to_string()
}

fn check_agent_files(repo_root: &Path, errors: &mut Vec<String>) {
    let claude = repo_root.join("CLAUDE.md");
    if claude.is_file() && fs::read(&claude).ok().as_deref() != Some(CLAUDE_POINTER.as_bytes()) {
        errors.push("CLAUDE.md must match the @AGENTS.md pointer template".to_string());
    }
}

fn check_branch_sync_contract(repo_root: &Path, errors: &mut Vec<String>) {
    check_required_fragments(
        repo_root,
        "AGENTS.md",
        &[
            "合并到 `master` / `main` 后",
            "回灌并推送到 `dev`",
            "禁止使用 rebase、reset、force push",
        ],
        errors,
    );

    check_required_fragments(
        repo_root,
        "docs/adr/0001-branch-and-pr-governance.md",
        &[
            "### `master` / `main` -> `dev` 合并后回灌",
            "回灌是稳定主线 PR 的必需收口动作",
            "可快进时，优先使用 fast-forward",
        ],
        errors,
    );
    check_required_fragments(
        repo_root,
        "CONTRIBUTING.md",
        &["开始下一轮开发前必须把最新 `origin/master` / `origin/main` 回灌并推送到 `dev`"],
        errors,
    );
    check_required_fragments(
        repo_root,
        ".github/PULL_REQUEST_TEMPLATE.md",
        &["已明确合并后立即把最新稳定主线回灌 `dev` 的执行人和时机"],
        errors,
    );
    check_required_fragments(
        repo_root,
        ".github/rulesets/README.md",
        &["合并到默认分支后，先把最新默认分支回灌并推送到 `dev`"],
        errors,
    );
}

fn check_issue_template_contract(repo_root: &Path, errors: &mut Vec<String>) {
    check_required_fragments(
        repo_root,
        ".github/ISSUE_TEMPLATE/config.yml",
        &[
            "blank_issues_enabled: true",
            "私下报告安全问题",
            "https://github.com/laugh0608/RadishFlow/security/advisories/new",
        ],
        errors,
    );
}

fn check_ruleset_contract(repo_root: &Path, errors: &mut Vec<String>) {
    let relative_path = ".github/rulesets/master-protection.json";
    let Ok(content) = fs::read_to_string(repo_root.join(relative_path)) else {
        return;
    };
    let Ok(ruleset) = serde_json::from_str::<Value>(&content) else {
        return;
    };

    if ruleset.get("target").and_then(Value::as_str) != Some("branch") {
        errors.push("master ruleset target must be branch".to_string());
    }
    if ruleset.get("enforcement").and_then(Value::as_str) != Some("active") {
        errors.push("master ruleset template must declare active enforcement".to_string());
    }

    let includes = ruleset
        .pointer("/conditions/ref_name/include")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        .unwrap_or_default();
    if includes != ["refs/heads/master", "refs/heads/main"] {
        errors.push("master ruleset must target master and main".to_string());
    }

    let rules = ruleset
        .get("rules")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let rule_types = rules
        .iter()
        .filter_map(|rule| rule.get("type").and_then(Value::as_str))
        .collect::<HashSet<_>>();
    for required_type in [
        "deletion",
        "non_fast_forward",
        "pull_request",
        "required_status_checks",
        "commit_message_pattern",
    ] {
        if !rule_types.contains(required_type) {
            errors.push(format!("master ruleset is missing rule: {required_type}"));
        }
    }

    let pull_request = find_rule(rules, "pull_request");
    let merge_methods = pull_request
        .and_then(|rule| rule.pointer("/parameters/allowed_merge_methods"))
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect::<Vec<_>>())
        .unwrap_or_default();
    if merge_methods != ["merge", "rebase"] {
        errors.push("master ruleset must allow merge and rebase, in that order".to_string());
    }
    if pull_request
        .and_then(|rule| rule.pointer("/parameters/required_review_thread_resolution"))
        .and_then(Value::as_bool)
        != Some(true)
    {
        errors.push("master ruleset must require review thread resolution".to_string());
    }
    if pull_request
        .and_then(|rule| rule.pointer("/parameters/required_approving_review_count"))
        .and_then(Value::as_u64)
        != Some(0)
    {
        errors.push("single-maintainer baseline must require zero approvals".to_string());
    }

    let status_checks = find_rule(rules, "required_status_checks");
    let contexts = status_checks
        .and_then(|rule| rule.pointer("/parameters/required_status_checks"))
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.get("context").and_then(Value::as_str))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if contexts != ["Candidate Quality"] {
        errors.push("master ruleset must require only Candidate Quality".to_string());
    }
    if status_checks
        .and_then(|rule| rule.pointer("/parameters/strict_required_status_checks_policy"))
        .and_then(Value::as_bool)
        != Some(true)
    {
        errors.push("master ruleset must require the branch to be up to date".to_string());
    }
}

fn find_rule<'a>(rules: &'a [Value], rule_type: &str) -> Option<&'a Value> {
    rules
        .iter()
        .find(|rule| rule.get("type").and_then(Value::as_str) == Some(rule_type))
}

fn check_workflow_contract(repo_root: &Path, errors: &mut Vec<String>) {
    check_required_fragments(
        repo_root,
        ".github/workflows/pr-check.yml",
        &[
            "pull_request:",
            "      - dev",
            "      - master",
            "      - main",
            "permissions:\n  contents: read",
            "name: Repo Hygiene",
            "name: Candidate Quality",
            "if: always()",
            "plan-pr-checks",
            "check-doc-size.sh --include-advisory --fail-on-exceeded",
            "validate-workspace --skip-format",
            "check-repository-governance",
        ],
        errors,
    );
    check_required_fragments(
        repo_root,
        ".github/workflows/release-check.yml",
        &[
            "workflow_dispatch:",
            "permissions:\n  contents: read",
            "name: Repo Hygiene",
            "check-repository-governance",
        ],
        errors,
    );

    check_required_fragments(
        repo_root,
        ".github/workflows/rust-compatibility.yml",
        &[
            "workflow_dispatch:",
            "permissions:\n  contents: read",
            "RUSTUP_TOOLCHAIN: stable",
            "dtolnay/rust-toolchain@stable",
            "os: [ubuntu-24.04, windows-latest]",
            "./scripts/check-repo.sh",
            "./scripts/check-repo.ps1",
        ],
        errors,
    );

    for relative_path in [
        ".github/workflows/pr-check.yml",
        ".github/workflows/release-check.yml",
        ".github/workflows/rust-compatibility.yml",
    ] {
        let Ok(content) = fs::read_to_string(repo_root.join(relative_path)) else {
            continue;
        };
        if content.contains("macos-") {
            errors.push(format!(
                "workflow {relative_path} must leave macOS native checks to local hosts"
            ));
        }
        for forbidden_trigger in ["pull_request_target:", "workflow_run:"] {
            if content.contains(forbidden_trigger) {
                errors.push(format!(
                    "workflow {relative_path} must not use privileged trigger {forbidden_trigger}"
                ));
            }
        }
    }
}

fn check_pull_request_template_contract(repo_root: &Path, errors: &mut Vec<String>) {
    check_required_fragments(
        repo_root,
        ".github/PULL_REQUEST_TEMPLATE.md",
        &[
            "本次改动符合当前开发范围",
            "CONTRIBUTING.md",
            "SECURITY.md",
            "任职单位或其他第三方的保密材料",
            "未验证内容、回滚方式",
        ],
        errors,
    );
}

fn check_required_fragments(
    repo_root: &Path,
    relative_path: &str,
    fragments: &[&str],
    errors: &mut Vec<String>,
) {
    let Ok(content) = fs::read_to_string(repo_root.join(relative_path)) else {
        return;
    };
    for fragment in fragments {
        if !content.contains(fragment) {
            errors.push(format!(
                "{relative_path} is missing governance contract fragment: {fragment}"
            ));
        }
    }
}

fn check_diff(
    repo_root: &Path,
    base_ref: Option<&str>,
    errors: &mut Vec<String>,
) -> Result<(), io::Error> {
    let commands = if let Some(base_ref) = base_ref {
        let verification = git(repo_root, &["rev-parse", "--verify", base_ref])?;
        if !verification.status.success() {
            errors.push(format!("base ref does not resolve: {base_ref}"));
            return Ok(());
        }
        vec![vec![
            "diff".to_string(),
            "--check".to_string(),
            format!("{base_ref}...HEAD"),
        ]]
    } else {
        vec![
            vec!["diff".to_string(), "--check".to_string()],
            vec![
                "diff".to_string(),
                "--cached".to_string(),
                "--check".to_string(),
            ],
        ]
    };

    for command in commands {
        let args = command.iter().map(String::as_str).collect::<Vec<_>>();
        let result = git(repo_root, &args)?;
        if !result.status.success() {
            let detail = String::from_utf8_lossy(&result.stdout).trim().to_string()
                + String::from_utf8_lossy(&result.stderr).trim();
            errors.push(format!("git {} failed: {detail}", command.join(" ")));
        }
    }

    Ok(())
}

fn git(repo_root: &Path, args: &[&str]) -> Result<std::process::Output, io::Error> {
    Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
}

#[cfg(test)]
mod tests {
    use super::{
        CLAUDE_POINTER, check_agent_files, check_doc_frontmatter, markdown_link_targets,
        parse_inline_link_target, percent_decode, repository_relative_link_target,
    };
    use std::{env, fs, path::PathBuf, process};

    #[test]
    fn markdown_link_targets_skip_code_and_fences() {
        let content = "[doc](docs/README.md) and `[ignored](missing.md)`\n\
                       ```text\n[fenced](missing.md)\n```\n\
                       [external](https://example.com)\n";
        assert_eq!(
            markdown_link_targets(content),
            vec![
                (1, "docs/README.md".to_string()),
                (5, "https://example.com".to_string()),
            ]
        );
    }

    #[test]
    fn markdown_link_targets_collect_multiple_links_on_one_line() {
        assert_eq!(
            markdown_link_targets("[one](README.md) and [two](docs/README.md)\n"),
            vec![
                (1, "README.md".to_string()),
                (1, "docs/README.md".to_string()),
            ]
        );
    }

    #[test]
    fn inline_link_target_supports_titles_and_angle_brackets() {
        assert_eq!(
            parse_inline_link_target("docs/README.md \"Docs\") tail"),
            Some(("docs/README.md".to_string(), 22))
        );
        assert_eq!(
            parse_inline_link_target("<docs/My File.md>) tail"),
            Some(("docs/My File.md".to_string(), 18))
        );
    }

    #[test]
    fn repository_relative_link_target_filters_non_file_targets() {
        assert_eq!(
            repository_relative_link_target("docs/README.md#governance"),
            Some("docs/README.md".to_string())
        );
        assert_eq!(repository_relative_link_target("#heading"), None);
        assert_eq!(repository_relative_link_target("https://example.com"), None);
        assert_eq!(
            repository_relative_link_target("mailto:test@example.com"),
            None
        );
    }

    #[test]
    fn percent_decode_accepts_utf8_paths_and_rejects_invalid_escapes() {
        assert_eq!(
            percent_decode("docs/My%20File.md"),
            Ok("docs/My File.md".to_string())
        );
        assert!(percent_decode("docs/%ZZ.md").is_err());
    }

    #[test]
    fn agent_files_require_claude_pointer_template() {
        let name = format!("radishflow-agent-test-{}", process::id());
        let dir = env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("AGENTS.md"), "# Agents\n").unwrap();
        fs::write(dir.join("CLAUDE.md"), CLAUDE_POINTER).unwrap();

        let mut errors = Vec::new();
        check_agent_files(&dir, &mut errors);
        assert!(errors.is_empty());

        fs::write(dir.join("CLAUDE.md"), "# Agents\n").unwrap();
        check_agent_files(&dir, &mut errors);
        assert_eq!(
            errors,
            vec!["CLAUDE.md must match the @AGENTS.md pointer template".to_string()]
        );

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn maintenance_baseline_includes_prior_pr_commits_and_untracked_documents() {
        let repo = env::temp_dir().join(format!("rf-doc-baseline-{}", process::id()));
        fs::create_dir(&repo).unwrap();
        fs::create_dir(repo.join("docs")).unwrap();
        let git = |args: &[&str]| {
            let output = process::Command::new("git")
                .current_dir(&repo)
                .env_remove("GIT_INDEX_FILE")
                .env_remove("GIT_DIR")
                .env_remove("GIT_WORK_TREE")
                .args([
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=docs@example.invalid",
                    "-c",
                    "commit.gpgsign=false",
                    "-c",
                    "core.hooksPath=disabled-hooks",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(
                output.status.success(),
                "{args:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
        };
        git(&["init", "--quiet"]);
        for document in ["legacy", "added"] {
            fs::write(repo.join(format!("docs/{document}.md")), "# Plain\n").unwrap();
            git(&["add", "docs"]);
            git(&["commit", "--quiet", "-m", document]);
        }
        fs::write(repo.join("docs/local.md"), "# Untracked\n").unwrap();
        let paths = super::repository_files(&repo).unwrap();
        for (base_ref, expected) in [(None, 1), (Some("HEAD~1"), 2)] {
            let baseline = super::baseline_docs(&repo, base_ref).unwrap();
            let mut errors = Vec::new();
            check_doc_frontmatter(&repo, &paths, &baseline, &mut errors);
            assert_eq!(errors.len(), expected, "{errors:?}");
            assert!(errors.iter().any(|e| e.contains("local.md")));
            assert_eq!(
                errors.iter().any(|e| e.contains("added.md")),
                base_ref.is_some()
            );
            assert!(!errors.iter().any(|e| e.contains("legacy.md")));
        }
        assert!(super::baseline_docs(&repo, Some("missing-ref")).is_err());
        fs::remove_dir_all(repo).unwrap();
    }

    #[test]
    fn new_docs_require_maintenance_except_named_entries_and_generated_or_third_party_paths() {
        let mut errors = Vec::new();
        for exempt in [
            "docs/topics/README.md",
            "docs/generated/api.md",
            "docs/third-party/notes.md",
        ] {
            super::validate_doc_frontmatter(exempt.as_ref(), "# Plain", true, &mut errors);
        }
        let path = std::path::Path::new("docs/reference/contract.md");
        super::validate_doc_frontmatter(path, "# Pre-existing", false, &mut errors);
        super::validate_doc_frontmatter(
            path,
            "---\r\nmaintenance: normative\r\n---\r\n",
            true,
            &mut errors,
        );
        assert!(errors.is_empty(), "{errors:?}");
        for invalid in [
            "# New",
            "---\nstatus: open\n---\n",
            "---\nmaintenance: living\n",
        ] {
            super::validate_doc_frontmatter(path, invalid, true, &mut errors);
        }
        assert_eq!(errors.len(), 3);
        assert!(errors.iter().all(|e| e.contains("requires maintenance")));
    }

    #[test]
    fn doc_frontmatter_validates_controlled_values_and_ignores_plain_docs() {
        let name = format!("radishflow-frontmatter-test-{}", process::id());
        let dir = env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("docs")).unwrap();

        let valid = concat!(
            "---\n",
            "maintenance: living\n",
            "status: partial\n",
            "statusNote: waiting\n",
            "authority: reference\n",
            "---\n",
        );
        let invalid = concat!(
            "---\n",
            "maintenance: draft\n",
            "status: blocked\n",
            "authority: custom\n",
            "---\n",
        );
        fs::write(dir.join("README.md"), "---\nmaintenance: draft\n---\n").unwrap();
        fs::write(dir.join("docs/plain.md"), "# Plain doc\n").unwrap();
        fs::write(dir.join("docs/unclosed.md"), "---\nmaintenance: draft\n").unwrap();
        fs::write(dir.join("docs/valid.md"), valid).unwrap();
        fs::write(dir.join("docs/invalid.md"), invalid).unwrap();
        fs::write(
            dir.join("docs/orphan-note.md"),
            "---\nstatusNote: \"\"\n---\n",
        )
        .unwrap();
        fs::write(dir.join("docs/bad-status.md"), "---\nstatus: wip\n---\n").unwrap();

        let paths = vec![
            PathBuf::from("README.md"),
            PathBuf::from("docs/plain.md"),
            PathBuf::from("docs/unclosed.md"),
            PathBuf::from("docs/valid.md"),
            PathBuf::from("docs/invalid.md"),
            PathBuf::from("docs/orphan-note.md"),
            PathBuf::from("docs/bad-status.md"),
        ];
        let mut errors = Vec::new();
        check_doc_frontmatter(&dir, &paths, &paths.iter().cloned().collect(), &mut errors);

        assert_eq!(errors.len(), 6, "unexpected errors: {errors:?}");
        assert!(errors.iter().any(|e| e.contains("invalid maintenance")));
        assert!(errors.iter().any(|e| e.contains("invalid status")));
        assert!(errors.iter().any(|e| e.contains("status blocked")));
        assert!(errors.iter().any(|e| e.contains("invalid authority")));
        assert!(errors.iter().any(|e| e.contains("requires status")));
        assert!(errors.iter().any(|e| e.contains("must be non-empty")));

        let _ = fs::remove_dir_all(&dir);
    }
}
