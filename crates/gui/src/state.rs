//! Shared application state managing active background migration jobs.

use std::sync::{Arc, Mutex, PoisonError};

use lemmigrate_core::{CancelToken, ErrorInfo};

/// Thread-safe registry tracking at most one active migration/estimation job so
/// the UI can cancel it cooperatively and prevent overlapping runs.
#[derive(Debug, Clone, Default)]
pub struct MigrationState {
    active_cancel: Arc<Mutex<Option<CancelToken>>>,
}

/// RAII guard clearing the active [`CancelToken`] slot when a background job
/// finishes, fails, or panics.
#[derive(Debug)]
pub struct ActiveJobGuard {
    slot: Arc<Mutex<Option<CancelToken>>>,
}

impl Drop for ActiveJobGuard {
    fn drop(&mut self) {
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        *guard = None;
    }
}

impl MigrationState {
    /// Creates an idle state manager.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new running job and returns its [`CancelToken`] alongside an
    /// RAII [`ActiveJobGuard`].
    ///
    /// # Errors
    ///
    /// Returns an [`ErrorInfo`] with `code: "job_already_running"` if another
    /// background task is still active.
    pub fn start_job(&self) -> Result<(CancelToken, ActiveJobGuard), ErrorInfo> {
        let mut guard = self
            .active_cancel
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        if guard.is_some() {
            return Err(ErrorInfo {
                code: "job_already_running",
                message: "Another migration operation is already in progress.".to_string(),
                detail: "Wait for the current task to finish or cancel it first.".to_string(),
            });
        }

        let token = CancelToken::new();
        *guard = Some(token.clone());
        drop(guard);

        Ok((
            token,
            ActiveJobGuard {
                slot: Arc::clone(&self.active_cancel),
            },
        ))
    }

    /// Signals the currently running job (if any) to stop cooperatively.
    ///
    /// Returns `true` if an active job was signalled.
    #[must_use]
    pub fn cancel_active(&self) -> bool {
        let guard = self
            .active_cancel
            .lock()
            .unwrap_or_else(PoisonError::into_inner);

        if let Some(token) = guard.as_ref() {
            token.cancel();
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guard_releases_slot_on_drop_and_cancel_signals_active_token() {
        let state = MigrationState::new();
        assert!(!state.cancel_active());

        let (token, guard) = state.start_job().unwrap();
        assert!(state.start_job().is_err());

        assert!(state.cancel_active());
        assert!(token.is_cancelled());

        drop(guard);
        assert!(state.start_job().is_ok());
    }
}
