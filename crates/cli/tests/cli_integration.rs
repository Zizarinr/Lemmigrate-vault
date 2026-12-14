//! End-to-end integration tests for the `lemmigrate` CLI crate.

use std::cell::RefCell;
use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;

use clap::Parser;
use lemmigrate_cli::args::{Capture, Cli, Command};
use lemmigrate_cli::report;
use lemmigrate_core::process::{CommandOutput, CommandRunner};
use lemmigrate_core::{capture, estimate, packager, restore};

/// Scripted runner used by external integration tests (no access to `pub(crate)`
/// helpers inside `lemmigrate-core`).
#[derive(Default)]
struct IntegrationRunner {
    elevated: bool,
    calls: RefCell<Vec<(String, Vec<String>)>>,
}

impl IntegrationRunner {
    fn non_elevated() -> Self {
        Self {
            elevated: false,
            calls: RefCell::new(Vec::new()),
        }
    }

    fn calls(&self) -> Vec<(String, Vec<String>)> {
        self.calls.borrow().clone()
    }
}

impl CommandRunner for IntegrationRunner {
    fn run(&self, program: &str, args: &[OsString]) -> lemmigrate_core::Result<CommandOutput> {
        let rendered_args: Vec<String> = args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        self.calls
            .borrow_mut()
            .push((program.to_string(), rendered_args.clone()));

        if program == "net" && rendered_args.first().map(String::as_str) == Some("session") {
            let status = if self.elevated { Some(0) } else { Some(2) };
            return Ok(CommandOutput {
                program: program.to_string(),
                status,
                stdout: String::new(),
                stderr: "Access is denied.".to_string(),
            });
        }

        if program == "cmd" {
            return Ok(CommandOutput {
                program: program.to_string(),
                status: Some(0),
                stdout: "Microsoft Windows [Version 10.0.26200.7171]".to_string(),
                stderr: String::new(),
            });
        }

        Ok(CommandOutput {
            program: program.to_string(),
            status: Some(0),
            stdout: String::new(),
            stderr: String::new(),
        })
    }
}

#[test]
fn end_to_end_capture_inspect_dry_run_and_restore_standard_folders() {
    let old_home = tempfile::tempdir().unwrap();
    for folder in ["Documents", "Desktop", "Pictures", "Downloads"] {
        fs::create_dir_all(old_home.path().join(folder)).unwrap();
    }
    fs::write(old_home.path().join("Documents/skripsi.md"), "# Bab 1").unwrap();
    fs::write(old_home.path().join("Pictures/avatar.png"), b"png-bytes").unwrap();
    fs::write(old_home.path().join("Downloads/installer.txt"), b"dl").unwrap();

    let out_dir = tempfile::tempdir().unwrap();
    let archive_path = out_dir.path().join("migration.lmg");

    // 0. Pre-capture discovery & size estimation (Migration Assistant checklist preview).
    let est_cli = Cli::try_parse_from(["lemmigrate", "estimate"]).unwrap();
    let Command::Estimate(est_cmd) = est_cli.command else {
        panic!("expected estimate command");
    };
    let est_paths = est_cmd.resolve_paths_with_home(old_home.path()).unwrap();
    let runner = IntegrationRunner::non_elevated();
    let source_est = estimate::estimate_source(&est_paths, &runner).unwrap();
    assert_eq!(source_est.total_files, 3);
    assert_eq!(source_est.total_bytes, 7 + 9 + 2);
    let est_text = report::format_estimate(&source_est);
    assert!(est_text.contains("Music        not present"));
    assert!(est_text.contains("Documents"));

    // 1. Capture using the Migration Assistant default profile folder discovery.
    let cli = Cli::try_parse_from([
        "lemmigrate",
        "capture",
        "--out",
        &archive_path.to_string_lossy(),
        "--no-apps",
        "--no-wifi",
        "--no-wallpaper",
    ])
    .unwrap();
    let Command::Capture(capture_cmd) = cli.command else {
        panic!("expected capture command");
    };
    let capture_opts = Capture::into_options_with_home(capture_cmd, old_home.path()).unwrap();
    let capture_report = capture::run(&capture_opts, &runner).unwrap();

    assert_eq!(capture_report.files, 3);
    assert!(report::format_capture(&capture_report).contains("Windows 11 (build 26200)"));

    // 2. Inspect without extracting payload files.
    let summary = packager::inspect(&archive_path).unwrap();
    let inspect_text = report::format_inspect(&archive_path, &summary);
    assert_eq!(summary.user_file_count, 3);
    assert!(inspect_text.contains("Documents"));
    assert!(inspect_text.contains("Pictures"));
    assert!(inspect_text.contains("Downloads"));

    // 3. Dry-run restore onto a fresh destination profile.
    let new_home = tempfile::tempdir().unwrap();
    let dry_run_cli = Cli::try_parse_from([
        "lemmigrate",
        "restore",
        "--in",
        &archive_path.to_string_lossy(),
        "--to",
        &new_home.path().to_string_lossy(),
        "--dry-run",
    ])
    .unwrap();
    lemmigrate_cli::execute(dry_run_cli, &runner, &[]).unwrap();
    assert!(!new_home.path().join("Documents/skripsi.md").exists());

    // 4. Real restore onto the fresh destination profile.
    let restore_cli = Cli::try_parse_from([
        "lemmigrate",
        "restore",
        "--in",
        &archive_path.to_string_lossy(),
        "--to",
        &new_home.path().to_string_lossy(),
        "--no-apps",
        "--no-wifi",
        "--no-wallpaper",
    ])
    .unwrap();
    lemmigrate_cli::execute(restore_cli, &runner, &[]).unwrap();

    assert_eq!(
        fs::read_to_string(new_home.path().join("Documents/skripsi.md")).unwrap(),
        "# Bab 1"
    );
    assert_eq!(
        fs::read(new_home.path().join("Pictures/avatar.png")).unwrap(),
        b"png-bytes"
    );
    assert_eq!(
        fs::read(new_home.path().join("Downloads/installer.txt")).unwrap(),
        b"dl"
    );
}

#[test]
fn restore_with_elevate_flag_triggers_single_uac_relaunch_when_not_admin() {
    let dir = tempfile::tempdir().unwrap();
    let staging = dir.path().join("staging");
    fs::create_dir_all(staging.join("files/Documents")).unwrap();
    let note = staging.join("files/Documents/a.txt");
    fs::write(&note, "hello").unwrap();

    let mut manifest = lemmigrate_core::Manifest::new("Windows 11").with_apps(true);
    manifest.add_file("files/Documents/a.txt", &note).unwrap();
    manifest.write_to(&staging.join("manifest.json")).unwrap();

    let archive = dir.path().join("backup.lmg");
    packager::pack(&staging, &archive).unwrap();

    let target = tempfile::tempdir().unwrap();
    let raw_args = vec![
        OsString::from("lemmigrate.exe"),
        OsString::from("restore"),
        OsString::from("--in"),
        archive.as_os_str().to_os_string(),
        OsString::from("--to"),
        target.path().as_os_str().to_os_string(),
        OsString::from("--elevate"),
    ];
    let cli = Cli::parse_from(&raw_args);
    let runner = IntegrationRunner::non_elevated();

    lemmigrate_cli::execute(cli, &runner, &raw_args).unwrap();

    // Checked `net session`, saw non-admin, and invoked `powershell.exe` with `Start-Process -Verb RunAs`
    // without touching the destination in the unprivileged parent process.
    let calls = runner.calls();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[0].0, "net");
    assert_eq!(calls[1].0, "powershell.exe");
    assert!(calls[1].1[3].contains("-Verb RunAs"));
    assert!(!calls[1].1[3].contains("--elevate"));
    assert!(!target.path().join("Documents/a.txt").exists());
    // Ensure unused import warning doesn't trigger for restore module check:
    let _ = PathBuf::from(&archive);
    let _ = restore::OverwritePolicy::SkipExisting;
}

#[test]
fn direct_lan_send_and_receive_with_instant_restore() {
    let old_home = tempfile::tempdir().unwrap();
    fs::create_dir_all(old_home.path().join("Documents")).unwrap();
    fs::write(
        old_home.path().join("Documents/lan-thesis.txt"),
        "Transferred directly over SPAKE2 encrypted TCP without a flash drive!",
    )
    .unwrap();

    // Capture source archive first so we can bind an ephemeral loopback port deterministically.
    let source_archive = old_home.path().join("lan-source.lmg");
    let cap_cli = Cli::try_parse_from([
        "lemmigrate",
        "capture",
        "--out",
        &source_archive.to_string_lossy(),
        "--no-apps",
        "--no-wifi",
        "--no-wallpaper",
    ])
    .unwrap();
    let Command::Capture(cap_cmd) = cap_cli.command else {
        panic!("expected capture");
    };
    let cap_opts = Capture::into_options_with_home(cap_cmd, old_home.path()).unwrap();
    let runner = IntegrationRunner::non_elevated();
    capture::run(&cap_opts, &runner).unwrap();

    // Spin up core LAN sender on 127.0.0.1:0 and drive `lemmigrate receive --restore` via CLI!
    let mut send_opts = lemmigrate_core::network::SendOptions::new(
        source_archive,
        "847291".to_string(),
        "Windows 11 (build 26200)".to_string(),
    );
    send_opts.bind_addr = std::net::SocketAddr::from(([127, 0, 0, 1], 0));
    send_opts.advertise_mdns = false;

    let (port_tx, port_rx) = std::sync::mpsc::channel();
    let sender_thread = std::thread::spawn(move || {
        lemmigrate_core::network::send_archive_with_progress(
            &send_opts,
            &|ready| {
                let _ = port_tx.send(ready.bind_port);
            },
            &lemmigrate_core::NoopProgress,
            &lemmigrate_core::CancelToken::new(),
        )
        .unwrap()
    });

    let port = port_rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .unwrap();
    let new_home = tempfile::tempdir().unwrap();

    let recv_cli = Cli::try_parse_from([
        "lemmigrate",
        "receive",
        "--pin",
        "847-291",
        "--from",
        &format!("127.0.0.1:{port}"),
        "--restore",
        "--to",
        &new_home.path().to_string_lossy(),
        "--no-apps",
        "--no-wifi",
        "--no-wallpaper",
    ])
    .unwrap();
    lemmigrate_cli::execute(recv_cli, &runner, &[]).unwrap();
    sender_thread.join().unwrap();

    assert_eq!(
        fs::read_to_string(new_home.path().join("Documents/lan-thesis.txt")).unwrap(),
        "Transferred directly over SPAKE2 encrypted TCP without a flash drive!"
    );
}
