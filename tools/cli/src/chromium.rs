//! Where a Chromium is on this machine. `aivk compare` and the tests of the pages use the same.
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// `AIV_CHROMIUM`, an installed browser, or the headless shell in the cache of Playwright.
pub fn chromium() -> Result<PathBuf, &'static str> {
    if let Some(own) = env::var_os("AIV_CHROMIUM") {
        let path = PathBuf::from(own);
        let good = path.is_absolute() && path.is_file();
        return good.then_some(path).ok_or(
            "AIV_CHROMIUM names no file. It takes the full path of the executable of a Chromium.",
        );
    }
    for path in [
        "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
        "/Applications/Chromium.app/Contents/MacOS/Chromium",
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
        "/usr/bin/chromium-browser",
    ] {
        if Path::new(path).is_file() {
            return Ok(path.into());
        }
    }
    let missing = "There is no Chromium on this machine, and nothing here downloads one. Install Google Chrome or Chromium, or set AIV_CHROMIUM to the full path of its executable.";
    let home = env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .ok_or(missing)?;
    for dir in ["Library/Caches/ms-playwright", ".cache/ms-playwright"] {
        for entry in fs::read_dir(home.join(dir)).into_iter().flatten().flatten() {
            for platform in ["mac-arm64", "mac-x64", "linux64", "linux-arm64"] {
                let path = entry.path().join(format!(
                    "chrome-headless-shell-{platform}/chrome-headless-shell"
                ));
                if path.is_file() {
                    return Ok(path);
                }
            }
        }
    }
    Err(missing)
}
