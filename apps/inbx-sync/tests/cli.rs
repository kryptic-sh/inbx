//! The completion and man page flags, run through the built binary.

use std::path::Path;
use std::process::{
    Command,
    Output,
};

/// Runs `inbx-sync` with its home and XDG directories inside `home`, so what it
/// creates shows up there. Windows resolves its directories without them.
fn inbx_sync(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_inbx-sync"))
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .current_dir(home)
        .output()
        .unwrap()
}

fn stdout_of(out: Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "stderr: {stderr}");
    assert_eq!(stderr, "");
    String::from_utf8(out.stdout).unwrap()
}

#[test]
fn doc_flags_succeed_and_create_nothing_at_home() {
    let home = tempfile::tempdir().unwrap();
    let pages = tempfile::tempdir().unwrap();
    for shell in ["bash", "zsh", "fish", "powershell", "elvish"] {
        let script = stdout_of(inbx_sync(home.path(), &["--completions", shell]));
        assert!(script.contains("man-dir"), "{shell}: {script:?}");
        if shell == "powershell" {
            assert!(script.contains("Register-ArgumentCompleter"), "{script}");
        }
    }
    let page = stdout_of(inbx_sync(home.path(), &["--man"]));
    assert!(page.contains(".TH inbx-sync 1"), "{page}");

    // One page and no other: inbx's own tests leave this name to this binary.
    let dir = pages.path().to_str().unwrap();
    assert_eq!(stdout_of(inbx_sync(home.path(), &["--man-dir", dir])), "");
    let written: Vec<_> = std::fs::read_dir(pages.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(written, ["inbx-sync.1"]);
    let root = std::fs::read_to_string(pages.path().join("inbx-sync.1")).unwrap();
    assert_eq!(root, page);

    let created: Vec<_> = std::fs::read_dir(home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(created.is_empty(), "created {created:?}");
}

#[test]
fn man_dir_reports_a_missing_directory() {
    let home = tempfile::tempdir().unwrap();
    let out = inbx_sync(home.path(), &["--man-dir", "missing"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("failed to write man pages to missing"),
        "got {stderr:?}"
    );
}

#[test]
fn doc_flags_refuse_other_arguments() {
    let home = tempfile::tempdir().unwrap();
    for args in [
        &["--man", "--bodies"][..],
        &["--man", "--account", "a"],
        &["--man", "--man-dir", "d"],
        &["--man-dir", "d", "--completions", "bash"],
        &["--completions", "bash", "--notify"],
    ] {
        let out = inbx_sync(home.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(out.stdout.is_empty(), "{args:?}");
    }
}
