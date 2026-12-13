//! Declarative registry of migratable system modules.
//!
//! Centralizing module metadata (`code`, archive path prefix, privilege hints,
//! and secret-handling flags) keeps `lemmigrate-core` extensible: adding a new
//! capability (such as Windows Terminal settings, `.gitconfig`, or VS Code
//! extensions) registers one [`ModuleDescriptor`] here so CLI and GUI frontends
//! adapt without scattering hardcoded `if apps || wifi` checks.

use serde::{Deserialize, Serialize};

use crate::capture::Selection;
use crate::{wifi, winget};

/// Canonical identifier for an optional system migration module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleId {
    /// Installed application catalogue via `winget export` / `winget import`.
    Apps,
    /// Saved wireless network profiles via `netsh wlan`.
    Wifi,
    /// Desktop wallpaper image and `HKCU\Control Panel\Desktop` setting.
    Wallpaper,
}

/// Static metadata describing a registered migration module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ModuleDescriptor {
    /// Stable identifier matching [`Selection`] fields.
    pub id: ModuleId,
    /// Short Swiss-technical operational code displayed in UI telemetry.
    pub code: &'static str,
    /// Path or directory prefix inside a `.lmg` archive.
    pub archive_prefix: &'static str,
    /// Whether restoring this module benefits from Administrator elevation.
    pub requires_admin_on_restore: bool,
    /// Whether this module exports plaintext credentials/secrets into the archive.
    pub contains_sensitive_data: bool,
}

/// Canonical ordered list of all system migration modules supported by this build.
pub const REGISTERED_MODULES: [ModuleDescriptor; 3] = [
    ModuleDescriptor {
        id: ModuleId::Apps,
        code: "MOD.01",
        archive_prefix: winget::ARCHIVE_PATH,
        requires_admin_on_restore: true,
        contains_sensitive_data: false,
    },
    ModuleDescriptor {
        id: ModuleId::Wifi,
        code: "MOD.02",
        archive_prefix: wifi::ARCHIVE_DIR,
        requires_admin_on_restore: true,
        contains_sensitive_data: true,
    },
    ModuleDescriptor {
        id: ModuleId::Wallpaper,
        code: "MOD.03",
        archive_prefix: "settings/wallpaper",
        requires_admin_on_restore: false,
        contains_sensitive_data: false,
    },
];

/// Returns the ordered catalog of registered system migration modules.
///
/// # Examples
///
/// ```
/// use lemmigrate_core::modules::{ModuleId, catalog};
///
/// let mods = catalog();
/// assert_eq!(mods.len(), 3);
/// assert_eq!(mods[0].id, ModuleId::Apps);
/// assert_eq!(mods[0].code, "MOD.01");
/// ```
#[must_use]
pub fn catalog() -> Vec<ModuleDescriptor> {
    REGISTERED_MODULES.to_vec()
}

/// Looks up the static descriptor for `id`.
#[must_use]
pub fn descriptor(id: ModuleId) -> &'static ModuleDescriptor {
    match id {
        ModuleId::Apps => &REGISTERED_MODULES[0],
        ModuleId::Wifi => &REGISTERED_MODULES[1],
        ModuleId::Wallpaper => &REGISTERED_MODULES[2],
    }
}

impl Selection {
    /// Checks whether a specific [`ModuleId`] is enabled in this selection.
    #[must_use]
    pub const fn is_enabled(self, id: ModuleId) -> bool {
        match id {
            ModuleId::Apps => self.apps,
            ModuleId::Wifi => self.wifi,
            ModuleId::Wallpaper => self.wallpaper,
        }
    }

    /// Enables or disables a specific [`ModuleId`] in place.
    pub const fn set_enabled(&mut self, id: ModuleId, enabled: bool) {
        match id {
            ModuleId::Apps => self.apps = enabled,
            ModuleId::Wifi => self.wifi = enabled,
            ModuleId::Wallpaper => self.wallpaper = enabled,
        }
    }

    /// Returns `true` if any enabled module in this selection benefits from
    /// Administrator privileges during restore.
    #[must_use]
    pub fn any_requires_admin(self) -> bool {
        REGISTERED_MODULES
            .iter()
            .any(|module| module.requires_admin_on_restore && self.is_enabled(module.id))
    }

    /// Returns `true` if any enabled module writes sensitive data (such as
    /// plaintext Wi-Fi passwords) into the archive.
    #[must_use]
    pub fn any_contains_sensitive_data(self) -> bool {
        REGISTERED_MODULES
            .iter()
            .any(|module| module.contains_sensitive_data && self.is_enabled(module.id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selection_queries_and_mutates_by_module_id() {
        let mut sel = Selection::none();
        assert!(!sel.any_requires_admin());
        assert!(!sel.any_contains_sensitive_data());

        sel.set_enabled(ModuleId::Wallpaper, true);
        assert!(sel.is_enabled(ModuleId::Wallpaper));
        assert!(!sel.any_requires_admin());

        sel.set_enabled(ModuleId::Wifi, true);
        assert!(sel.any_requires_admin());
        assert!(sel.any_contains_sensitive_data());
        assert_eq!(descriptor(ModuleId::Wifi).code, "MOD.02");
    }
}
