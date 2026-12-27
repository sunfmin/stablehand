//! `packaging/release.sh`, run from a copy of the repo's packaging/,
//! Cargo.toml and skills/ against tests/release/stand-in for gh, git and the
//! build's programs. `prepare` builds without tagging. `publish` takes only
//! the prepared commit and retries failed polls and runs that lacked a runner.
//! A successful workflow keeps its tag even if local archive checks fail.
//! Every build checks the formula description from Cargo.toml and includes
//! the agent marker only when the repo holds its skill.
mod support;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What a run of release.sh left: its exit code, what it printed (stdout, then
/// stderr), the argv each stand-in was run with, whether origin holds the tag,
/// and the copy of the repo.
struct Ran {
    code: i32,
    said: String,
    argv: String,
    tag_left: bool,
    repo: PathBuf,
    root: support::Scratch,
}

/// `release.sh <args>` in a copy of the repo named `name`, whose `gh run view`
/// answers `views` in turn, with `env`; `edit` changes the copy first.
fn release(
    name: &str,
    args: &[&str],
    views: &[&str],
    env: &[(&str, &str)],
    edit: impl FnOnce(&Path),
) -> Ran {
    let root = support::Scratch::new("release", name);
    let (repo, bin, state) = (root.join("repo"), root.join("bin"), root.join("state"));
    for d in [
        repo.join("packaging"),
        repo.join("skills/stablehand"),
        bin.clone(),
        state.clone(),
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
    for tool in [
        "gh", "git", "rustup", "cargo", "lipo", "ruby", "sleep", "date", "curl", "codesign",
    ] {
        std::os::unix::fs::symlink(here.join("tests/release/stand-in"), bin.join(tool)).unwrap();
    }
    github(&state, views);
    run(root, args, env)
}

/// The stand-ins' `state` made afresh: no tag, no run, the clock at 1000, and
/// `gh run view` answering `views` in turn.
fn github(state: &Path, views: &[&str]) {
    std::fs::remove_dir_all(state).unwrap();
    std::fs::create_dir(state).unwrap();
    let lines: String = views.iter().map(|v| format!("{v}\n")).collect();
    std::fs::write(state.join("views"), lines).unwrap();
    std::fs::write(state.join("clock"), "1000\n").unwrap();
}

/// `release.sh <args>` in the copy of the repo under `root`, in a process group
/// of its own, which a stand-in's TERM is sent to.
fn run(root: support::Scratch, args: &[&str], env: &[(&str, &str)]) -> Ran {
    let (repo, bin, state) = (root.join("repo"), root.join("bin"), root.join("state"));
    let log = root.join("argv.log");
    std::fs::write(&log, "").unwrap();
    let out = Command::new(repo.join("packaging/release.sh"))
        .args(args)
        .process_group(0)
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("HOME", &*root)
        .env("FAKE_STATE", &state)
        .env("FAKE_ARGV_LOG", &log)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    let argv = std::fs::read_to_string(&log).unwrap();
    let said = String::from_utf8([out.stdout, out.stderr].concat()).unwrap();
    let code = out.status.code().unwrap_or(-1);
    Ran {
        code,
        said,
        argv,
        tag_left: state.join("tag").exists(),
        repo,
        root,
    }
}

/// A cut of v1.2.3 whose `gh run view` answers `views` in turn, with `env`:
/// its exit code, what it printed (stdout, then stderr), the argv each
/// stand-in was run with and whether the tag remains on origin.
fn cut(name: &str, views: &[&str], env: &[(&str, &str)]) -> (i32, String, String, bool) {
    let ran = release(name, &["cut", "v1.2.3"], views, env, |_| {});
    (ran.code, ran.said, ran.argv, ran.tag_left)
}

/// v1.2.3 prepared once in a copy of the repo named `name`, for `publish`.
fn prepared(name: &str) -> support::Scratch {
    let ran = release(name, &["prepare", "v1.2.3"], &[], &[], |_| {});
    assert_eq!(ran.code, 0, "{}", ran.said);
    ran.root
}

/// A failed publish against a fresh GitHub must remove the tag it pushed.
/// Return `root` for the next attempt.
fn publish(
    root: support::Scratch,
    views: &[&str],
    env: &[(&str, &str)],
) -> (support::Scratch, i32, String, String) {
    github(&root.join("state"), views);
    let ran = run(root, &["publish", "v1.2.3"], env);
    assert!(!ran.tag_left, "the tag is left on origin:\n{}", ran.argv);
    (ran.root, ran.code, ran.said, ran.argv)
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
    let ran = release("formula", &["build", "v1.2.3", "out"], &[], &[], |_| {});
    assert_eq!(ran.code, 0, "{}", ran.said);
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
    let ran = release("no-skill", &["build", "v1.2.3", "out"], &[], &[], |repo| {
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
        let ran = release("bad-desc", &["dry"], &[], &[], |repo| describe(repo, desc));
        assert_eq!(ran.code, 1, "{desc}: {}", ran.said);
        assert!(ran.said.contains(why), "{desc}: {}", ran.said);
        assert!(!ran.argv.contains("cargo build"), "{desc}: {}", ran.argv);
    }
}

#[test]
fn a_skill_whose_description_is_not_use_when_is_refused() {
    let ran = release("skill-when", &["dry"], &[], &[], |repo| {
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
        let ran = release(
            "skill-length",
            &["build", "v1.2.3", "out"],
            &[],
            &[("LC_ALL", "C")],
            |repo| {
                let skill = repo.join("skills/stablehand/SKILL.md");
                std::fs::write(skill, format!("---\ndescription: {when}\n---\n")).unwrap();
            },
        );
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

#[test]
fn a_run_view_failing_twice_with_http_500_is_polled_again_until_the_run_succeeds() {
    let (code, said, argv, left) = cut("http-500", &["500", "500", "completed success"], &[]);
    assert_eq!(code, 0, "{said}");
    assert!(left, "{argv}");
    assert!(
        said.contains("release: stablehand v1.2.3 is published"),
        "{said}"
    );
    assert_eq!(argv.matches("gh run view 42").count(), 3, "{argv}");
    assert!(!argv.contains("gh run cancel"), "{argv}");
}

/// The jobs of a run one of whose jobs waits for a runner, the other having one
/// and going on, or having failed.
const BUSY: &str = "900 null 7 1\n901 null 0 0";
const FAILED: &str = "900 failure 7 3\n901 null 0 0";

#[test]
fn a_run_going_at_the_limit_is_cancelled_before_its_tag_and_exits_75_only_for_want_of_a_runner() {
    const NONE: &str = "900 skipped null 0\n901 null 0 0";
    const GREEN: &str = "900 success 7 3\n901 null 0 0";
    let mut root = prepared("limit");
    for (name, state, jobs, exits) in [
        ("queued", "queued ", NONE, 75),
        ("in-progress", "in_progress ", NONE, 75),
        ("running", "in_progress ", "900 null 7 1", 1),
        ("one-green", "in_progress ", GREEN, 75),
        ("one-goes-on", "in_progress ", BUSY, 1),
        ("one-failed", "in_progress ", FAILED, 1),
        ("approval", "waiting ", NONE, 1),
        ("no-jobs", "queued ", "", 1),
    ] {
        let env = [("RELEASE_WAIT_LIMIT", "15"), ("FAKE_JOBS", jobs)];
        let (code, said, argv);
        (root, code, said, argv) = publish(root, &[state], &env);
        assert_eq!(code, exits, "{name}: {said}");
        let still = format!("still '{state}' after 15s");
        assert!(said.contains(&still), "{name}: {said}");
        let cancel = argv.find("gh run cancel 42 -R sunfmin/homebrew-tap");
        let untag = argv.find("git push --quiet origin :refs/tags/v1.2.3");
        assert!(cancel.is_some() && cancel < untag, "{name}: {argv}");
    }
}

#[test]
fn a_run_going_at_the_limit_after_one_that_lacked_a_runner_exits_75_unless_a_job_of_it_failed() {
    let mut root = prepared("last-run");
    for (name, last, jobs, exits) in [
        ("lost-running", "in_progress ", "900 null 7 1", 75),
        ("lost-busy", "in_progress ", BUSY, 75),
        ("lost-failed", "in_progress ", FAILED, 1),
        ("lost-approval", "waiting ", "900 null 0 0", 1),
        ("lost-unread", "in_progress ", "", 1),
        (
            "lost-stopped",
            "completed cancelled",
            "900 cancelled 0 0",
            1,
        ),
    ] {
        let env = [
            ("RELEASE_WAIT_LIMIT", "15"),
            ("FAKE_JOBS", "900 cancelled 0 0"),
            ("FAKE_LAST_JOBS", jobs),
        ];
        let (code, said, argv);
        (root, code, said, argv) = publish(root, &["completed failure", last], &env);
        assert_eq!(code, exits, "{name}: {said}");
        let lost = "; GitHub gave no runner to run 42\n";
        assert!(said.contains(lost), "{name}: {said}");
        assert!(!argv.contains("gh run cancel 42"), "{name}: {argv}");
        let cancelled = argv.contains("gh run cancel 43");
        assert_eq!(cancelled, name != "lost-stopped", "{name}: {argv}");
    }
}

#[test]
fn a_run_whose_dispatch_failed_is_cancelled_before_the_tag_is_taken_away() {
    // The first dispatch, and the one after a run never given a runner.
    for run in ["42", "43"] {
        let env = [("FAKE_UNANSWERED", run), ("FAKE_JOBS", "900 cancelled 0 0")];
        let (code, said, argv, left) = cut("unanswered", &["completed failure"], &env);
        assert_eq!(code, 1, "{run}: {said}");
        assert!(!left, "{run}: {argv}");
        assert_eq!(argv.matches("gh run cancel").count(), 1, "{run}: {argv}");
        let cancel = argv.find(&format!("gh run cancel {run} -R sunfmin/homebrew-tap"));
        let untag = argv.find("git push --quiet origin :refs/tags/v1.2.3");
        assert!(cancel.is_some() && cancel < untag, "{run}: {argv}");
    }
}

#[test]
fn a_cut_fails_unless_the_tap_published_this_version_at_its_sha256_signed() {
    for (published, why) in [
        ("old", "Formula/stablehand.rb is not stablehand 1.2.3"),
        ("other", "is not the sha256 0000 the formula names"),
        (
            "unsigned",
            "is not a universal binary signed with Developer ID",
        ),
    ] {
        let env = [("FAKE_PUBLISHED", published)];
        let (code, said, argv, left) = cut(published, &["completed success"], &env);
        assert_eq!(code, 1, "{published}: {said}");
        assert!(left, "{published}: {argv}");
        assert!(said.contains(why), "{published}: {said}");
        assert!(!said.contains("is published"), "{published}: {said}");
        assert!(!argv.contains("gh run cancel"), "{published}: {argv}");
    }
}

#[test]
fn only_a_run_github_never_gave_a_runner_is_run_again_on_the_same_tag() {
    const LOST: &str = "900 cancelled 0 0\n901 cancelled 0 0";
    const STEP: &str = "900 failure 7 3\n901 cancelled 0 0";
    // Only the macOS job, beside one that ran green and one skipped.
    const PARTLY: &str = "900 success 7 3\n901 skipped null 0\n902 cancelled 0 0";
    for (name, ended, jobs, limit, runs) in [
        ("lost", "completed failure", LOST, "2400", 2),
        ("lost-late", "completed failure", LOST, "0", 1),
        ("partly", "completed failure", PARTLY, "2400", 2),
        ("step", "completed failure", STEP, "2400", 1),
        (
            "skipped",
            "completed failure",
            "900 skipped null 0",
            "2400",
            1,
        ),
        ("stopped", "completed cancelled", LOST, "2400", 1),
        ("no-job", "completed startup_failure", "", "2400", 1),
        ("no-job-failed", "completed failure", "", "2400", 1),
    ] {
        let env = [("FAKE_JOBS", jobs), ("RELEASE_WAIT_LIMIT", limit)];
        let (code, said, argv, left) = cut(name, &[ended, "completed success"], &env);
        let exits = match name {
            "lost-late" => 75,
            _ => i32::from(runs == 1),
        };
        assert_eq!(code, exits, "{name}: {said}");
        assert_eq!(left, exits == 0, "{name}: {argv}");
        assert_eq!(
            argv.matches("gh workflow run").count(),
            runs,
            "{name}: {argv}"
        );
        assert_eq!(
            argv.matches(":refs/tags/v1.2.3").count(),
            if exits == 0 { 1 } else { 2 },
            "{name}: {argv}"
        );
        assert!(!argv.contains("gh run cancel"), "{name}: {argv}");
        for job in jobs.lines().map(|j| &j[..3]) {
            let why = format!("check-runs/{job}/annotations");
            assert!(said.contains(&why), "{name}: {said}");
        }
    }
}

#[test]
fn prepare_builds_and_tags_nothing_and_publish_takes_only_what_it_prepared() {
    let views = ["queued ", "completed success"];
    let ran = release("parts", &["prepare", "v1.2.3"], &views, &[], |_| {});
    assert_eq!(ran.code, 0, "{}", ran.said);
    assert_eq!(ran.argv.matches("cargo build").count(), 2, "{}", ran.argv);
    assert!(!ran.argv.contains("git push"), "{}", ran.argv);
    assert!(!ran.argv.contains("gh workflow run"), "{}", ran.argv);

    let mut root = ran.root;
    for (tag, head) in [("v1.2.4", "1"), ("v1.2.3", "2")] {
        let ran = run(root, &["publish", tag], &[("FAKE_HEAD", head)]);
        assert_eq!(ran.code, 1, "{tag} at {head}: {}", ran.said);
        let fix = format!("packaging/release.sh prepare {tag}");
        assert!(ran.said.contains(&fix), "{tag} at {head}: {}", ran.said);
        assert!(!ran.argv.contains("git push"), "{tag}: {}", ran.argv);
        root = ran.root;
    }

    // Its limit counts from its own start, not from prepare's.
    std::fs::write(root.join("state/clock"), "9000\n").unwrap();
    let ran = run(
        root,
        &["publish", "v1.2.3"],
        &[("RELEASE_WAIT_LIMIT", "60")],
    );
    assert_eq!(ran.code, 0, "{}", ran.said);
    assert!(
        ran.said.contains("v1.2.3 is published (15s)"),
        "{}",
        ran.said
    );
    assert!(!ran.argv.contains("cargo"), "{}", ran.argv);
    assert!(ran.tag_left, "{}", ran.argv);

    // A retry can neither replace nor remove the published tag.
    let args = ["publish", "v1.2.3"];
    let ran = run(ran.root, &args, &[("FAKE_OFFLINE", "1")]);
    assert_eq!(ran.code, 1, "{}", ran.said);
    assert!(ran.tag_left, "{}", ran.argv);
    assert!(!ran.argv.contains("git push"), "{}", ran.argv);
    assert!(!ran.argv.contains("gh workflow run"), "{}", ran.argv);

    let ran = run(ran.root, &args, &[("FAKE_UNANSWERED", "43")]);
    assert_eq!(ran.code, 1, "{}", ran.said);
    assert!(ran.argv.contains("gh run cancel 43"), "{}", ran.argv);
    assert!(ran.tag_left, "{}", ran.argv);
    assert!(!ran.argv.contains("git push"), "{}", ran.argv);
}

#[test]
fn a_cut_ended_by_term_leaves_its_run_and_tag_both_or_takes_the_tag_away() {
    // TERM comes as the stand-in called so ends, to every process of the cut.
    for (name, called, view, left) in [
        ("term-tagging", "git push --quiet origin 1", "", false),
        ("term-dispatching", "gh workflow run", "", false),
        ("term-queued", "sleep 15", "queued ", true),
        ("term-red", "sleep 5", "completed failure", false),
        ("term-green", "curl ", "completed success", true),
    ] {
        let env = [("FAKE_TERM", called)];
        let ran = release(name, &["cut", "v1.2.3"], &[view], &env, |_| {});
        assert_eq!(ran.code, 143, "{name}: {}", ran.said);
        assert_eq!(ran.tag_left, left, "{name}: {}", ran.argv);
        let says = ran.said.contains("is left to its run, with its tag");
        assert_eq!(says, left, "{name}: {}", ran.said);
        assert!(!ran.argv.contains("gh run cancel"), "{name}: {}", ran.argv);
    }
}
