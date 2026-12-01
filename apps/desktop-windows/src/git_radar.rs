//! Live workspace and git intelligence radar.
//!
//! Inspects a workspace folder with the real `git` executable (no console
//! window, no stdin, stderr discarded) and returns a JSON snapshot of the
//! branch, upstream drift, changed files with line counts, recent commits,
//! detected tech stack, and a bounded diff excerpt for prompt injection.

use std::{
    collections::HashMap,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use serde_json::{json, Value};

use crate::AppResult;

/// Windows `CREATE_NO_WINDOW`: git runs without flashing a console window.
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// Default cap for `diff_excerpt` in [`scan_git_radar`].
const DIFF_EXCERPT_MAX_CHARS: usize = 6_000;
/// Number of commits listed in `recent_commits`.
const RECENT_COMMIT_LIMIT: &str = "10";
/// Upper bound on bytes read from any single git invocation.
const MAX_GIT_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Upper bound on entries in the `files` array (counts still cover every file).
const MAX_RADAR_FILES: usize = 500;
/// Changed files listed in the prompt summary.
const PROMPT_FILE_LIMIT: usize = 25;
const TRUNCATION_MARKER: &str = "\n[diff truncated]";
/// `%x1f` (unit separator) used between `git log` format fields.
const FIELD_SEP: char = '\u{1f}';

const TECH_MARKERS: &[(&str, &[&str])] = &[
    ("Rust", &["Cargo.toml"]),
    ("Node.js", &["package.json"]),
    ("Python", &["pyproject.toml", "requirements.txt"]),
    ("Android/Gradle", &["build.gradle", "build.gradle.kts"]),
    ("Win32 Desktop", &["apps/desktop-windows"]),
    ("GitHub Actions", &[".github/workflows"]),
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct RadarFile {
    path: String,
    status: &'static str,
    added: u64,
    deleted: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct RadarCommit {
    sha: String,
    subject: String,
    author: String,
    relative_time: String,
}

#[derive(Debug, Default, Serialize)]
struct GitRadar {
    is_git_repo: bool,
    root: String,
    repo_name: String,
    branch: String,
    head_sha: String,
    head_subject: String,
    head_time: String,
    ahead: u64,
    behind: u64,
    dirty_count: usize,
    staged_count: usize,
    modified_count: usize,
    untracked_count: usize,
    total_added: u64,
    total_deleted: u64,
    tech_stack: Vec<String>,
    files: Vec<RadarFile>,
    recent_commits: Vec<RadarCommit>,
    diff_excerpt: String,
    scanned_at_ms: u64,
}

/// One record of `git status --porcelain=v1 -z`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StatusEntry {
    x: char,
    y: char,
    path: String,
}

impl StatusEntry {
    fn is_untracked(&self) -> bool {
        self.x == '?' && self.y == '?'
    }

    fn is_unmerged(&self) -> bool {
        self.x == 'U'
            || self.y == 'U'
            || (self.x == 'A' && self.y == 'A')
            || (self.x == 'D' && self.y == 'D')
    }

    fn is_staged(&self) -> bool {
        !self.is_untracked() && !self.is_unmerged() && self.x != ' '
    }

    fn is_modified(&self) -> bool {
        !self.is_untracked() && self.y != ' '
    }

    /// Collapses the XY pair to one of `M`, `A`, `D`, `R`, `??` (or `U` for conflicts).
    fn status_code(&self) -> &'static str {
        if self.is_untracked() {
            return "??";
        }
        if self.is_unmerged() {
            return "U";
        }
        let code = if self.x != ' ' { self.x } else { self.y };
        match code {
            'A' | 'C' => "A",
            'D' => "D",
            'R' => "R",
            _ => "M",
        }
    }
}

/// Scans `workdir` (or the process working directory) and returns the radar JSON.
pub fn scan_git_radar(workdir: Option<&Path>) -> AppResult<Value> {
    let radar = scan(workdir, DIFF_EXCERPT_MAX_CHARS)?;
    Ok(serde_json::to_value(&radar)?)
}

/// Returns `{ is_git_repo, branch, head_sha, summary, diff_excerpt }` for chat/ACP
/// prompts. `max_chars` bounds `diff_excerpt`; the summary lists at most
/// [`PROMPT_FILE_LIMIT`] files.
pub fn build_diff_prompt_context(workdir: Option<&Path>, max_chars: usize) -> AppResult<Value> {
    let radar = scan(workdir, max_chars)?;
    Ok(json!({
        "is_git_repo": radar.is_git_repo,
        "branch": radar.branch,
        "head_sha": radar.head_sha,
        "summary": prompt_summary(&radar),
        "diff_excerpt": radar.diff_excerpt,
    }))
}

fn scan(workdir: Option<&Path>, excerpt_max_chars: usize) -> AppResult<GitRadar> {
    let dir = resolve_workdir(workdir)?;
    let scanned_at_ms = now_ms();
    let Some(toplevel) = git_line(&dir, &["rev-parse", "--show-toplevel"]) else {
        return Ok(GitRadar {
            root: display_path(&dir),
            repo_name: folder_name(&dir),
            tech_stack: detect_tech_stack(&dir),
            scanned_at_ms,
            ..GitRadar::default()
        });
    };
    let root = PathBuf::from(&toplevel);

    let entries = parse_porcelain_status(&git_raw(&root, &["status", "--porcelain=v1", "-z", "-uall"]));
    let mut numstat = parse_numstat_map(&git_raw(&root, &["diff", "--numstat", "-z", "--no-ext-diff"]));
    for (path, (added, deleted)) in parse_numstat_map(&git_raw(
        &root,
        &["diff", "--cached", "--numstat", "-z", "--no-ext-diff"],
    )) {
        let slot = numstat.entry(path).or_insert((0, 0));
        slot.0 += added;
        slot.1 += deleted;
    }

    let mut radar = GitRadar {
        is_git_repo: true,
        root: toplevel.clone(),
        repo_name: folder_name(&root),
        tech_stack: detect_tech_stack(&root),
        scanned_at_ms,
        dirty_count: entries.len(),
        ..GitRadar::default()
    };
    for entry in &entries {
        radar.staged_count += usize::from(entry.is_staged());
        radar.modified_count += usize::from(entry.is_modified());
        radar.untracked_count += usize::from(entry.is_untracked());
        let (added, deleted) = numstat.get(&entry.path).copied().unwrap_or((0, 0));
        radar.total_added += added;
        radar.total_deleted += deleted;
        if radar.files.len() < MAX_RADAR_FILES {
            radar.files.push(RadarFile {
                path: entry.path.clone(),
                status: entry.status_code(),
                added,
                deleted,
            });
        }
    }

    radar.branch = git_line(&root, &["rev-parse", "--abbrev-ref", "HEAD"])
        .or_else(|| git_line(&root, &["symbolic-ref", "--short", "-q", "HEAD"]))
        .unwrap_or_default();
    radar.head_sha = git_line(&root, &["rev-parse", "--short", "HEAD"]).unwrap_or_default();
    if let Some(head) = git_line(&root, &["log", "-n", "1", "--format=%s%x1f%cr"]) {
        let mut parts = head.splitn(2, FIELD_SEP);
        radar.head_subject = parts.next().unwrap_or_default().to_owned();
        radar.head_time = parts.next().unwrap_or_default().to_owned();
    }
    if let Some(counts) = git_line(
        &root,
        &["rev-list", "--left-right", "--count", "HEAD...@{upstream}"],
    ) {
        let mut parts = counts.split_whitespace().map(|n| n.parse::<u64>().unwrap_or(0));
        radar.ahead = parts.next().unwrap_or(0);
        radar.behind = parts.next().unwrap_or(0);
    }
    radar.recent_commits = parse_recent_commits(&git_raw(
        &root,
        &["log", "-n", RECENT_COMMIT_LIMIT, "--format=%h%x1f%s%x1f%an%x1f%cr"],
    ));
    if !entries.is_empty() {
        radar.diff_excerpt = diff_excerpt(&root, excerpt_max_chars);
    }
    Ok(radar)
}

/// Unstaged diff first, then staged diff, then `git status --short` when only
/// untracked files (or binary-only changes) remain.
fn diff_excerpt(root: &Path, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    // Enough bytes for `max_chars` complete chars even if the read cuts a sequence.
    let byte_cap = max_chars
        .saturating_mul(4)
        .saturating_add(4)
        .min(MAX_GIT_OUTPUT_BYTES);
    let attempts: [&[&str]; 3] = [
        &["diff", "--no-color", "--no-ext-diff", "-U2"],
        &["diff", "--cached", "--no-color", "--no-ext-diff", "-U2"],
        &["status", "--short", "-uall"],
    ];
    for args in attempts {
        if let Ok(run) = run_git_limited(root, args, byte_cap) {
            if run.ok && !run.stdout.trim().is_empty() {
                return bounded_excerpt(&run.stdout, max_chars);
            }
        }
    }
    String::new()
}

fn prompt_summary(radar: &GitRadar) -> String {
    let stack = if radar.tech_stack.is_empty() {
        "unknown".to_owned()
    } else {
        radar.tech_stack.join(", ")
    };
    if !radar.is_git_repo {
        return format!(
            "Folder {} is not a git repository.\nTech stack: {stack}.",
            radar.root
        );
    }
    let mut lines = Vec::new();
    let head = if radar.head_sha.is_empty() {
        "(no commits yet)".to_owned()
    } else {
        format!("@ {}: {} ({})", radar.head_sha, radar.head_subject, radar.head_time)
    };
    lines.push(format!(
        "Repository {} ({}) on branch {} {head}.",
        radar.repo_name, radar.root, radar.branch
    ));
    lines.push(format!(
        "Upstream: {} ahead, {} behind.",
        radar.ahead, radar.behind
    ));
    if radar.dirty_count == 0 {
        lines.push("Working tree: clean.".to_owned());
    } else {
        lines.push(format!(
            "Working tree: {} changed files ({} staged, {} modified, {} untracked), +{}/-{} lines.",
            radar.dirty_count,
            radar.staged_count,
            radar.modified_count,
            radar.untracked_count,
            radar.total_added,
            radar.total_deleted
        ));
    }
    lines.push(format!("Tech stack: {stack}."));
    if !radar.files.is_empty() {
        lines.push("Changed files:".to_owned());
        for file in radar.files.iter().take(PROMPT_FILE_LIMIT) {
            if file.status == "??" {
                lines.push(format!("- ?? {}", file.path));
            } else {
                lines.push(format!(
                    "- {} {} (+{}/-{})",
                    file.status, file.path, file.added, file.deleted
                ));
            }
        }
        if radar.dirty_count > PROMPT_FILE_LIMIT {
            lines.push(format!(
                "- ... and {} more",
                radar.dirty_count - PROMPT_FILE_LIMIT
            ));
        }
    }
    lines.join("\n")
}

/// Parses `git status --porcelain=v1 -z` output. Rename/copy records carry
/// the original path in the following NUL-separated field, which is skipped.
fn parse_porcelain_status(output: &str) -> Vec<StatusEntry> {
    let mut entries = Vec::new();
    let mut records = output.split('\0');
    while let Some(record) = records.next() {
        let mut chars = record.chars();
        let (Some(x), Some(y), Some(' ')) = (chars.next(), chars.next(), chars.next()) else {
            continue;
        };
        let path = chars.as_str();
        if path.is_empty() {
            continue;
        }
        if matches!(x, 'R' | 'C') || matches!(y, 'R' | 'C') {
            // Skip the original path of a rename/copy record.
            let _orig_path = records.next();
        }
        entries.push(StatusEntry {
            x,
            y,
            path: path.to_owned(),
        });
    }
    entries
}

/// Parses `git diff --numstat -z` into `path -> (added, deleted)`. Binary
/// files (`-`) count as zero; renames are keyed by their new path.
fn parse_numstat_map(output: &str) -> HashMap<String, (u64, u64)> {
    let mut map: HashMap<String, (u64, u64)> = HashMap::new();
    let mut records = output.split('\0');
    while let Some(record) = records.next() {
        let mut fields = record.splitn(3, '\t');
        let (Some(added), Some(deleted), Some(path)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let path = if path.is_empty() {
            let _old_path = records.next();
            match records.next() {
                Some(new_path) if !new_path.is_empty() => new_path,
                _ => continue,
            }
        } else {
            path
        };
        let slot = map.entry(path.to_owned()).or_insert((0, 0));
        slot.0 += added.trim().parse::<u64>().unwrap_or(0);
        slot.1 += deleted.trim().parse::<u64>().unwrap_or(0);
    }
    map
}

/// Parses `git log --format=%h%x1f%s%x1f%an%x1f%cr` lines.
fn parse_recent_commits(output: &str) -> Vec<RadarCommit> {
    output
        .lines()
        .filter_map(|line| {
            let mut parts = line.trim_end_matches('\r').splitn(4, FIELD_SEP);
            let sha = parts.next()?.trim();
            if sha.is_empty() {
                return None;
            }
            Some(RadarCommit {
                sha: sha.to_owned(),
                subject: parts.next().unwrap_or_default().to_owned(),
                author: parts.next().unwrap_or_default().to_owned(),
                relative_time: parts.next().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// Returns the longest prefix of `text` holding at most `max_chars` chars.
fn truncate_utf8_chars(text: &str, max_chars: usize) -> &str {
    match text.char_indices().nth(max_chars) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}

/// Caps `text` at `max_chars` chars (marker included), preferring a line break.
fn bounded_excerpt(text: &str, max_chars: usize) -> String {
    let text = text.trim_end();
    if truncate_utf8_chars(text, max_chars).len() == text.len() {
        return text.to_owned();
    }
    let marker_chars = TRUNCATION_MARKER.chars().count();
    if max_chars <= marker_chars {
        return truncate_utf8_chars(text, max_chars).to_owned();
    }
    let head = truncate_utf8_chars(text, max_chars - marker_chars);
    let head = match head.rfind('\n') {
        Some(index) if index >= head.len() / 2 => &head[..index],
        _ => head,
    };
    format!("{head}{TRUNCATION_MARKER}")
}

fn detect_tech_stack(root: &Path) -> Vec<String> {
    TECH_MARKERS
        .iter()
        .filter(|(_, markers)| markers.iter().any(|marker| root.join(marker).exists()))
        .map(|(name, _)| (*name).to_owned())
        .collect()
}

fn resolve_workdir(workdir: Option<&Path>) -> AppResult<PathBuf> {
    let dir = match workdir {
        Some(path) if path.is_absolute() => path.to_path_buf(),
        Some(path) => std::env::current_dir()?.join(path),
        None => std::env::current_dir()?,
    };
    if !dir.is_dir() {
        return Err(format!("workspace folder not found: {}", dir.display()).into());
    }
    Ok(dir)
}

fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    text.strip_prefix("//?/").map(str::to_owned).unwrap_or(text)
}

fn folder_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| display_path(path))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

struct GitRun {
    ok: bool,
    stdout: String,
}

fn git_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command
        .args(["-c", "core.quotepath=false", "-c", "color.ui=never"])
        .args(args)
        .current_dir(dir)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_TERMINAL_PROMPT", "0")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Runs git, reading at most `max_bytes` of stdout. Output cut at the limit
/// counts as success; the child is killed instead of draining the rest.
fn run_git_limited(dir: &Path, args: &[&str], max_bytes: usize) -> AppResult<GitRun> {
    let mut child = git_command(dir, args)
        .spawn()
        .map_err(|error| format!("failed to start git: {error}"))?;
    let mut bytes = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take(max_bytes as u64 + 1)
            .read_to_end(&mut bytes)?;
    }
    let truncated = bytes.len() > max_bytes;
    if truncated {
        bytes.truncate(max_bytes);
        let _ = child.kill();
    }
    let status = child.wait()?;
    Ok(GitRun {
        ok: truncated || status.success(),
        stdout: String::from_utf8_lossy(&bytes).into_owned(),
    })
}

fn run_git(dir: &Path, args: &[&str]) -> AppResult<GitRun> {
    run_git_limited(dir, args, MAX_GIT_OUTPUT_BYTES)
}

/// Raw stdout of a successful run, or empty on failure.
fn git_raw(dir: &Path, args: &[&str]) -> String {
    match run_git(dir, args) {
        Ok(run) if run.ok => run.stdout,
        _ => String::new(),
    }
}

/// First line of a successful run, trimmed; `None` on failure or empty output.
fn git_line(dir: &Path, args: &[&str]) -> Option<String> {
    let stdout = git_raw(dir, args);
    let line = stdout.lines().next()?.trim();
    (!line.is_empty()).then(|| line.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    fn git_ok(dir: &Path, args: &[&str]) {
        let run = run_git(dir, args).expect("git should start");
        assert!(run.ok, "git {args:?} failed in {}", dir.display());
    }

    #[test]
    fn git_radar_parses_porcelain_status() {
        let output = "MM src/a.rs\0 M b.rs\0?? new file.txt\0R  new.rs\0old.rs\0A  added.rs\0 D gone.rs\0UU conflict.rs\0";
        let entries = parse_porcelain_status(output);
        let summary: Vec<(&str, &str)> = entries
            .iter()
            .map(|e| (e.path.as_str(), e.status_code()))
            .collect();
        assert_eq!(
            summary,
            vec![
                ("src/a.rs", "M"),
                ("b.rs", "M"),
                ("new file.txt", "??"),
                ("new.rs", "R"),
                ("added.rs", "A"),
                ("gone.rs", "D"),
                ("conflict.rs", "U"),
            ]
        );
        let staged = entries.iter().filter(|e| e.is_staged()).count();
        let modified = entries.iter().filter(|e| e.is_modified()).count();
        let untracked = entries.iter().filter(|e| e.is_untracked()).count();
        assert_eq!((staged, modified, untracked), (3, 4, 1));
        assert!(parse_porcelain_status("").is_empty());
    }

    #[test]
    fn git_radar_parses_numstat_map() {
        let output = "3\t1\tsrc/main.rs\0-\t-\tlogo.png\0\
                      5\t0\t\0old name.rs\0new name.rs\0\
                      2\t2\tsrc/main.rs\0";
        let map = parse_numstat_map(output);
        assert_eq!(map.get("src/main.rs"), Some(&(5, 3)));
        assert_eq!(map.get("logo.png"), Some(&(0, 0)));
        assert_eq!(map.get("new name.rs"), Some(&(5, 0)));
        assert!(!map.contains_key("old name.rs"));
        assert_eq!(map.len(), 3);
    }

    #[test]
    fn git_radar_parses_recent_commits() {
        let output = "2d5c2c3\x1fComplete live model\x1fson\x1f2 hours ago\n\
                      7590ca3\x1fMerge w18b: a\x1fb\x1fCodex\x1f3 days ago\r\n\n";
        let commits = parse_recent_commits(output);
        assert_eq!(commits.len(), 2);
        assert_eq!(
            commits[0],
            RadarCommit {
                sha: "2d5c2c3".into(),
                subject: "Complete live model".into(),
                author: "son".into(),
                relative_time: "2 hours ago".into(),
            }
        );
        assert_eq!(commits[1].subject, "Merge w18b: a");
        assert_eq!(commits[1].relative_time, "Codex\x1f3 days ago");
    }

    #[test]
    fn git_radar_truncates_on_utf8_boundaries() {
        assert_eq!(truncate_utf8_chars("héllo→世界", 0), "");
        assert_eq!(truncate_utf8_chars("héllo→世界", 2), "hé");
        assert_eq!(truncate_utf8_chars("héllo→世界", 7), "héllo→世");
        assert_eq!(truncate_utf8_chars("héllo→世界", 50), "héllo→世界");

        let long = "line one 世界\n".repeat(200);
        let excerpt = bounded_excerpt(&long, 100);
        assert!(excerpt.chars().count() <= 100);
        assert!(excerpt.ends_with(TRUNCATION_MARKER));
        assert!(excerpt.starts_with("line one 世界\n"));
        assert_eq!(bounded_excerpt("short\n", 100), "short");
        assert_eq!(bounded_excerpt("世界世界世界", 3), "世界世");
    }

    #[test]
    fn git_radar_scans_real_temp_repo() {
        let repo = TempDir::new().expect("temp repo");
        let dir = repo.path();
        git_ok(dir, &["init", "-q"]);
        fs::write(dir.join("README.md"), "hello\n").unwrap();
        fs::write(dir.join("Cargo.toml"), "[package]\nname = \"radar\"\n").unwrap();
        git_ok(dir, &["add", "README.md", "Cargo.toml"]);
        git_ok(
            dir,
            &[
                "-c",
                "user.name=Radar Test",
                "-c",
                "user.email=radar@example.invalid",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--no-verify",
                "-m",
                "initial radar commit",
            ],
        );
        fs::write(dir.join("README.md"), "hello\nworld\nradar\n").unwrap();
        fs::write(dir.join("notes.txt"), "untracked\n").unwrap();

        let radar = scan_git_radar(Some(dir)).expect("scan temp repo");
        assert_eq!(radar["is_git_repo"], true);
        assert!(!radar["branch"].as_str().unwrap().is_empty());
        assert!(!radar["head_sha"].as_str().unwrap().is_empty());
        assert_eq!(radar["head_subject"], "initial radar commit");
        assert_eq!(radar["recent_commits"].as_array().unwrap().len(), 1);
        assert_eq!(radar["recent_commits"][0]["author"], "Radar Test");
        assert_eq!(radar["dirty_count"], 2);
        assert_eq!(radar["staged_count"], 0);
        assert_eq!(radar["modified_count"], 1);
        assert_eq!(radar["untracked_count"], 1);
        assert_eq!(radar["total_added"], 2);
        assert!(radar["total_added"].as_u64().unwrap() > 0);
        assert_eq!(radar["ahead"], 0);
        assert_eq!(radar["behind"], 0);
        assert!(radar["tech_stack"]
            .as_array()
            .unwrap()
            .contains(&json!("Rust")));
        let files = radar["files"].as_array().unwrap();
        assert!(files.contains(&json!({
            "path": "README.md", "status": "M", "added": 2, "deleted": 0
        })));
        assert!(files.contains(&json!({
            "path": "notes.txt", "status": "??", "added": 0, "deleted": 0
        })));
        let excerpt = radar["diff_excerpt"].as_str().unwrap();
        assert!(excerpt.contains("README.md") && excerpt.contains("+radar"));
        assert!(radar["scanned_at_ms"].as_u64().unwrap() > 0);

        let context = build_diff_prompt_context(Some(dir), 40).expect("prompt context");
        assert_eq!(context["is_git_repo"], true);
        assert_eq!(context["branch"], radar["branch"]);
        let summary = context["summary"].as_str().unwrap();
        assert!(summary.contains("2 changed files"), "{summary}");
        assert!(summary.contains("- M README.md (+2/-0)"), "{summary}");
        assert!(context["diff_excerpt"].as_str().unwrap().chars().count() <= 40);

        // Only an untracked file left: the excerpt falls back to `git status --short`.
        git_ok(dir, &["checkout", "--", "README.md"]);
        let radar = scan_git_radar(Some(dir)).expect("rescan");
        assert_eq!(radar["dirty_count"], 1);
        assert_eq!(radar["diff_excerpt"], "?? notes.txt");
    }

    #[test]
    fn git_radar_reports_non_git_folder() {
        let folder = TempDir::new().expect("temp folder");
        let dir = folder.path();
        if git_line(dir, &["rev-parse", "--show-toplevel"]).is_some() {
            eprintln!("temp dir sits inside a git repo; skipping non-git assertion");
            return;
        }
        fs::write(dir.join("package.json"), "{}").unwrap();
        let radar = scan_git_radar(Some(dir)).expect("scan non-git folder");
        assert_eq!(radar["is_git_repo"], false);
        assert_eq!(radar["tech_stack"], json!(["Node.js"]));
        assert_eq!(radar["files"], json!([]));
        assert_eq!(radar["recent_commits"], json!([]));
        assert_eq!(radar["dirty_count"], 0);
        assert!(!radar["repo_name"].as_str().unwrap().is_empty());

        let context = build_diff_prompt_context(Some(dir), 500).expect("context");
        assert_eq!(context["is_git_repo"], false);
        assert!(context["summary"]
            .as_str()
            .unwrap()
            .contains("is not a git repository"));

        let missing = dir.join("does-not-exist");
        assert!(scan_git_radar(Some(&missing)).is_err());
    }
}
