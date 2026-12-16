//! The icon theme follows the desktop theme (style guide OS10).
//!
//! Every app asks for the icon theme "Entropy". The system ships it in red
//! plus one copy per theme (`Entropy-Cobalt`, …). To recolour every app at
//! once, the user's `~/.local/share/icons/Entropy` (searched before the
//! system's) becomes a link to the copy for the chosen theme; for Entropy
//! itself the link is removed. A real folder of that name is left alone.

use std::io;
use std::path::{Path, PathBuf};

/// Where the system's icon themes are.
const SYSTEM_ICONS: &str = "/run/current-system/sw/share/icons";

/// The icon theme drawn in this desktop theme's colours.
pub fn theme_name(theme: &str) -> String {
    match crate::palette::theme(theme) {
        Some(t) if t.id != "entropy" => format!("Entropy-{}", t.name),
        _ => "Entropy".into(),
    }
}

fn user_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".local/share")
        })
        .join("icons")
}

/// Points the user's "Entropy" icon theme at the copy for `theme`.
pub fn follow_theme(theme: &str) -> io::Result<()> {
    link(&user_dir(), Path::new(SYSTEM_ICONS), &theme_name(theme))
}

fn link(user: &Path, system: &Path, name: &str) -> io::Result<()> {
    let here = user.join("Entropy");
    match std::fs::symlink_metadata(&here) {
        Ok(m) if m.file_type().is_symlink() => std::fs::remove_file(&here)?,
        Ok(_) => return Ok(()), // the user's own folder: leave it
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    if name != "Entropy" {
        std::fs::create_dir_all(user)?;
        std::os::unix::fs::symlink(system.join(name), &here)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(theme_name("entropy"), "Entropy");
        assert_eq!(theme_name("cobalt"), "Entropy-Cobalt");
        assert_eq!(theme_name("nonsense"), "Entropy");
    }

    #[test]
    fn links_and_unlinks() {
        let d = std::env::temp_dir().join(format!("entropy-icons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (user, sys) = (d.join("user"), d.join("sys"));
        link(&user, &sys, "Entropy-Cobalt").unwrap();
        assert_eq!(
            std::fs::read_link(user.join("Entropy")).unwrap(),
            sys.join("Entropy-Cobalt")
        );
        link(&user, &sys, "Entropy-Mono").unwrap();
        assert_eq!(
            std::fs::read_link(user.join("Entropy")).unwrap(),
            sys.join("Entropy-Mono")
        );
        link(&user, &sys, "Entropy").unwrap();
        assert!(std::fs::symlink_metadata(user.join("Entropy")).is_err());
        // A real folder is never replaced.
        std::fs::create_dir_all(user.join("Entropy")).unwrap();
        link(&user, &sys, "Entropy-Cobalt").unwrap();
        assert!(user.join("Entropy").is_dir() && std::fs::read_link(user.join("Entropy")).is_err());
        std::fs::remove_dir_all(&d).unwrap();
    }
}
