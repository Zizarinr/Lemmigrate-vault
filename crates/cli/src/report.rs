//! Human-readable terminal reports for `capture`, `inspect`, and `restore`.

use std::fmt::Write as _;
use std::io::{IsTerminal as _, Write as _};
use std::path::Path;

use lemmigrate_core::capture::{CaptureReport, StepStatus};
use lemmigrate_core::estimate::SourceEstimate;
use lemmigrate_core::network::{ReceiveReport, SendReport, SenderReady};
use lemmigrate_core::packager::ArchiveSummary;
use lemmigrate_core::progress::{ProgressEvent, ProgressPhase, ProgressSink};
use lemmigrate_core::restore::{FileAction, RestoreOptions, RestorePlan, RestoreReport};

/// How many individual items to list before collapsing into a count.
const PREVIEW_LIMIT: usize = 10;

/// Prints a pre-capture [`SourceEstimate`] to standard output.
pub fn print_estimate(estimate: &SourceEstimate) {
    print!("{}", format_estimate(estimate));
}

/// Formats a pre-capture [`SourceEstimate`] modelled on the Migration Assistant
/// selection summary.
#[must_use]
pub fn format_estimate(estimate: &SourceEstimate) -> String {
    let mut out = String::new();
    let privilege = if estimate.is_elevated {
        "Administrator"
    } else {
        "Standard user"
    };
    let _ = writeln!(out, "Source machine: {} ({privilege})", estimate.source_os);

    let _ = writeln!(out, "\nSystem categories");
    let apps_status = if estimate.winget_available {
        "available (winget installed)"
    } else {
        "unavailable (winget not found)"
    };
    let _ = writeln!(out, "  apps       {apps_status}");

    if !estimate.wifi_available {
        let _ = writeln!(out, "  wi-fi      unavailable (no wireless adapter)");
    } else if estimate.wifi_profiles.is_empty() {
        let _ = writeln!(out, "  wi-fi      0 saved profile(s)");
    } else {
        let _ = writeln!(
            out,
            "  wi-fi      {} saved profile(s)",
            estimate.wifi_profiles.len()
        );
        for profile in estimate.wifi_profiles.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "    {profile}");
        }
        write_indented_remainder(&mut out, estimate.wifi_profiles.len(), "    ");
    }

    match &estimate.wallpaper_path {
        Some(path) => {
            let _ = writeln!(
                out,
                "  wallpaper  {} ({})",
                path.display(),
                human_bytes(estimate.wallpaper_bytes)
            );
        }
        None => {
            let _ = writeln!(out, "  wallpaper  not set");
        }
    }

    let _ = writeln!(out, "\nUser folders");
    for folder in &estimate.folders {
        if !folder.exists {
            let _ = writeln!(out, "  {:<12} not present", folder.name);
        } else if folder.skipped > 0 {
            let _ = writeln!(
                out,
                "  {:<12} {:>10}  ({} file(s), {} skipped)",
                folder.name,
                human_bytes(folder.bytes),
                folder.files,
                folder.skipped
            );
        } else {
            let _ = writeln!(
                out,
                "  {:<12} {:>10}  ({} file(s))",
                folder.name,
                human_bytes(folder.bytes),
                folder.files
            );
        }
    }

    let _ = writeln!(
        out,
        "\nEstimated uncompressed payload: {} across {} file(s)",
        human_bytes(estimate.total_bytes),
        estimate.total_files
    );

    out
}

/// Interactive single-line `stderr` progress reporter.
///
/// Automatically disables itself when `stderr` is redirected or piped so test
/// harnesses and automation logs remain free of carriage-return escape codes.
#[derive(Debug)]
pub struct TerminalProgress {
    enabled: bool,
}

impl TerminalProgress {
    /// Creates a reporter bound to `std::io::stderr()` TTY detection.
    #[must_use]
    pub fn stderr() -> Self {
        Self {
            enabled: std::io::stderr().is_terminal(),
        }
    }

    /// Clears the transient status line if terminal progress is active.
    pub fn clear(&self) {
        if self.enabled {
            let mut err = std::io::stderr().lock();
            let _ = write!(err, "\r\x1b[2K");
            let _ = err.flush();
        }
    }
}

impl ProgressSink for TerminalProgress {
    fn on_progress(&self, event: &ProgressEvent) {
        if !self.enabled {
            return;
        }
        if event.phase == ProgressPhase::Completed {
            self.clear();
            return;
        }

        let label = phase_label(event.phase);
        let line = match (event.items_total, event.bytes_total) {
            (Some(total_items), Some(total_bytes)) if total_bytes > 0 => format!(
                "  [{:>3.0}%] {label}: {}/{} ({}/{})",
                event.fraction().unwrap_or(0.0) * 100.0,
                event.items_done,
                total_items,
                human_bytes(event.bytes_done),
                human_bytes(total_bytes),
            ),
            (Some(total_items), _) if total_items > 0 => {
                format!("  {label}: {}/{}", event.items_done, total_items)
            }
            _ => format!("  {label}..."),
        };

        let mut err = std::io::stderr().lock();
        let _ = write!(err, "\r\x1b[2K{line}");
        let _ = err.flush();
    }
}

const fn phase_label(phase: ProgressPhase) -> &'static str {
    match phase {
        ProgressPhase::Estimating => "Sizing folders",
        ProgressPhase::ExportingApps => "Exporting installed apps",
        ProgressPhase::ExportingWifi => "Exporting Wi-Fi profiles",
        ProgressPhase::CapturingWallpaper => "Copying desktop wallpaper",
        ProgressPhase::ScanningFiles => "Hashing user files",
        ProgressPhase::PackingArchive => "Compressing archive",
        ProgressPhase::ExtractingArchive => "Extracting archive",
        ProgressPhase::VerifyingChecksums => "Verifying SHA-256 checksums",
        ProgressPhase::RestoringFiles => "Restoring user files",
        ProgressPhase::RestoringWifi => "Importing Wi-Fi profiles",
        ProgressPhase::RestoringWallpaper => "Applying desktop wallpaper",
        ProgressPhase::RestoringApps => "Installing apps via winget",
        ProgressPhase::WaitingForPeer => "Waiting for peer PC on LAN",
        ProgressPhase::SendingArchive => "Streaming encrypted archive over LAN",
        ProgressPhase::ReceivingArchive => "Receiving encrypted archive over LAN",
        ProgressPhase::Completed => "Completed",
    }
}

/// Prints a completed [`CaptureReport`] to standard output.
pub fn print_capture(report: &CaptureReport) {
    print!("{}", format_capture(report));
}

/// Formats a completed [`CaptureReport`] as human-readable text.
#[must_use]
pub fn format_capture(report: &CaptureReport) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "Captured from {}", report.source_os);
    let _ = writeln!(out, "  apps    {}", describe(&report.apps));
    let _ = writeln!(out, "  wi-fi   {}", describe(&report.wifi));
    let _ = writeln!(out, "  paper   {}", describe(&report.wallpaper));
    let _ = writeln!(
        out,
        "  files   {} files, {}",
        report.files,
        human_bytes(report.file_bytes)
    );

    if !report.skipped.is_empty() {
        // These are usually files locked by a running program. The user needs
        // to know what did not make it in.
        let _ = writeln!(out, "\n{} file(s) could not be read:", report.skipped.len());
        for skipped in report.skipped.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "  {} — {}", skipped.source.display(), skipped.reason);
        }
        write_remainder(&mut out, report.skipped.len());
    }

    let pack = &report.pack;
    let _ = writeln!(
        out,
        "\nWrote {} ({} from {})",
        report.archive_path.display(),
        human_bytes(pack.archive_bytes),
        human_bytes(pack.uncompressed_bytes)
    );
    if let Some(ratio) = pack.compression_ratio() {
        let _ = writeln!(
            out,
            "Compressed to {:.0}% of the original size.",
            ratio * 100.0
        );
    }

    out
}

/// Prints an [`ArchiveSummary`] produced by `lemmigrate inspect`.
pub fn print_inspect(archive_path: &Path, summary: &ArchiveSummary) {
    print!("{}", format_inspect(archive_path, summary));
}

/// Formats an [`ArchiveSummary`] without extracting user files.
#[must_use]
pub fn format_inspect(archive_path: &Path, summary: &ArchiveSummary) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Archive {} ({})",
        archive_path.display(),
        human_bytes(summary.archive_bytes)
    );
    let _ = writeln!(out, "  source OS  {}", summary.manifest.source_os);
    let _ = writeln!(out, "  created    {}", summary.manifest.created_at);
    let _ = writeln!(out, "  schema     {}", summary.manifest.schema_version);

    let apps_label = if !summary.manifest.apps_included {
        "not included".to_string()
    } else if summary.packages.is_empty() {
        "included".to_string()
    } else {
        format!("{} package(s)", summary.packages.len())
    };
    let _ = writeln!(out, "\nCategories");
    let _ = writeln!(out, "  apps       {apps_label}");
    for package in summary.packages.iter().take(PREVIEW_LIMIT) {
        let _ = writeln!(out, "    {package}");
    }
    write_indented_remainder(&mut out, summary.packages.len(), "    ");

    let wifi_label = if summary.manifest.wifi_included {
        format!("{} profile(s)", summary.wifi_profile_count)
    } else {
        "not included".to_string()
    };
    let _ = writeln!(out, "  wi-fi      {wifi_label}");

    let wallpaper_label = summary.wallpaper_entry.as_deref().unwrap_or("not included");
    let _ = writeln!(out, "  wallpaper  {wallpaper_label}");

    let _ = writeln!(
        out,
        "\nUser folders ({} file(s) total)",
        summary.user_file_count
    );
    if summary.folders.is_empty() {
        let _ = writeln!(out, "  (none)");
    } else {
        for folder in &summary.folders {
            let _ = writeln!(out, "  {:<12} {} file(s)", folder.name, folder.file_count);
        }
    }

    out
}

/// Prints a [`RestorePlan`] prior to execution (or for `--dry-run`).
pub fn print_plan(plan: &RestorePlan, options: &RestoreOptions, dry_run: bool) {
    print!("{}", format_plan(plan, options, dry_run));
}

/// Formats a [`RestorePlan`] as human-readable text.
#[must_use]
pub fn format_plan(plan: &RestorePlan, options: &RestoreOptions, dry_run: bool) -> String {
    let mut out = String::new();
    if dry_run {
        let _ = writeln!(out, "\nDRY RUN — nothing on this machine will be changed.");
    }

    let _ = writeln!(out, "\nArchive captured from {}", plan.manifest.source_os);
    let _ = writeln!(out, "  created {}", plan.manifest.created_at);

    if plan.is_verified() {
        let _ = writeln!(
            out,
            "  checksums   all {} file(s) verified",
            plan.manifest.files.len()
        );
    } else {
        let _ = writeln!(out, "  checksums   {} PROBLEM(S):", plan.issues.len());
        for issue in plan.issues.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "    {issue}");
        }
        write_remainder(&mut out, plan.issues.len());
    }

    if !plan.redirected_folders.is_empty() {
        let _ = writeln!(
            out,
            "\nNote: {} folder(s) redirected due to broken/unavailable target paths:",
            plan.redirected_folders.len()
        );
        for redir in &plan.redirected_folders {
            let _ = writeln!(
                out,
                "  {} -> {} ({})",
                redir.original_target.display(),
                redir.fallback_target.display(),
                redir.reason
            );
        }
    }

    let _ = writeln!(out, "\nFiles into {}", options.destination.display());
    let _ = writeln!(
        out,
        "  {} to write, {} already present",
        plan.files_to_write(),
        plan.files_to_skip()
    );
    for file in plan.files.iter().take(PREVIEW_LIMIT) {
        let _ = writeln!(
            out,
            "  {:<9} {}",
            verb(file.action),
            file.destination.display()
        );
    }
    write_remainder(&mut out, plan.files.len());

    if options.selection.apps {
        let _ = writeln!(out, "\nApps to install: {}", plan.packages.len());
        for package in plan.packages.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "  {package}");
        }
        write_remainder(&mut out, plan.packages.len());
    }

    if options.selection.wifi {
        let _ = writeln!(
            out,
            "\nWi-Fi profiles to import: {}",
            plan.wifi_profiles.len()
        );
        for profile in plan.wifi_profiles.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "  {profile}");
        }
        write_remainder(&mut out, plan.wifi_profiles.len());
    }

    if options.selection.wallpaper {
        match &plan.wallpaper {
            Some(destination) => {
                let _ = writeln!(out, "\nWallpaper to install at {}", destination.display());
            }
            None => {
                let _ = writeln!(out, "\nWallpaper: none in this archive");
            }
        }
    }

    if !options.overwrite.is_overwrite() && plan.files_to_skip() > 0 {
        let _ = writeln!(
            out,
            "\nPass --overwrite to replace the files already present."
        );
    }

    out
}

/// Prints a completed [`RestoreReport`] to standard output.
pub fn print_restore(report: &RestoreReport) {
    print!("{}", format_restore(report));
}

/// Formats a completed [`RestoreReport`] as human-readable text.
#[must_use]
pub fn format_restore(report: &RestoreReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "  files   {} written ({}), {} skipped",
        report.files_written,
        human_bytes(report.bytes_written),
        report.files_skipped
    );
    let _ = writeln!(out, "  wi-fi   {}", describe(&report.wifi));
    let _ = writeln!(out, "  paper   {}", describe(&report.wallpaper));
    let _ = writeln!(out, "  apps    {}", describe(&report.apps));

    if !report.wifi_failures.is_empty() {
        let _ = writeln!(
            out,
            "\n{} Wi-Fi profile(s) failed:",
            report.wifi_failures.len()
        );
        for failure in report.wifi_failures.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "  {failure}");
        }
        write_remainder(&mut out, report.wifi_failures.len());
    }

    if !report.redirected_folders.is_empty() {
        let _ = writeln!(
            out,
            "\n{} folder(s) rescued to fallback locations:",
            report.redirected_folders.len()
        );
        for redir in &report.redirected_folders {
            let _ = writeln!(
                out,
                "  {} -> {} ({})",
                redir.folder,
                redir.fallback_target.display(),
                redir.reason
            );
        }
    }

    if !report.file_failures.is_empty() {
        let _ = writeln!(
            out,
            "\n{} file(s) could not be written:",
            report.file_failures.len()
        );
        for failed in report.file_failures.iter().take(PREVIEW_LIMIT) {
            let _ = writeln!(out, "  {} — {}", failed.source.display(), failed.reason);
        }
        write_remainder(&mut out, report.file_failures.len());
    }

    let _ = writeln!(out, "\nDone.");
    out
}

/// Prints the pairing banner once the LAN sender is bound and ready.
pub fn print_sender_ready(ready: &SenderReady) {
    print!("{}", format_sender_ready(ready));
}

/// Formats the pairing banner with the 6-digit PIN and direct IPv4 fallback endpoints.
#[must_use]
pub fn format_sender_ready(ready: &SenderReady) -> String {
    let mut out = String::new();
    let formatted_pin = if ready.pin.len() == 6 {
        format!("{}-{}", &ready.pin[..3], &ready.pin[3..])
    } else {
        ready.pin.clone()
    };
    let _ = writeln!(out, "\nReady for Direct LAN Transfer");
    let _ = writeln!(out, "  6-digit PIN   {formatted_pin}");
    let _ = writeln!(
        out,
        "  mDNS          {}",
        if ready.mdns_active {
            "active (_lemmigrate._tcp.local.)"
        } else {
            "disabled / unavailable (use direct IP below)"
        }
    );
    if ready.local_ips.is_empty() {
        let _ = writeln!(out, "  port          {}", ready.bind_port);
    } else {
        for (idx, ip) in ready.local_ips.iter().enumerate() {
            let label = if idx == 0 { "direct IP" } else { "alt IP" };
            let _ = writeln!(out, "  {label:<13} {ip}:{}", ready.bind_port);
        }
    }
    let _ = writeln!(out, "  archive size  {}", human_bytes(ready.archive_bytes));
    let _ = writeln!(
        out,
        "\nOn the new PC, open Lemmigrate -> Direct Transfer (or run `lemmigrate receive --pin {formatted_pin}`)."
    );
    out
}

/// Prints a completed [`SendReport`].
pub fn print_send_report(report: &SendReport) {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "\nTransferred {} to {} (SHA-256 verified by receiver).",
        human_bytes(report.archive_bytes),
        report.peer_addr
    );
    if report.resumed_from_bytes > 0 {
        let _ = writeln!(
            out,
            "  resumed from byte offset {} ({} streamed this session)",
            human_bytes(report.resumed_from_bytes),
            human_bytes(report.bytes_streamed)
        );
    }
    print!("{out}");
}

/// Prints a completed [`ReceiveReport`].
pub fn print_receive_report(report: &ReceiveReport) {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "\nReceived {} from {} ({})",
        human_bytes(report.archive_bytes),
        report.source_device,
        report.source_os
    );
    let _ = writeln!(out, "  saved to  {}", report.output_path.display());
    let _ = writeln!(out, "  sha256    {}", report.archive_sha256);
    if report.resumed_from_bytes > 0 {
        let _ = writeln!(
            out,
            "  resumed   from {}",
            human_bytes(report.resumed_from_bytes)
        );
    }
    print!("{out}");
}

fn describe(status: &StepStatus) -> String {
    match status {
        StepStatus::Done(detail) => detail.clone(),
        StepStatus::Skipped(reason) => format!("skipped — {reason}"),
        StepStatus::Disabled => "disabled".to_string(),
    }
}

const fn verb(action: FileAction) -> &'static str {
    match action {
        FileAction::Create => "create",
        FileAction::Overwrite => "overwrite",
        FileAction::SkipExisting => "skip",
    }
}

fn write_remainder(out: &mut String, total: usize) {
    write_indented_remainder(out, total, "  ");
}

fn write_indented_remainder(out: &mut String, total: usize, indent: &str) {
    if let Some(hidden) = total.checked_sub(PREVIEW_LIMIT).filter(|&n| n > 0) {
        let _ = writeln!(out, "{indent}... and {hidden} more");
    }
}

/// Formats a byte count for people, not machines.
#[expect(
    clippy::cast_precision_loss,
    reason = "human-readable byte count displays one decimal place"
)]
fn human_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KiB", "MiB", "GiB", "TiB"];

    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }

    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{value:.1} {}", UNITS[unit])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_byte_counts() {
        assert_eq!(human_bytes(0), "0 B");
        assert_eq!(human_bytes(512), "512 B");
        assert_eq!(human_bytes(1024), "1.0 KiB");
        assert_eq!(human_bytes(1536), "1.5 KiB");
        assert_eq!(human_bytes(5 * 1024 * 1024), "5.0 MiB");
        assert_eq!(human_bytes(3 * 1024 * 1024 * 1024), "3.0 GiB");
    }

    #[test]
    fn largest_unit_does_not_overflow() {
        // Stops at TiB rather than running off the end of UNITS.
        assert!(human_bytes(u64::MAX).ends_with("TiB"));
    }

    #[test]
    fn describes_each_step_status() {
        assert_eq!(
            describe(&StepStatus::Done("3 packages".into())),
            "3 packages"
        );
        assert_eq!(
            describe(&StepStatus::Skipped("no winget".into())),
            "skipped — no winget"
        );
        assert_eq!(describe(&StepStatus::Disabled), "disabled");
    }

    #[test]
    fn names_each_file_action() {
        assert_eq!(verb(FileAction::Create), "create");
        assert_eq!(verb(FileAction::Overwrite), "overwrite");
        assert_eq!(verb(FileAction::SkipExisting), "skip");
    }
}
