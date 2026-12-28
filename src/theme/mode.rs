use winsafe::{self as w, co};

use crate::theme::tokens::ThemeMode;

const THEME_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const THEME_VALUE: &str = "AppsUseLightTheme";

pub fn detect_theme_mode() -> ThemeMode {
    match w::HKEY::CURRENT_USER.RegGetValue(
        Some(THEME_KEY),
        Some(THEME_VALUE),
        co::RRF::RT_REG_DWORD,
    ) {
        Ok(w::RegistryValue::Dword(value)) => theme_mode_from_dword(value),
        Ok(other) => {
            tracing::debug!(?other, "unexpected theme registry value type");
            ThemeMode::Light
        }
        Err(error) => {
            tracing::debug!(%error, "failed to read theme registry value");
            ThemeMode::Light
        }
    }
}

fn theme_mode_from_dword(value: u32) -> ThemeMode {
    if value == 0 {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_maps_registry_dword() {
        assert_eq!(theme_mode_from_dword(1), ThemeMode::Light);
        assert_eq!(theme_mode_from_dword(0), ThemeMode::Dark);
    }
}
