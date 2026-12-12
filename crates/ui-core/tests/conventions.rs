//! Repository rules that used to be prose in AGENTS.md, checked over the source tree:
//! no silenced lints or ignored tests, WebGL2 as the floor of the renderer, the end of a
//! press on `Event::CaptureLost`, every public widget in the tests and the catalog, and
//! paths and commands in docs/feature-map.md that exist, and no run records in the tree.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every file under `dir` (relative to the workspace root) with one of `extensions`.
fn files(dir: &str, extensions: &[&str]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut stack = vec![root().join(dir)];
    while let Some(path) = stack.pop() {
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e))
            {
                let text = fs::read_to_string(&path).unwrap_or_default();
                let name = path
                    .strip_prefix(root())
                    .unwrap_or(&path)
                    .display()
                    .to_string()
                    // Compared with `/`-separated constants on every platform.
                    .replace('\\', "/");
                out.push((name, text));
            }
        }
    }
    out.sort();
    out
}

/// This file, which names the patterns it looks for.
const THIS_FILE: &str = "crates/ui-core/tests/conventions.rs";

fn rust_sources() -> Vec<(String, String)> {
    ["crates", "apps"]
        .iter()
        .flat_map(|dir| files(dir, &["rs"]))
        .filter(|(name, _)| name != THIS_FILE)
        .collect()
}

/// Lines of `text` that contain any of `patterns`, outside `//` comments.
fn offending_lines(name: &str, text: &str, patterns: &[&str]) -> Vec<String> {
    text.lines()
        .enumerate()
        .filter(|(_, line)| {
            let code = line.split("//").next().unwrap_or("");
            patterns.iter().any(|p| code.contains(p))
        })
        .map(|(i, line)| format!("{name}:{}: {}", i + 1, line.trim()))
        .collect()
}

fn lint_suppressions(sources: &[(String, String)]) -> Vec<String> {
    const SILENCERS: [&str; 4] = ["#[allow(", "#![allow(", "#[expect(", "#![expect("];
    sources
        .iter()
        .flat_map(|(name, text)| offending_lines(name, text, &SILENCERS))
        .collect()
}

/// Warnings and clippy findings are fixed, not silenced (CI denies warnings).
#[test]
fn no_lint_is_silenced() {
    let found = lint_suppressions(&rust_sources());
    assert!(
        found.is_empty(),
        "fix the warning instead of silencing it:\n{}",
        found.join("\n")
    );
}

/// Tests are not switched off; removing or ignoring one needs a person's agreement.
#[test]
fn no_test_is_ignored() {
    let found: Vec<_> = rust_sources()
        .iter()
        .flat_map(|(name, text)| offending_lines(name, text, &["#[ignore"]))
        .collect();
    assert!(
        found.is_empty(),
        "tests must not be marked #[ignore]:\n{}",
        found.join("\n")
    );
}

/// Shader stages and bindings the WebGL2 backend cannot run.
const BEYOND_WEBGL2: [&str; 9] = [
    "@compute",
    "var<storage",
    "texture_storage_",
    "create_compute_pipeline",
    "ComputePipeline",
    "ComputePass",
    "BufferBindingType::Storage",
    "BindingType::StorageTexture",
    "Features::all",
];

fn beyond_webgl2(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .flat_map(|(name, text)| offending_lines(name, text, &BEYOND_WEBGL2))
        .collect()
}

/// WebGL2 is the floor of the renderer (docs/architecture.md §2): no compute shaders,
/// storage buffers or storage textures, and the device asks only for what WebGL2 gives.
#[test]
fn the_renderer_stays_within_webgl2() {
    let mut sources = files("crates", &["rs", "wgsl"]);
    sources.extend(files("apps", &["rs", "wgsl"]));
    sources.retain(|(name, _)| name != THIS_FILE);
    let found = beyond_webgl2(&sources);
    assert!(
        found.is_empty(),
        "the renderer must run on WebGL2:\n{}",
        found.join("\n")
    );
    let gpu = fs::read_to_string(root().join("crates/ui-render-wgpu/src/gpu.rs")).unwrap();
    assert!(
        gpu.contains("Limits::downlevel_webgl2_defaults()"),
        "the device must start from the WebGL2 limits"
    );
    assert!(
        gpu.contains("required_features: wgpu::Features::empty()"),
        "the device must require no optional features"
    );
}

/// Files that capture the pointer without handling `Event::CaptureLost`, known when
/// this check was written. Each is a follow-up to fix (with a test that disables or
/// hides the widget mid-press), not a pattern to copy; the list may only shrink.
const CAPTURE_LOST_TODO: [&str; 2] = [
    // A helper: the widgets that own it end its drag on `FocusChanged(false)`.
    "crates/ui-core/src/widgets/editable.rs",
    "apps/demo/src/catalog/foundation.rs",
];

fn captures_without_capture_lost(sources: &[(String, String)]) -> Vec<String> {
    sources
        .iter()
        .filter(|(name, text)| {
            text.contains("capture_pointer()")
                && !text.contains("CaptureLost")
                && !name.contains("/tests/")
                && !CAPTURE_LOST_TODO.contains(&name.as_str())
        })
        .map(|(name, _)| name.clone())
        .collect()
}

/// A widget that captures the pointer ends its press or drag on `Event::CaptureLost`
/// (docs/architecture.md, "The end of a press").
#[test]
fn pointer_captures_end_on_capture_lost() {
    let sources = rust_sources();
    let found = captures_without_capture_lost(&sources);
    assert!(
        found.is_empty(),
        "these call capture_pointer() but never handle Event::CaptureLost; end the press \
         there and test it by disabling or hiding the widget mid-press:\n{}",
        found.join("\n")
    );
    for name in CAPTURE_LOST_TODO {
        let text = &sources.iter().find(|(n, _)| n == name).unwrap().1;
        assert!(
            !text.contains("CaptureLost"),
            "{name} handles CaptureLost now: remove it from CAPTURE_LOST_TODO"
        );
    }
}

/// Every file in the repository outside build output and version control, by name.
fn repository_files() -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![root()];
    while let Some(path) = stack.pop() {
        let Ok(entries) = fs::read_dir(&path) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if path.is_dir() {
                if !matches!(
                    name,
                    "target" | ".git" | ".verify" | "node_modules" | "dist"
                ) {
                    stack.push(path);
                }
            } else if let Ok(relative) = path.strip_prefix(root()) {
                out.push(relative.display().to_string().replace('\\', "/"));
            }
        }
    }
    out.sort();
    out
}

/// Transcripts, logs and diffs: copies of code as it was at some other time.
fn run_records(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|name| {
            [".jsonl", ".log", ".diff", ".patch"]
                .iter()
                .any(|ext| name.ends_with(ext))
        })
        .cloned()
        .collect()
}

/// A repository-wide search returns these before the code, and they go stale with it
/// (the December 2026 audit's transcripts were 99.9% of a `grep -rn` for a symbol they
/// mention). Keep them in git history, or outside the repository.
#[test]
fn no_run_records_are_kept_in_the_tree() {
    let found = run_records(&repository_files());
    assert!(
        found.is_empty(),
        "transcripts, logs and diffs do not belong in the tree; delete them (a commit \
         keeps them) or keep them outside the repository:\n{}",
        found.join("\n")
    );
}

/// The public widget types in `widgets/` (`pub struct X` with `impl Widget for X`).
fn public_widgets(sources: &[(String, String)]) -> BTreeSet<String> {
    let mut public = BTreeSet::new();
    let mut implemented = BTreeSet::new();
    for (_, text) in sources {
        for line in text.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("pub struct ") {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                public.insert(name);
            }
            if let Some((_, rest)) = line.split_once("Widget for ")
                && line.starts_with("impl")
            {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                implemented.insert(name);
            }
        }
    }
    public.intersection(&implemented).cloned().collect()
}

fn mentions(sources: &[(String, String)], word: &str) -> bool {
    sources.iter().any(|(_, text)| {
        text.match_indices(word).any(|(i, _)| {
            let before = text[..i].chars().next_back();
            let after = text[i + word.len()..].chars().next();
            let boundary = |c: Option<char>| !c.is_some_and(|c| c.is_alphanumeric() || c == '_');
            boundary(before) && boundary(after)
        })
    })
}

/// Every public widget has tests in `crates/ui-core/tests/` and an example in the
/// demo's catalog.
#[test]
fn every_public_widget_is_tested_and_in_the_catalog() {
    let widgets = public_widgets(&files("crates/ui-core/src/widgets", &["rs"]));
    assert!(widgets.len() > 40, "found only {widgets:?}");
    let tests = files("crates/ui-core/tests", &["rs"]);
    let catalog = files("apps/demo/src/catalog", &["rs"]);
    let untested: Vec<_> = widgets.iter().filter(|w| !mentions(&tests, w)).collect();
    let missing: Vec<_> = widgets.iter().filter(|w| !mentions(&catalog, w)).collect();
    assert!(
        untested.is_empty(),
        "no test in crates/ui-core/tests/ names {untested:?}"
    );
    assert!(
        missing.is_empty(),
        "no catalog example in apps/demo/src/catalog/ names {missing:?}"
    );
}

/// Expands `a/{b,c}.rs` into `a/b.rs` and `a/c.rs`.
fn expand(path: &str) -> Vec<String> {
    match (path.find('{'), path.find('}')) {
        (Some(open), Some(close)) if open < close => path[open + 1..close]
            .split(',')
            .flat_map(|part| expand(&format!("{}{}{}", &path[..open], part, &path[close + 1..])))
            .collect(),
        _ => vec![path.to_owned()],
    }
}

/// The paths named in docs/feature-map.md, with its `widgets/` and `catalog/` shorthands
/// written out.
fn feature_map_paths(map: &str) -> Vec<String> {
    let mut paths = Vec::new();
    for (i, token) in map.split('`').enumerate() {
        // Odd pieces are inside backticks.
        if i % 2 == 0 || token.contains(' ') || !token.contains('/') {
            continue;
        }
        let token = if let Some(rest) = token.strip_prefix("widgets/") {
            format!("crates/ui-core/src/widgets/{rest}")
        } else if let Some(rest) = token.strip_prefix("catalog/") {
            format!("apps/demo/src/catalog/{rest}")
        } else {
            token.to_owned()
        };
        let token = token.trim_start_matches("./").to_owned();
        let looks_like_path = token.starts_with("crates/")
            || token.starts_with("apps/")
            || token.starts_with("docs/")
            || token.starts_with("scripts/");
        if looks_like_path && !token.contains('*') {
            paths.extend(expand(&token));
        }
    }
    paths
}

/// The `cargo test -p <crate> --test <name>` targets named in docs/feature-map.md.
fn feature_map_test_targets(map: &str) -> Vec<(String, String)> {
    let mut targets = Vec::new();
    for command in map.split('`').filter(|t| t.starts_with("cargo test -p ")) {
        let words: Vec<_> = command.split_whitespace().collect();
        let krate = words[3];
        for pair in words.windows(2) {
            if pair[0] == "--test" {
                targets.push((krate.to_owned(), pair[1].to_owned()));
            }
        }
    }
    targets
}

fn crate_dir(krate: &str) -> PathBuf {
    match krate.strip_prefix("noa-gpui-") {
        Some(name) => root().join("crates").join(format!("ui-{name}")),
        None => root().join("apps").join(krate),
    }
}

/// docs/feature-map.md names only files and test targets that exist.
#[test]
fn the_feature_map_names_paths_and_tests_that_exist() {
    let map = fs::read_to_string(root().join("docs/feature-map.md")).unwrap();
    let paths = feature_map_paths(&map);
    assert!(paths.len() > 50, "found only {paths:?}");
    let missing: Vec<_> = paths.iter().filter(|p| !root().join(p).exists()).collect();
    assert!(
        missing.is_empty(),
        "docs/feature-map.md names paths that do not exist: {missing:?}"
    );
    let targets = feature_map_test_targets(&map);
    assert!(!targets.is_empty());
    let missing: Vec<_> = targets
        .iter()
        .filter(|(krate, test)| {
            !crate_dir(krate)
                .join("tests")
                .join(format!("{test}.rs"))
                .exists()
        })
        .collect();
    assert!(
        missing.is_empty(),
        "docs/feature-map.md runs test targets that do not exist: {missing:?}"
    );
}

/// The `cargo bench -p <crate> --bench <name>` targets named in docs/feature-map.md.
fn feature_map_bench_targets(map: &str) -> Vec<(String, String)> {
    let mut targets = Vec::new();
    for command in map.split('`').filter(|t| t.starts_with("cargo bench -p ")) {
        let words: Vec<_> = command.split_whitespace().collect();
        if words.len() < 4 {
            continue;
        }
        let krate = words[3];
        for pair in words.windows(2) {
            if pair[0] == "--bench" {
                targets.push((krate.to_owned(), pair[1].to_owned()));
            }
        }
    }
    targets
}

/// Every integration test and benchmark in `crates/` is listed in docs/feature-map.md,
/// and every `--bench` target named there exists.
#[test]
fn every_integration_test_and_bench_is_in_the_feature_map() {
    let map = fs::read_to_string(root().join("docs/feature-map.md")).unwrap();
    let listed: BTreeSet<String> = feature_map_paths(&map).into_iter().collect();
    let missing_paths: Vec<_> = files("crates", &["rs"])
        .into_iter()
        .map(|(name, _)| name)
        .filter(|name| name.contains("/tests/") || name.contains("/benches/"))
        .filter(|name| !listed.contains(name))
        .collect();
    assert!(
        missing_paths.is_empty(),
        "integration tests or benches missing from docs/feature-map.md: {missing_paths:?}"
    );
    let bench_targets = feature_map_bench_targets(&map);
    assert!(!bench_targets.is_empty());
    let missing_benches: Vec<_> = bench_targets
        .iter()
        .filter(|(krate, bench)| {
            !crate_dir(krate)
                .join("benches")
                .join(format!("{bench}.rs"))
                .exists()
        })
        .collect();
    assert!(
        missing_benches.is_empty(),
        "docs/feature-map.md runs bench targets that do not exist: {missing_benches:?}"
    );
}

fn heading_slug(heading: &str) -> String {
    let mut slug = String::new();
    let mut prev_dash = false;
    for ch in heading.trim().chars() {
        let ch = ch.to_ascii_lowercase();
        if ch.is_ascii_alphanumeric() || ch == '_' {
            slug.push(ch);
            prev_dash = false;
        } else if (ch == '-' || ch.is_whitespace()) && !slug.is_empty() && !prev_dash {
            slug.push('-');
            prev_dash = true;
        }
    }
    slug.trim_end_matches('-').to_owned()
}

fn markdown_headings(md: &str) -> BTreeSet<String> {
    let mut slugs = BTreeSet::new();
    let mut in_fence = false;
    for line in md.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && trimmed.starts_with('#') {
            let text = trimmed.trim_start_matches('#');
            if text.starts_with(' ') {
                slugs.insert(heading_slug(text));
            }
        }
    }
    slugs
}

fn relative_markdown_links(md: &str) -> Vec<String> {
    let mut links = Vec::new();
    let mut in_fence = false;
    for line in md.lines() {
        if line.trim_start().starts_with("```") {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let mut rest = line;
        while let Some(open) = rest.find("](") {
            let after = &rest[open + 2..];
            let Some(close) = after.find(')') else {
                break;
            };
            let target = after[..close].trim();
            if !target.is_empty()
                && !target.starts_with("http://")
                && !target.starts_with("https://")
                && !target.starts_with("mailto:")
            {
                links.push(target.to_owned());
            }
            rest = &after[close + 1..];
        }
    }
    links
}

fn broken_links_in_doc(doc_rel: &str, text: &str, base_dir: &Path) -> Vec<String> {
    let mut broken = Vec::new();
    let doc_dir = base_dir
        .join(doc_rel)
        .parent()
        .unwrap_or(base_dir)
        .to_path_buf();
    for link in relative_markdown_links(text) {
        let (path_part, anchor) = match link.split_once('#') {
            Some((p, a)) => (p, Some(a)),
            None => (link.as_str(), None),
        };
        let target_path = if path_part.is_empty() {
            base_dir.join(doc_rel)
        } else {
            doc_dir.join(path_part)
        };
        if !target_path.exists() {
            broken.push(format!("{doc_rel}: missing link target `{link}`"));
            continue;
        }
        if let Some(anchor) = anchor
            && let Ok(target_md) = fs::read_to_string(&target_path)
            && !markdown_headings(&target_md).contains(anchor)
        {
            broken.push(format!("{doc_rel}: missing anchor `#{anchor}` in `{link}`"));
        }
    }
    broken
}

/// Relative links and `#anchor` references in repository docs resolve to existing files
/// and headings, and `docs/architecture.md` keeps `#phase-4-measurements` for `site/index.html`.
#[test]
fn docs_markdown_links_and_anchors_exist() {
    let base = root();
    let mut docs = vec![
        (
            "README.md".to_owned(),
            fs::read_to_string(base.join("README.md")).unwrap(),
        ),
        (
            "AGENTS.md".to_owned(),
            fs::read_to_string(base.join("AGENTS.md")).unwrap(),
        ),
    ];
    docs.extend(files("docs", &["md"]));
    let broken: Vec<_> = docs
        .iter()
        .flat_map(|(rel, text)| broken_links_in_doc(rel, text, &base))
        .collect();
    assert!(
        broken.is_empty(),
        "broken doc links:\n{}",
        broken.join("\n")
    );
    let arch = fs::read_to_string(base.join("docs/architecture.md")).unwrap();
    assert!(
        markdown_headings(&arch).contains("phase-4-measurements"),
        "docs/architecture.md must keep #phase-4-measurements (linked by site/index.html)"
    );
}

fn workspace_version(cargo_toml: &str) -> Option<String> {
    let mut in_pkg = false;
    for line in cargo_toml.lines().map(str::trim) {
        if line.starts_with('[') {
            in_pkg = line == "[workspace.package]";
            continue;
        }
        if in_pkg
            && let Some(rest) = line.strip_prefix("version")
            && let Some((_, rhs)) = rest.split_once('=')
        {
            return Some(rhs.trim().trim_matches('"').to_owned());
        }
    }
    None
}

fn readme_platform_version(readme: &str) -> Option<String> {
    for line in readme.lines().map(str::trim) {
        if line.starts_with("noa-gpui-platform")
            && let Some((_, rest)) = line.split_once("version")
            && let Some((_, rhs)) = rest.split_once('"')
            && let Some((ver, _)) = rhs.split_once('"')
        {
            return Some(ver.to_owned());
        }
    }
    None
}

/// The `noa-gpui-platform` version shown in README.md matches `[workspace.package].version`.
#[test]
fn readme_uses_current_workspace_version() {
    let cargo = fs::read_to_string(root().join("Cargo.toml")).unwrap();
    let readme = fs::read_to_string(root().join("README.md")).unwrap();
    let expected = workspace_version(&cargo).expect("workspace.package version");
    let shown = readme_platform_version(&readme).expect("README noa-gpui-platform version");
    assert_eq!(
        shown, expected,
        "README.md shows noa-gpui-platform {shown}, but Cargo.toml is {expected}"
    );
}

fn styling_theme_roles(styling_rs: &str) -> BTreeSet<String> {
    let mut roles = BTreeSet::new();
    for line in styling_rs.lines().map(str::trim) {
        if line.contains("=> Role::")
            && let Some(rest) = line.strip_prefix('"')
            && let Some((name, _)) = rest.split_once('"')
        {
            roles.insert(name.to_owned());
        }
    }
    roles
}

fn missing_theme_roles(styling_rs: &str, styling_md: &str) -> Vec<String> {
    styling_theme_roles(styling_rs)
        .into_iter()
        .filter(|role| !styling_md.contains(&format!("`{role}`")))
        .collect()
}

/// Every `theme(role)` name accepted by `crates/ui-core/src/styling.rs` is listed in `docs/styling.md`.
#[test]
fn styling_doc_lists_every_theme_role() {
    let rs = fs::read_to_string(root().join("crates/ui-core/src/styling.rs")).unwrap();
    let md = fs::read_to_string(root().join("docs/styling.md")).unwrap();
    let roles = styling_theme_roles(&rs);
    assert!(roles.len() >= 10, "found only {roles:?}");
    let missing = missing_theme_roles(&rs, &md);
    assert!(
        missing.is_empty(),
        "docs/styling.md omits theme(role) names: {missing:?}"
    );
}

// The checks above must fail on the violations they are for.

#[test]
fn the_checks_catch_what_they_are_for() {
    let source = |name: &str, text: &str| vec![(name.to_owned(), text.to_owned())];
    assert_eq!(
        lint_suppressions(&source("a.rs", "#[allow(dead_code)]\nfn f() {}\n")).len(),
        1
    );
    assert_eq!(
        lint_suppressions(&source("a.rs", "#![expect(clippy::all)]\n")).len(),
        1
    );
    assert!(lint_suppressions(&source("a.rs", "// #[allow(x)] in a comment\n")).is_empty());
    assert_eq!(
        beyond_webgl2(&source(
            "s.wgsl",
            "@group(0) @binding(0) var<storage, read> a: array<f32>;\n"
        ))
        .len(),
        1
    );
    assert_eq!(
        beyond_webgl2(&source(
            "s.wgsl",
            "@compute @workgroup_size(64)\nfn main() {}\n"
        ))
        .len(),
        1
    );
    assert_eq!(
        captures_without_capture_lost(&source(
            "crates/ui-core/src/widgets/new.rs",
            "fn event() { cx.capture_pointer(); }"
        )),
        ["crates/ui-core/src/widgets/new.rs"]
    );
    assert!(
        captures_without_capture_lost(&source(
            "crates/ui-core/src/widgets/new.rs",
            "fn event() { cx.capture_pointer(); } Event::CaptureLost => {}"
        ))
        .is_empty()
    );
    assert_eq!(
        run_records(&[
            "audit/run/transcript.jsonl".to_owned(),
            "audit/run/submission.diff".to_owned(),
            "crates/ui-core/src/tree.rs".to_owned(),
            "docs/catalog.md".to_owned(),
        ]),
        ["audit/run/transcript.jsonl", "audit/run/submission.diff"]
    );
    let widgets = public_widgets(&source(
        "w.rs",
        "pub struct Knob {}\nimpl Widget for Knob {}\nstruct Inner;\nimpl Widget for Inner {}\npub struct Data;\n",
    ));
    assert_eq!(widgets.into_iter().collect::<Vec<_>>(), ["Knob"]);
    assert!(mentions(&source("t.rs", "let k = Knob::new();"), "Knob"));
    assert!(!mentions(
        &source("t.rs", "let k = KnobGroup::new();"),
        "Knob"
    ));
    assert_eq!(
        feature_map_paths("| `widgets/{a,b}.rs`, `catalog/c.rs` | `cargo test -p x` |"),
        [
            "crates/ui-core/src/widgets/a.rs",
            "crates/ui-core/src/widgets/b.rs",
            "apps/demo/src/catalog/c.rs"
        ]
    );
    assert_eq!(
        feature_map_test_targets("`cargo test -p noa-gpui-core --test layout --test containers`"),
        [
            ("noa-gpui-core".to_owned(), "layout".to_owned()),
            ("noa-gpui-core".to_owned(), "containers".to_owned())
        ]
    );
    assert_eq!(
        feature_map_bench_targets("`cargo bench -p noa-gpui-core --bench text_view`"),
        [("noa-gpui-core".to_owned(), "text_view".to_owned())]
    );
    assert_eq!(
        broken_links_in_doc(
            "README.md",
            "See [missing](docs/does-not-exist.md) and [bad](docs/styling.md#no-such-heading).",
            &root()
        )
        .len(),
        2
    );
    assert_eq!(
        readme_platform_version(
            r#"noa-gpui-platform = { version = "0.1", features = ["native"] }"#
        ),
        Some("0.1".to_owned())
    );
    assert_eq!(
        missing_theme_roles(
            "\"accent\" => Role::Accent,\n\"muted\" => Role::Muted,\n",
            "Use `accent`."
        ),
        ["muted"]
    );
}
