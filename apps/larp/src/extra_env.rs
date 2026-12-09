//! Settings from a file next to the package, read by larp itself.
//!
//! larp-amd's `bin\launch.ps1` clears every `LARP_*` variable before it
//! starts larp, so settings of this fork used to need two lines added to
//! that script, lost again with each larp-amd update. Instead, larp reads
//! `tools-zen3\extra-env.txt` in the package (the folder above `bin`) at
//! start: one `LARP_NAME=value` a line, `#` starting a comment. Its values
//! are set last, over what the launcher set. `LARP_EXTRA_ENV` names another
//! file. `LARP_ALLOC` is the one setting it can't carry: the allocator is
//! chosen at the first allocation, before `main`.

use std::path::PathBuf;

/// The settings file: `LARP_EXTRA_ENV`, else `tools-zen3\extra-env.txt`
/// in the folder above `larp.exe`'s.
fn file() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("LARP_EXTRA_ENV") {
        return Some(PathBuf::from(path));
    }
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("tools-zen3").join("extra-env.txt"))
}

/// One line's setting: `LARP_NAME=value`, blanks around both trimmed.
fn parse(line: &str) -> Option<(&str, &str)> {
    let line = line.trim();
    if line.starts_with('#') {
        return None;
    }
    let (name, value) = line.split_once('=')?;
    let name = name.trim();
    let valid = name.strip_prefix("LARP_").is_some_and(|rest| {
        !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    });
    valid.then(|| (name, value.trim()))
}

/// Sets the file's settings into this process's environment and returns
/// what was set (with the file), for the log once it is up. Call it first
/// in `main`, before any thread starts.
pub fn apply() -> Option<(PathBuf, Vec<(String, String)>)> {
    let path = file()?;
    let text = std::fs::read_to_string(&path).ok()?;
    let mut set = Vec::new();
    for (name, value) in text.lines().filter_map(parse) {
        // SAFETY: called at the very start of `main`, while larp has no
        // other thread that could read the environment.
        unsafe { std::env::set_var(name, value) };
        set.push((name.to_owned(), value.to_owned()));
    }
    Some((path, set))
}

/// Logs what [`apply`] set.
pub fn log(applied: Option<(PathBuf, Vec<(String, String)>)>) {
    if let Some((path, set)) = applied {
        tracing::info!(file = %path.display(), count = set.len(), "extra-env: settings read");
        for (name, value) in set {
            tracing::info!("extra-env: {name}={value}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::parse;

    #[test]
    fn reads_settings_and_skips_the_rest() {
        assert_eq!(parse("LARP_SLEEP0=switch"), Some(("LARP_SLEEP0", "switch")));
        assert_eq!(parse("  LARP_CROWD_DENSITY = 0.6  "), Some(("LARP_CROWD_DENSITY", "0.6")));
        assert_eq!(parse("LARP_DISCORD_STATE={fps} fps"), Some(("LARP_DISCORD_STATE", "{fps} fps")));
        assert_eq!(parse("LARP_DISCORD_APP_ID="), Some(("LARP_DISCORD_APP_ID", "")));
        assert_eq!(parse("# LARP_ALLOC=system"), None);
        assert_eq!(parse("#LARP_OPT_AUDIO_FTZ=0"), None);
        assert_eq!(parse(""), None);
        assert_eq!(parse("PATH=C:\\x"), None);
        assert_eq!(parse("LARP_=1"), None);
        assert_eq!(parse("LARP_A B=1"), None);
    }
}
