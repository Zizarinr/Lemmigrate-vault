//! Real-time progress streaming and cooperative cancellation primitives.
//!
//! Graphical frontends (such as the planned Tauri v2 Migration Assistant wizard)
//! and interactive CLI views need two capabilities that one-shot batch calls
//! lack:
//!
//! 1. Structured [`ProgressEvent`] snapshots describing the current phase,
//!    item/byte counters, and active file path.
//! 2. Thread-safe cooperative cancellation via [`CancelToken`], allowing a user
//!    to abort a multi-gigabyte scan, pack, or restore cleanly without leaving
//!    half-written `.lmg` files behind.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

/// Distinct stage of an estimate, capture, or restore workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProgressPhase {
    /// Measuring user folder sizes via filesystem metadata (`estimate`).
    Estimating,
    /// Exporting the installed app catalogue via `winget export`.
    ExportingApps,
    /// Exporting saved wireless profiles via `netsh wlan`.
    ExportingWifi,
    /// Copying the current desktop wallpaper into staging.
    CapturingWallpaper,
    /// Computing in-place SHA-256 digests of user folders.
    ScanningFiles,
    /// Streaming and compressing entries into the `.lmg` archive.
    PackingArchive,
    /// Extracting an archive into temporary staging for verification.
    ExtractingArchive,
    /// Re-hashing extracted entries against `manifest.json`.
    VerifyingChecksums,
    /// Copying verified user files into their destination folders.
    RestoringFiles,
    /// Importing wireless profiles on the target machine.
    RestoringWifi,
    /// Installing and activating the restored desktop wallpaper.
    RestoringWallpaper,
    /// Reinstalling applications via `winget import`.
    RestoringApps,
    /// Advertising over mDNS / listening on TCP waiting for the peer PC to pair.
    WaitingForPeer,
    /// Streaming encrypted `.lmg` chunks over TCP to the target PC.
    SendingArchive,
    /// Receiving and decrypting `.lmg` chunks over TCP from the source PC.
    ReceivingArchive,
    /// Operation finished cleanly.
    Completed,
}

/// One immutable progress snapshot emitted during a workflow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProgressEvent {
    /// Current workflow stage.
    pub phase: ProgressPhase,
    /// Number of items (files or profiles) completed in this phase.
    pub items_done: usize,
    /// Total items expected in this phase, when known ahead of time.
    pub items_total: Option<usize>,
    /// Bytes processed in this phase so far.
    pub bytes_done: u64,
    /// Total bytes expected in this phase, when known ahead of time.
    pub bytes_total: Option<u64>,
    /// Path or item name currently being worked on, if applicable.
    pub current_item: Option<String>,
}

impl ProgressEvent {
    /// Creates a phase-start event with zeroed counters and unknown totals.
    #[must_use]
    pub const fn phase(phase: ProgressPhase) -> Self {
        Self {
            phase,
            items_done: 0,
            items_total: None,
            bytes_done: 0,
            bytes_total: None,
            current_item: None,
        }
    }

    /// Attaches known `(items_total, bytes_total)` bounds to this event.
    #[must_use]
    pub const fn with_totals(mut self, items_total: usize, bytes_total: u64) -> Self {
        self.items_total = Some(items_total);
        self.bytes_total = Some(bytes_total);
        self
    }

    /// Updates `(items_done, bytes_done)` on this event.
    #[must_use]
    pub const fn with_done(mut self, items_done: usize, bytes_done: u64) -> Self {
        self.items_done = items_done;
        self.bytes_done = bytes_done;
        self
    }

    /// Sets the label or relative path of the active item.
    #[must_use]
    pub fn with_item(mut self, item: impl Into<String>) -> Self {
        self.current_item = Some(item.into());
        self
    }

    /// Completion fraction in `0.0..=1.0`, preferring byte progress when
    /// `bytes_total` is positive and falling back to item counts.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "UI progress bar fraction; 52-bit f64 mantissa exceeds pixel precision"
    )]
    pub fn fraction(&self) -> Option<f64> {
        if self.phase == ProgressPhase::Completed {
            return Some(1.0);
        }
        if let Some(total_bytes) = self.bytes_total.filter(|&b| b > 0) {
            let ratio = self.bytes_done as f64 / total_bytes as f64;
            return Some(ratio.clamp(0.0, 1.0));
        }
        if let Some(total_items) = self.items_total.filter(|&n| n > 0) {
            let ratio = self.items_done as f64 / total_items as f64;
            return Some(ratio.clamp(0.0, 1.0));
        }
        None
    }
}

/// Consumer of real-time [`ProgressEvent`] updates.
///
/// Implemented automatically for any thread-safe closure `Fn(&ProgressEvent) + Send + Sync`,
/// as well as [`NoopProgress`] when progress reporting is not needed.
pub trait ProgressSink: Send + Sync {
    /// Receives a progress snapshot. Implementations should return quickly so
    /// I/O throughput is not throttled.
    fn on_progress(&self, event: &ProgressEvent);
}

impl<F> ProgressSink for F
where
    F: Fn(&ProgressEvent) + Send + Sync,
{
    fn on_progress(&self, event: &ProgressEvent) {
        self(event);
    }
}

/// Zero-cost [`ProgressSink`] that discards all events.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProgress;

impl ProgressSink for NoopProgress {
    fn on_progress(&self, _event: &ProgressEvent) {}
}

/// Cooperative, thread-safe cancellation handle shared between a UI button (or
/// Ctrl-C handler) and a running migration worker.
///
/// Cloning a [`CancelToken`] shares the same underlying atomic flag.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::{CancelToken, Error};
///
/// let token = CancelToken::new();
/// assert!(!token.is_cancelled());
/// assert!(token.check().is_ok());
///
/// let ui_handle = token.clone();
/// ui_handle.cancel();
///
/// assert!(token.is_cancelled());
/// assert!(matches!(token.check(), Err(Error::Cancelled)));
/// ```
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    /// Creates an uncancelled token.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Signals any worker holding a clone of this token to abort at its next
    /// checkpoint.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    /// Returns `true` once [`Self::cancel`] has been called on any clone.
    #[must_use]
    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }

    /// Returns `Err(Error::Cancelled)` if cancellation has been requested.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Cancelled`] when [`Self::is_cancelled`] is `true`.
    pub fn check(&self) -> Result<()> {
        if self.is_cancelled() {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::sync::Mutex;

    #[test]
    fn cancel_token_propagates_across_clones() {
        let worker_token = CancelToken::new();
        let ui_token = worker_token.clone();

        assert!(worker_token.check().is_ok());
        ui_token.cancel();

        assert!(worker_token.is_cancelled());
        assert!(matches!(worker_token.check(), Err(Error::Cancelled)));
    }

    #[test]
    fn progress_fraction_prefers_bytes_and_clamps_to_unit_interval() {
        let by_bytes = ProgressEvent::phase(ProgressPhase::PackingArchive)
            .with_totals(10, 1_000)
            .with_done(1, 500);
        assert_eq!(by_bytes.fraction(), Some(0.5));

        let by_items = ProgressEvent::phase(ProgressPhase::RestoringWifi)
            .with_totals(4, 0)
            .with_done(3, 0);
        assert_eq!(by_items.fraction(), Some(0.75));

        let overflow = ProgressEvent::phase(ProgressPhase::ScanningFiles)
            .with_totals(2, 100)
            .with_done(5, 250);
        assert_eq!(overflow.fraction(), Some(1.0));

        let unknown = ProgressEvent::phase(ProgressPhase::ExportingApps);
        assert_eq!(unknown.fraction(), None);

        let completed = ProgressEvent::phase(ProgressPhase::Completed);
        assert_eq!(completed.fraction(), Some(1.0));
    }

    #[test]
    fn closures_act_as_progress_sinks_and_events_serialize_cleanly() {
        let recorded: Mutex<Vec<ProgressEvent>> = Mutex::new(Vec::new());
        let sink = |event: &ProgressEvent| {
            recorded.lock().unwrap().push(event.clone());
        };

        let sink_ref: &dyn ProgressSink = &sink;
        let sample = ProgressEvent::phase(ProgressPhase::ScanningFiles)
            .with_totals(2, 100)
            .with_done(1, 40)
            .with_item("files/Documents/notes.txt");
        sink_ref.on_progress(&sample);

        let events = recorded.lock().unwrap();
        assert_eq!(events.len(), 1);

        let json = serde_json::to_string(&events[0]).unwrap();
        assert!(json.contains("\"phase\":\"scanning_files\""));
        assert_eq!(
            serde_json::from_str::<ProgressEvent>(&json).unwrap(),
            sample
        );
    }
}
