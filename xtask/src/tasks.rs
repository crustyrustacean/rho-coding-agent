//! Individual task implementations.

use std::fs;
use std::process::Command;

use anyhow::{Context, Result, bail};

/// Workspace root directory.
fn workspace_root() -> &'static str {
    // At compile time, CARGO_MANIFEST_DIR is `<root>/xtask`.
    // Strip the suffix to get the workspace root.
    const MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");
    &MANIFEST_DIR[..MANIFEST_DIR.len() - "/xtask".len()]
}

/// Spawn a command, inheriting stdout/stderr, and return an error on non-zero exit.
fn spawn(label: &str, cmd: &str, args: &[&str]) -> Result<()> {
    let status = Command::new(cmd)
        .args(args)
        .current_dir(workspace_root())
        .status()
        .with_context(|| format!("{label}: failed to spawn `{cmd}`"))?;

    if status.success() {
        Ok(())
    } else {
        bail!("{label}: `{cmd}` exited with {status}")
    }
}

/// Run a git command and capture its trimmed stdout, returning `None` on any
/// failure (non-zero exit, missing git, or non-UTF8 output).
fn git_stdout(args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .args(args)
        .current_dir(workspace_root())
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    String::from_utf8(output.stdout)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
}

/// The latest tag reachable from `HEAD` (e.g. `v0.90.7`), or `None` if there
/// are no tags yet.
fn latest_tag() -> Option<String> {
    git_stdout(&["describe", "--tags", "--abbrev=0"])
}

/// Number of commits on `HEAD` since the given tag, or `None` if the tag is
/// unknown or git fails to count.
fn commits_since(tag: &str) -> Option<usize> {
    let range = format!("{tag}..HEAD");
    git_stdout(&["rev-list", "--count", &range])?.parse().ok()
}

/// Read the current workspace version from Cargo.toml.
///
/// Scans for the `version` line under `[workspace.package]` instead of
/// parsing the whole document. This is robust to `toml` crate API churn
/// (a 1.0 bump broke the previous `parse::<toml::Value>()` call) and is all
/// that's needed for this one well-defined field.
fn read_workspace_version() -> Result<String> {
    let root = workspace_root();
    let cargo_toml_path = format!("{root}/Cargo.toml");
    let contents = fs::read_to_string(&cargo_toml_path)
        .with_context(|| format!("failed to read {cargo_toml_path}"))?;
    let mut in_workspace_package = false;
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_workspace_package = trimmed == "[workspace.package]";
            continue;
        }
        if in_workspace_package
            && trimmed.starts_with("version")
            && let Some((_, value)) = trimmed.split_once('=')
        {
            return Ok(value.trim().trim_matches('"').to_owned());
        }
    }
    bail!("could not find workspace.package.version in {cargo_toml_path}");
}

/// Write the workspace version in Cargo.toml, replacing only the version value.
fn write_workspace_version(new_version: &str) -> Result<()> {
    let root = workspace_root();
    let cargo_toml_path = format!("{root}/Cargo.toml");
    let contents = fs::read_to_string(&cargo_toml_path)
        .with_context(|| format!("failed to read {cargo_toml_path}"))?;

    // Find the [workspace.package] version line and replace it.
    let mut found = false;
    let mut in_workspace_package = false;
    let new_contents: String = contents
        .lines()
        .map(|line| {
            let trimmed = line.trim();
            if trimmed == "[workspace.package]" {
                in_workspace_package = true;
                return line.to_owned();
            }
            // Another section header ends the workspace.package scope.
            if trimmed.starts_with('[') {
                in_workspace_package = false;
            }
            if in_workspace_package
                && trimmed.starts_with("version")
                && let Some(eq_pos) = trimmed.find('=')
            {
                let key = &trimmed[..=eq_pos];
                found = true;
                return format!("{key} \"{new_version}\"");
            }
            line.to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n");

    if !found {
        bail!("could not find version = \"...\" under [workspace.package] in Cargo.toml");
    }

    // Preserve trailing newline.
    let new_contents = if contents.ends_with('\n') {
        new_contents
    } else {
        new_contents + "\n"
    };

    fs::write(&cargo_toml_path, new_contents)
        .with_context(|| format!("failed to write {cargo_toml_path}"))?;
    Ok(())
}

/// Resolve a version specifier against the current workspace version.
///
/// Accepts:
///   - An explicit semver like "0.48.0"
///   - "major", "minor", or "patch" to bump the current version
fn resolve_version(spec: &str, current: &str) -> Result<String> {
    // If it parses as semver, use it directly.
    if spec.parse::<semver::Version>().is_ok() {
        return Ok(spec.to_owned());
    }

    let mut v: semver::Version = current
        .parse()
        .with_context(|| format!("current version {current:?} is not valid semver"))?;

    match spec {
        "major" => {
            v.major += 1;
            v.minor = 0;
            v.patch = 0;
        }
        "minor" => {
            v.minor += 1;
            v.patch = 0;
        }
        "patch" => {
            v.patch += 1;
        }
        other => bail!(
            "invalid version specifier {other:?}. \
             Use a semver string (e.g. \"0.48.0\") or \"major\"/\"minor\"/\"patch\"."
        ),
    }

    Ok(v.to_string())
}

/// `cargo xtask fmt` — check formatting without modifying files.
pub fn fmt() -> Result<()> {
    spawn("fmt", "cargo", &["fmt", "--all", "--", "--check"])
}

/// `cargo xtask fmt-fix` — apply formatting in place.
pub fn fmt_fix() -> Result<()> {
    spawn("fmt-fix", "cargo", &["fmt", "--all"])
}

/// `cargo xtask lint` — run Clippy on all targets.
pub fn lint() -> Result<()> {
    spawn(
        "lint",
        "cargo",
        &[
            "clippy",
            "--workspace",
            "--exclude",
            "xtask",
            "--all-targets",
            "--",
            "-D",
            "warnings",
        ],
    )
}

/// `cargo xtask build [--release]` — build all workspace crates.
pub fn build(release: bool) -> Result<()> {
    // --exclude xtask: xtask can't rebuild its own running binary on Windows
    // (the OS holds an exclusive lock on the executing .exe).
    let mut args = vec!["build", "--workspace", "--exclude", "xtask"];
    if release {
        args.push("--release");
    }
    spawn("build", "cargo", &args)
}

/// `cargo xtask test [--release] [-- <args>...]` — run all tests via nextest.
///
/// Falls back to `cargo test` if `cargo-nextest` is not installed.
pub fn test(release: bool, extra_args: &[String]) -> Result<()> {
    let use_nextest = which::which("cargo-nextest").is_ok();

    if use_nextest {
        let mut args: Vec<&str> = vec!["nextest", "run", "--workspace", "--exclude", "xtask"];
        if release {
            args.push("--release");
        }
        if !extra_args.is_empty() {
            args.extend(extra_args.iter().map(String::as_str));
        }
        spawn("test", "cargo", &args)
    } else {
        eprintln!("note: cargo-nextest not found, falling back to cargo test");
        // `rho-ext` is excluded from the workspace run and tested separately,
        // single-threaded: it embeds V8 and its tests create one isolate per
        // test, so running them concurrently in a single process aborts the
        // binary under load. `nextest` (above) gives this for free via
        // process-per-test; the plain-`cargo test` path has to ask for it.
        // See issue #83.
        let mut args: Vec<&str> = vec![
            "test",
            "--workspace",
            "--exclude",
            "xtask",
            "--exclude",
            "rho-ext",
        ];
        if release {
            args.push("--release");
        }
        if !extra_args.is_empty() {
            args.push("--");
            args.extend(extra_args.iter().map(String::as_str));
        }
        spawn("test", "cargo", &args)
    }
}

/// `cargo xtask audit` — audit `Cargo.lock` against the `RustSec` advisory database.
///
/// Mirrors the scheduled GitHub Actions audit workflow so the exact same
/// check runs locally as part of `cargo xtask ci`. Skipped (with a loud note,
/// not an error) when `cargo-audit` is not installed — same fallback policy
/// as `cargo-nextest` in [`test`].
pub fn audit() -> Result<()> {
    if which::which("cargo-audit").is_err() {
        eprintln!(
            "note: cargo-audit not found; skipping dependency audit. \
             Install with: cargo install cargo-audit --locked"
        );
        return Ok(());
    }
    spawn("audit", "cargo", &["audit"])
}

/// `cargo xtask run [-- <args>...]` — run the main binary.
pub fn run(extra_args: &[String]) -> Result<()> {
    let mut args: Vec<&str> = vec!["run", "-p", "rho"];
    if !extra_args.is_empty() {
        args.push("--");
        args.extend(extra_args.iter().map(String::as_str));
    }
    spawn("run", "cargo", &args)
}

/// `cargo xtask clean` — remove build artifacts.
pub fn clean() -> Result<()> {
    spawn("clean", "cargo", &["clean"])
}

/// `cargo xtask ci` — the full CI pipeline (fmt, lint, audit, build, test).
pub fn ci() -> Result<()> {
    fmt().context("fmt")?;
    // The workspace test run excludes this running task binary on Windows.
    spawn("catalog tests", "cargo", &["test", "-p", "xtask"])?;
    lint().context("lint")?;
    audit().context("audit")?;
    build(false).context("build")?;
    test(false, &[]).context("test")?;
    Ok(())
}

/// `cargo xtask changelog` — prepend a changelog entry for the current version.
///
/// Reads the version from workspace Cargo.toml, uses `git cliff --prepend`
/// so existing entries are never destroyed.
pub fn changelog() -> Result<()> {
    let version = read_workspace_version()?;
    let tag = format!("v{version}");
    println!("📝 Generating changelog entry for {tag}…");
    spawn(
        "changelog",
        "git",
        &[
            "cliff",
            "--unreleased",
            "--tag",
            &tag,
            "--prepend",
            "CHANGELOG.md",
        ],
    )?;
    println!("✅ CHANGELOG.md updated (existing entries preserved).");
    Ok(())
}

/// `cargo xtask release <version>` — prepare a release.
///
/// Refuses to run if there are no commits since the last tag (that would
/// produce an empty release — the failure mode behind the empty 0.90.6 and
/// 0.90.7 releases). Pass `--allow-empty` to override.
///
/// 1. Run CI (unless --skip-ci).
/// 2. Bump version in workspace Cargo.toml.
/// 3. Generate changelog entry via git-cliff --prepend.
/// 4. Commit with `chore(release): prepare <version>`.
/// 5. Create a `v<version>` git tag on the release commit.
pub fn release(version_spec: &str, skip_ci: bool, allow_empty: bool) -> Result<()> {
    let current_version = read_workspace_version()?;
    let new_version = resolve_version(version_spec, &current_version)?;
    let tag = format!("v{new_version}");

    println!("🚀 Preparing release {tag} (was v{current_version})");

    // Step 0: Guard against spurious empty releases.
    //
    // If nothing has changed since the last tag, releasing would write an
    // empty changelog section and a version bump with no content behind it.
    // Bail early unless `--allow-empty` makes the intent explicit.
    if let Some(prev) = latest_tag() {
        match commits_since(&prev) {
            Some(0) if !allow_empty => {
                bail!(
                    "no commits since {prev}; nothing to release.\n\
                     Commit your work first, or pass --allow-empty to release anyway."
                );
            }
            Some(n) => println!("📦 {n} commit(s) since {prev}."),
            None => println!("⚠️  Could not count commits since {prev}; continuing."),
        }
    } else {
        println!("ℹ️  No previous tag found; treating this as the first release.");
    }

    // Step 1: CI.
    if skip_ci {
        println!("⏩ Skipping CI (--skip-ci).");
    } else {
        println!("🔍 Running CI pipeline…");
        ci().context("CI")?;
    }

    // Step 2: Bump version.
    println!("📦 Bumping version to {new_version}…");
    write_workspace_version(&new_version)?;

    // Refresh Cargo.lock so the workspace crates' versions stay consistent
    // with the bumped Cargo.toml. `--offline` keeps it to the local cache so
    // the release commit only reflects the version bump, not unrelated bumps.
    println!("🔒 Refreshing Cargo.lock…");
    spawn("lock", "cargo", &["update", "--workspace", "--offline"])?;

    // Step 3: Changelog.
    println!("📝 Generating changelog…");
    spawn(
        "changelog",
        "git",
        &[
            "cliff",
            "--unreleased",
            "--tag",
            &tag,
            "--prepend",
            "CHANGELOG.md",
        ],
    )?;

    // Step 4: Commit.
    println!("💾 Committing…");
    spawn("commit", "git", &["add", "-A"])?;
    spawn(
        "commit",
        "git",
        &[
            "commit",
            "-m",
            &format!("chore(release): prepare {new_version}"),
        ],
    )?;

    // Step 5: Tag the release commit.
    println!("🏷️  Creating tag {tag}…");
    spawn("tag", "git", &["tag", &tag])?;

    println!();
    println!("✅ Release {tag} prepared!");
    println!();
    println!("Next steps:");
    println!("  git push origin trunk --tags");
    Ok(())
}

/// `cargo xtask status` — show a workspace summary.
pub fn status() -> Result<()> {
    let root = workspace_root();
    println!("📦 Workspace: {root}");

    let output = Command::new("cargo")
        .args(["--version"])
        .current_dir(root)
        .output()
        .context("status: failed to run cargo --version")?;
    println!("⚙️  {}", String::from_utf8_lossy(&output.stdout).trim());

    let output = Command::new("git")
        .args(["branch", "--show-current"])
        .current_dir(root)
        .output()
        .context("status: failed to run git branch")?;
    println!(
        "🌿 branch: {}",
        String::from_utf8_lossy(&output.stdout).trim()
    );

    let output = Command::new("git")
        .args(["log", "--oneline", "-5"])
        .current_dir(root)
        .output()
        .context("status: failed to run git log")?;
    println!("📜 recent commits:");
    for line in String::from_utf8_lossy(&output.stdout).lines() {
        println!("   {line}");
    }

    let output = Command::new("git")
        .args(["status", "--short"])
        .current_dir(root)
        .output()
        .context("status: failed to run git status")?;
    let status = String::from_utf8_lossy(&output.stdout);
    if status.is_empty() {
        println!("✅ working tree clean");
    } else {
        println!("⚠️  uncommitted changes:");
        for line in status.lines() {
            println!("   {line}");
        }
    }

    Ok(())
}

#[path = "catalog.rs"]
mod catalog;
pub use catalog::generate_models;

/// `cargo xtask schema` -- generate the `OpenRPC` 1.3.1 schema.
///
/// Runs the generator binary inside the workspace (feature-gated on the
/// rho-protocol `schema` feature) that emits the `OpenRPC` document from the
/// same wire structs the dispatch layer uses, then injects the workspace
/// version and writes `docs/rpc-schema/openrpc.json`. The schema cannot
/// drift from the code because it is generated from it.
pub fn schema() -> Result<()> {
    let root = workspace_root();
    let version = read_workspace_version()?;

    // Running via `cargo run` keeps xtask free of any rho-protocol
    // dependency and of schemars entirely.
    let status = std::process::Command::new("cargo")
        .args([
            "run",
            "-p",
            "rho-schema-gen",
            "--features",
            "rho-protocol/schema",
        ])
        .current_dir(root)
        .status()
        .context("schema: failed to spawn cargo run")?;
    if !status.success() {
        anyhow::bail!("schema: failed: rho-schema-gen exited with {status}");
    }

    let schema_path = std::path::PathBuf::from(&root).join("docs/rpc-schema/openrpc.json");
    let content =
        std::fs::read_to_string(&schema_path).context("schema: failed to read openrpc.json")?;
    let mut spec: serde_json::Value =
        serde_json::from_str(&content).context("schema: failed to parse openrpc.json")?;

    spec["info"]["version"] = serde_json::json!(version);

    let output = serde_json::to_string_pretty(&spec)?;
    std::fs::write(&schema_path, output.as_bytes())
        .context("schema: failed to write openrpc.json")?;

    println!("📝 docs/rpc-schema/openrpc.json generated (version: {version})");
    Ok(())
}
