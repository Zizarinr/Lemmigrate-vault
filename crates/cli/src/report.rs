//! Human-readable output for capture and restore.

use lemmigrate_core::capture::{CaptureReport, StepStatus};
use lemmigrate_core::restore::{FileAction, RestoreOptions, RestorePlan, RestoreReport};

/// How many individual files to list before collapsing into a count.
const PREVIEW_LIMIT: usize = 10;

pub fn print_capture(report: &CaptureReport) {
    println!("Captured from {}", report.source_os);
    println!("  apps    {}", describe(&report.apps));
    println!("  wi-fi   {}", describe(&report.wifi));
    println!("  paper   {}", describe(&report.wallpaper));
    println!(
        "  files   {} files, {}",
        report.files,
        human_bytes(report.file_bytes)
    );

    if !report.skipped.is_empty() {
        // These are usually files locked by a running program. The user needs
        // to know what did not make it in.
        println!("\n{} file(s) could not be read:", report.skipped.len());
        for skipped in report.skipped.iter().take(PREVIEW_LIMIT) {
            println!("  {} — {}", skipped.source.display(), skipped.reason);
        }
        print_remainder(report.skipped.len());
    }

    let pack = &report.pack;
    println!(
        "\nWrote {} ({} from {})",
        report.archive_path.display(),
        human_bytes(pack.archive_bytes),
        human_bytes(pack.uncompressed_bytes)
    );
    if let Some(ratio) = pack.compression_ratio() {
        println!("Compressed to {:.0}% of the original size.", ratio * 100.0);
    }
}

pub fn print_plan(plan: &RestorePlan, options: &RestoreOptions, dry_run: bool) {
    if dry_run {
        println!("\nDRY RUN — nothing on this machine will be changed.");
    }

    println!("\nArchive captured from {}", plan.manifest.source_os);
    println!("  created {}", plan.manifest.created_at);

    if plan.is_verified() {
        println!(
            "  checksums   all {} file(s) verified",
            plan.manifest.files.len()
        );
    } else {
        println!("  checksums   {} PROBLEM(S):", plan.issues.len());
        for issue in plan.issues.iter().take(PREVIEW_LIMIT) {
            println!("    {issue}");
        }
        print_remainder(plan.issues.len());
    }

    println!("\nFiles into {}", options.destination.display());
    println!(
        "  {} to write, {} already present",
        plan.files_to_write(),
        plan.files_to_skip()
    );
    for file in plan.files.iter().take(PREVIEW_LIMIT) {
        println!("  {:<9} {}", verb(file.action), file.destination.display());
    }
    print_remainder(plan.files.len());

    if options.include_apps {
        println!("\nApps to install: {}", plan.packages.len());
        for package in plan.packages.iter().take(PREVIEW_LIMIT) {
            println!("  {package}");
        }
        print_remainder(plan.packages.len());
    }

    if options.include_wifi {
        println!("\nWi-Fi profiles to import: {}", plan.wifi_profiles.len());
        for profile in plan.wifi_profiles.iter().take(PREVIEW_LIMIT) {
            println!("  {profile}");
        }
        print_remainder(plan.wifi_profiles.len());
    }

    if options.include_wallpaper {
        match &plan.wallpaper {
            Some(destination) => {
                println!("\nWallpaper to install at {}", destination.display());
            }
            None => println!("\nWallpaper: none in this archive"),
        }
    }

    if !options.overwrite && plan.files_to_skip() > 0 {
        println!("\nPass --overwrite to replace the files already present.");
    }
}

pub fn print_restore(report: &RestoreReport) {
    println!(
        "  files   {} written ({}), {} skipped",
        report.files_written,
        human_bytes(report.bytes_written),
        report.files_skipped
    );
    println!("  wi-fi   {}", describe(&report.wifi));
    println!("  paper   {}", describe(&report.wallpaper));
    println!("  apps    {}", describe(&report.apps));

    if !report.wifi_failures.is_empty() {
        println!("\n{} Wi-Fi profile(s) failed:", report.wifi_failures.len());
        for failure in report.wifi_failures.iter().take(PREVIEW_LIMIT) {
            println!("  {failure}");
        }
        print_remainder(report.wifi_failures.len());
    }

    println!("\nDone.");
}

fn describe(status: &StepStatus) -> String {
    match status {
        StepStatus::Done(detail) => detail.clone(),
        StepStatus::Skipped(reason) => format!("skipped — {reason}"),
        StepStatus::Disabled => "disabled".to_string(),
    }
}

fn verb(action: FileAction) -> &'static str {
    match action {
        FileAction::Create => "create",
        FileAction::Overwrite => "overwrite",
        FileAction::SkipExisting => "skip",
    }
}

fn print_remainder(total: usize) {
    if let Some(hidden) = total.checked_sub(PREVIEW_LIMIT).filter(|&n| n > 0) {
        println!("  ... and {hidden} more");
    }
}

/// Formats a byte count for people, not machines.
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
