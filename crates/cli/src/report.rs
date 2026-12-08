//! Human-readable terminal reports for `capture`, `inspect`, and `restore`.

use std::fmt::Write as _;
use std::path::Path;

use lemmigrate_core::capture::{CaptureReport, StepStatus};
use lemmigrate_core::packager::ArchiveSummary;
use lemmigrate_core::restore::{FileAction, RestoreOptions, RestorePlan, RestoreReport};

/// How many individual items to list before collapsing into a count.
const PREVIEW_LIMIT: usize = 10;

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

    let _ = writeln!(out, "\nDone.");
    out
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
