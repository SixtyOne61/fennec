//! Windows Explorer "Open with Fennec" on folders and folder backgrounds.
//! Classic context menu under HKCU (no admin rights); see spec, "Opening a project".

#[cfg(windows)]
mod imp {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    const KEYS: [(&str, &str); 2] = [
        (r"Software\Classes\Directory\shell\Fennec", "%1"),
        (r"Software\Classes\Directory\Background\shell\Fennec", "%V"),
    ];

    pub fn is_registered() -> bool {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        KEYS.iter().all(|(k, _)| hkcu.open_subkey(k).is_ok())
    }

    pub fn set(enabled: bool, label: &str) -> std::io::Result<()> {
        let hkcu = RegKey::predef(HKEY_CURRENT_USER);
        if !enabled {
            for (k, _) in KEYS {
                match hkcu.delete_subkey_all(k) {
                    Ok(()) => {}
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            }
            return Ok(());
        }
        let exe = std::env::current_exe()?;
        let exe = exe.to_string_lossy();
        for (k, arg) in KEYS {
            let (key, _) = hkcu.create_subkey(k)?;
            key.set_value("", &label)?;
            key.set_value("Icon", &format!("\"{exe}\""))?;
            let (cmd, _) = key.create_subkey("command")?;
            cmd.set_value("", &format!("\"{exe}\" \"{arg}\""))?;
        }
        Ok(())
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn is_registered() -> bool {
        false
    }

    pub fn set(_enabled: bool, _label: &str) -> std::io::Result<()> {
        Ok(())
    }
}

pub use imp::{is_registered, set};
