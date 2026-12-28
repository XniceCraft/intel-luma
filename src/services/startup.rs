use std::{io, path::Path};

use thiserror::Error;
use winsafe::{self as w, co};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_VALUE: &str = "IntelLuma";

#[derive(Debug, Error)]
pub enum StartupError {
    #[error("failed to read executable path")]
    CurrentExe {
        #[source]
        source: io::Error,
    },
    #[error("failed to read startup registry value")]
    Read {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to open startup registry key")]
    Open {
        #[source]
        source: co::ERROR,
    },
    #[error("failed to update startup registry value")]
    Write {
        #[source]
        source: co::ERROR,
    },
}

pub fn startup_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

pub fn is_enabled() -> Result<bool, StartupError> {
    match w::HKEY::CURRENT_USER.RegGetValue(Some(RUN_KEY), Some(RUN_VALUE), co::RRF::RT_REG_SZ) {
        Ok(w::RegistryValue::Sz(_)) => Ok(true),
        Ok(_) | Err(co::ERROR::FILE_NOT_FOUND) => Ok(false),
        Err(source) => Err(StartupError::Read { source }),
    }
}

pub fn set_enabled(enabled: bool) -> Result<(), StartupError> {
    if enabled {
        let exe = std::env::current_exe().map_err(|source| StartupError::CurrentExe { source })?;
        let (key, _) = w::HKEY::CURRENT_USER
            .RegCreateKeyEx(
                RUN_KEY,
                None,
                co::REG_OPTION::NoValue,
                co::KEY::SET_VALUE | co::KEY::CREATE_SUB_KEY,
                None,
            )
            .map_err(|source| StartupError::Open { source })?;
        key.RegSetValueEx(Some(RUN_VALUE), w::RegistryValue::Sz(startup_command(&exe)))
            .map_err(|source| StartupError::Write { source })
    } else {
        let key = match w::HKEY::CURRENT_USER.RegOpenKeyEx(
            Some(RUN_KEY),
            co::REG_OPTION::NoValue,
            co::KEY::SET_VALUE,
        ) {
            Ok(key) => key,
            Err(co::ERROR::FILE_NOT_FOUND) => return Ok(()),
            Err(source) => return Err(StartupError::Open { source }),
        };
        match key.RegDeleteValue(Some(RUN_VALUE)) {
            Ok(()) | Err(co::ERROR::FILE_NOT_FOUND) => Ok(()),
            Err(source) => Err(StartupError::Write { source }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_executable_path_for_run_value() {
        assert_eq!(
            startup_command(Path::new(r"C:\Program Files\Intel Luma\intel-luma.exe")),
            r#""C:\Program Files\Intel Luma\intel-luma.exe""#
        );
    }
}
