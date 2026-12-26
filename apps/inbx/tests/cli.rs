//! The command line, run through the built binary.

use std::path::Path;
use std::process::{
    Command,
    Output,
};

/// Runs `inbx` with its home and XDG directories inside `home`, so what it
/// creates shows up there. Windows resolves its directories without them.
fn inbx(home: &Path, args: &[&str]) -> Output {
    command(home, args).output().unwrap()
}

fn command(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_inbx"));
    command
        .args(args)
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home.join("config"))
        .env("XDG_DATA_HOME", home.join("data"))
        .env("XDG_CACHE_HOME", home.join("cache"))
        .current_dir(home);
    command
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
        let script = stdout_of(inbx(home.path(), &["--completions", shell]));
        assert!(!script.is_empty(), "{shell}");
        if shell == "powershell" {
            assert!(script.contains("Register-ArgumentCompleter"), "{script}");
        }
    }
    let page = stdout_of(inbx(home.path(), &["--man"]));
    assert!(page.contains(".TH inbx 1"), "{page}");
    let dir = pages.path().to_str().unwrap();
    assert_eq!(stdout_of(inbx(home.path(), &["--man-dir", dir])), "");
    assert!(pages.path().join("inbx.1").is_file());

    let created: Vec<_> = std::fs::read_dir(home.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert!(created.is_empty(), "created {created:?}");
}

#[test]
fn completion_subcommand_prints_what_the_flag_prints() {
    let home = tempfile::tempdir().unwrap();
    let old = inbx(home.path(), &["completion", "fish"]);
    assert!(old.status.success());
    let new = stdout_of(inbx(home.path(), &["--completions", "fish"]));
    assert_eq!(String::from_utf8(old.stdout).unwrap(), new);
}

#[test]
fn man_dir_reports_a_missing_directory() {
    let home = tempfile::tempdir().unwrap();
    let out = inbx(home.path(), &["--man-dir", "missing"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("failed to write man pages to missing"),
        "got {stderr:?}"
    );
}

#[test]
fn doc_flags_refuse_a_subcommand() {
    let home = tempfile::tempdir().unwrap();
    let out = inbx(home.path(), &["--man", "config"]);
    assert!(!out.status.success());
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("cannot be used with a subcommand"),
        "got {stderr:?}"
    );
}

/// Only where the XDG variables keep the run inside the temporary home.
#[cfg(unix)]
#[test]
fn send_refuses_a_bad_address_instead_of_queueing_it() {
    use std::io::Write as _;
    use std::process::Stdio;

    let home = tempfile::tempdir().unwrap();
    let config = home.path().join("config/inbx");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("config.toml"),
        r#"[[accounts]]
name = "test"
email = "me@example.com"
imap_host = "imap.invalid"
smtp_host = "smtp.invalid"
username = "me@example.com"
"#,
    )
    .unwrap();

    let mut child = command(home.path(), &["send"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"From: me@example.com\r\nTo: bob@example.com, carol\r\n\r\nbody\r\n")
        .unwrap();
    let out = child.wait_with_output().unwrap();

    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "stdout: {stdout}");
    assert!(stderr.contains("carol"), "{stderr}");
    assert!(!stdout.contains("queued"), "{stdout}");
}

#[test]
fn keygen_takes_no_passphrase_on_the_command_line() {
    let home = tempfile::tempdir().unwrap();
    let out = inbx(home.path(), &["pgp", "keygen", "--passphrase", "hunter2"]);
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("unexpected argument"), "got {stderr:?}");
}

/// Only where the XDG variables keep the run inside the temporary home.
#[cfg(unix)]
#[tokio::test]
async fn a_plain_key_is_named_with_the_command_that_protects_it() {
    let home = tempfile::tempdir().unwrap();
    let keys = home.path().join("keys");
    let (_, path) = inbx_pgp::inbx_managed::keygen(&keys, "Test", "me@example.com", None)
        .await
        .unwrap();
    let before = std::fs::read(&path).unwrap();
    configure_pgp(
        home.path(),
        &format!("managed_dir = \"{}\"", keys.display()),
    );

    let out = inbx(home.path(), &["pgp", "list", "--account", "test"]);
    assert!(out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("inbx pgp protect --account test"),
        "got {stderr:?}"
    );
    // Never rewritten without being asked to.
    assert_eq!(std::fs::read(&path).unwrap(), before);
}

/// An account `test` with inbx-managed keys, configured in `home`.
#[cfg(unix)]
fn configure_pgp(home: &Path, pgp: &str) {
    let config = home.join("config/inbx");
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(
        config.join("config.toml"),
        format!(
            r#"[[accounts]]
name = "test"
email = "me@example.com"
imap_host = "imap.invalid"
smtp_host = "smtp.invalid"
username = "me@example.com"

[accounts.pgp]
key_source = "inbx-managed"
{pgp}
"#
        ),
    )
    .unwrap();
}

/// The directory keygen writes to, and the one 0.8.0 and older read.
#[cfg(unix)]
#[tokio::test]
async fn keys_are_read_from_both_key_directories() {
    let home = tempfile::tempdir().unwrap();
    configure_pgp(home.path(), "");
    let mut fingerprints = Vec::new();
    for dir in ["data/inbx/test/pgp", ".local/share/inbx/pgp"] {
        let dir = home.path().join(dir);
        let (key, _) = inbx_pgp::inbx_managed::keygen(&dir, "Test", "me@example.com", None)
            .await
            .unwrap();
        fingerprints.push(key.0);
    }

    let out = inbx(home.path(), &["pgp", "list", "--account", "test"]);
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    for fingerprint in fingerprints {
        assert!(stdout.contains(&fingerprint), "got {stdout:?}");
    }
}

/// Import a draft that says "meet at noon", encrypted to a key locked with
/// `passphrase`, and run `inbx show` on it with no terminal.
#[cfg(unix)]
async fn shown_draft(home: &Path, passphrase: Option<&str>) -> Output {
    use inbx_composer::{
        Composer,
        Identity,
    };
    use inbx_pgp::KeySource as _;

    let keys = home.join("keys");
    let (key, _) = inbx_pgp::inbx_managed::keygen(&keys, "Test", "me@example.com", passphrase)
        .await
        .unwrap();
    let source = inbx_pgp::inbx_managed::InbxManagedSource::new(keys.clone());
    let own = source.export_public(&key).await.unwrap();
    let mut composer = Composer::new_blank(Identity {
        email: "me@example.com".into(),
        name: None,
        signature: None,
    });
    composer.set_to("bob@example.com");
    composer.body.set_content("meet at noon");
    // What marks a message as a draft in an mbox.
    let mut eml = b"X-Status: T\r\n".to_vec();
    eml.extend(composer.to_encrypted_draft(&source, &own).await.unwrap());
    std::fs::write(home.join("draft.eml"), eml).unwrap();
    configure_pgp(home, &format!("managed_dir = \"{}\"", keys.display()));

    let import = [
        "import",
        "--account",
        "test",
        "--folder",
        "Drafts",
        "--input",
        "draft.eml",
        "--eml",
    ];
    let out = inbx(home, &import);
    assert!(out.status.success(), "{out:?}");
    let uid = inbx_store::LOCAL_UID_BASE.to_string();
    let out = inbx(
        home,
        &["show", "--account", "test", "--folder", "Drafts", &uid],
    );
    assert!(out.status.success(), "{out:?}");
    out
}

#[cfg(unix)]
#[tokio::test]
async fn show_opens_an_encrypted_draft() {
    let home = tempfile::tempdir().unwrap();
    let out = shown_draft(home.path(), None).await;
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("meet at noon"), "got {stdout:?}");
}

#[cfg(unix)]
#[tokio::test]
async fn show_says_why_a_draft_stays_closed_and_asks_nothing() {
    let home = tempfile::tempdir().unwrap();
    let out = shown_draft(home.path(), Some("hunter2")).await;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("can't read the encrypted draft"),
        "got {stderr:?}"
    );
    assert!(!stdout.contains("meet at noon"), "got {stdout:?}");
}
