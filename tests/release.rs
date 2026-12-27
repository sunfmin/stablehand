//! Run `packaging/release.sh` with stand-ins for the build tools.
//! Every build checks the formula description from Cargo.toml and includes
//! the agent marker only when the repo holds its skill.
mod support;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Ran {
    code: i32,
    said: String,
    argv: String,
    repo: support::Scratch,
}

/// Change the build inputs in a scratch directory before running release.sh.
fn release(name: &str, args: &[&str], edit: impl FnOnce(&Path)) -> Ran {
    let repo = support::Scratch::new("release", name);
    let bin = repo.join("bin");
    for d in [
        repo.join("packaging"),
        repo.join("skills/stablehand"),
        bin.clone(),
    ] {
        std::fs::create_dir_all(d).unwrap();
    }
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for file in [
        "packaging/release.sh",
        "Cargo.toml",
        "skills/stablehand/SKILL.md",
    ] {
        std::fs::copy(here.join(file), repo.join(file)).unwrap();
    }
    edit(&repo);
    for tool in ["rustup", "cargo", "lipo", "ruby"] {
        std::os::unix::fs::symlink(here.join("tests/release/stand-in"), bin.join(tool)).unwrap();
    }
    let log = repo.join("argv.log");
    std::fs::write(&log, "").unwrap();
    let out = Command::new(repo.join("packaging/release.sh"))
        .args(args)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &*repo)
        .env("LC_ALL", "C")
        .env("FAKE_ARGV_LOG", &log)
        .output()
        .unwrap();
    let argv = std::fs::read_to_string(&log).unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    let code = out.status.code().unwrap_or(-1);
    Ran {
        code,
        said,
        argv,
        repo,
    }
}

/// Cargo.toml's [package] description in `repo` made `desc`.
fn describe(repo: &Path, desc: &str) {
    let toml = repo.join("Cargo.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    let line = text
        .lines()
        .find(|l| l.starts_with("description = "))
        .unwrap();
    let text = text.replace(line, &format!("description = \"{desc}\""));
    std::fs::write(toml, text).unwrap();
}

#[test]
fn the_formula_takes_its_desc_from_cargo_toml_and_says_it_is_an_agent_tool() {
    let ran = release("formula", &["build", "v1.2.3", "out"], |_| {});
    assert_eq!(ran.code, 0, "{}", ran.said);
    let builds: Vec<_> = ran
        .argv
        .lines()
        .filter(|s| s.starts_with("cargo build "))
        .collect();
    assert_eq!(
        builds,
        [
            "cargo build --release --locked --quiet -p stablehand --target aarch64-apple-darwin",
            "cargo build --release --locked --quiet -p stablehand --target x86_64-apple-darwin",
        ]
    );
    let formula = std::fs::read_to_string(ran.repo.join("out/stablehand.rb")).unwrap();
    let desc = "Logs agent engine accounts in, tracks their usage and picks the next one to use";
    assert!(
        formula.contains(&format!("\n  desc \"{desc}\"\n")),
        "{formula}"
    );
    assert_eq!(formula.matches("# audience: agent").count(), 1, "{formula}");
    assert!(
        formula.starts_with(
            "class Stablehand < Formula\n  # audience: agent\n  # agent-when: Use when "
        ),
        "{formula}"
    );
}

#[test]
fn a_repo_without_its_skill_gives_a_formula_with_no_agent_marker() {
    let ran = release("no-skill", &["build", "v1.2.3", "out"], |repo| {
        std::fs::remove_dir_all(repo.join("skills")).unwrap();
    });
    assert_eq!(ran.code, 0, "{}", ran.said);
    let formula = std::fs::read_to_string(ran.repo.join("out/stablehand.rb")).unwrap();
    assert!(!formula.contains("# audience"), "{formula}");
    assert!(!formula.contains("# agent-when"), "{formula}");
}

#[test]
fn the_dry_run_refuses_a_desc_that_breaks_a_rule_naming_it() {
    let long = "x".repeat(81);
    for (desc, why) in [
        (
            "The x binary: parses a command",
            "says 'binary' or 'parses a command'",
        ),
        ("", "is empty"),
        (long.as_str(), "is longer than 80 characters"),
        ("stablehand logs accounts in", "starts with the tool's name"),
        ("Logs accounts in.", "ends with a period"),
    ] {
        let ran = release("bad-desc", &["dry"], |repo| describe(repo, desc));
        assert_eq!(ran.code, 1, "{desc}: {}", ran.said);
        assert!(ran.said.contains(why), "{desc}: {}", ran.said);
        assert!(!ran.argv.contains("cargo build"), "{desc}: {}", ran.argv);
    }
}

#[test]
fn a_skill_whose_description_is_not_use_when_is_refused() {
    let ran = release("skill-when", &["dry"], |repo| {
        let skill = repo.join("skills/stablehand/SKILL.md");
        let text = std::fs::read_to_string(&skill).unwrap();
        std::fs::write(
            &skill,
            text.replacen("description: Use when", "description: For", 1),
        )
        .unwrap();
    });
    assert_eq!(ran.code, 1, "{}", ran.said);
    assert!(
        ran.said.contains("does not begin with 'Use when'"),
        "{}",
        ran.said
    );
}

#[test]
fn a_skill_description_may_hold_at_most_150_characters() {
    for n in [150, 151] {
        let when = format!("Use when {}", "界".repeat(n - "Use when ".len()));
        let ran = release("skill-length", &["build", "v1.2.3", "out"], |repo| {
            let skill = repo.join("skills/stablehand/SKILL.md");
            std::fs::write(skill, format!("---\ndescription: {when}\n---\n")).unwrap();
        });
        if n == 150 {
            assert_eq!(ran.code, 0, "{}", ran.said);
            let formula = std::fs::read_to_string(ran.repo.join("out/stablehand.rb")).unwrap();
            assert!(formula.contains(&format!("# agent-when: {when}\n")));
        } else {
            assert_eq!(ran.code, 1, "{}", ran.said);
            assert!(
                ran.said.contains("longer than 150 characters"),
                "{}",
                ran.said
            );
            assert!(!ran.argv.contains("cargo build"), "{}", ran.argv);
        }
    }
}
