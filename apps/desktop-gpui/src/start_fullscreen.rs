//! Opening in fullscreen, for a television or a projector. Off until it is chosen. Being in
//! fullscreen when the app closes does not turn it on: `main_window_state.rs` forgets that.
use std::{
    cell::Cell,
    path::{Path, PathBuf},
};

const KEY: &str = "start_fullscreen";

thread_local! {
    /// What was read or chosen last. Everything here runs on GPUI's main thread.
    static ON: Cell<bool> = const { Cell::new(false) };
}

/// It belongs to the screen, so it stays on this computer and is not synced with the profile.
fn file() -> Option<PathBuf> {
    let root = crate::services::app_data_root().ok()?;
    Some(root.join("nuvio_gpui_start_fullscreen.properties"))
}
fn read(file: &Path) -> bool {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    let mut lines = text.lines().filter_map(|line| line.split_once('='));
    lines.any(|(key, value)| key.trim() == KEY && value.trim() == "true")
}
fn write(file: &Path, on: bool) -> bool {
    nuvio_storage::settings_file::write_atomically(file, format!("{KEY}={on}\n").as_bytes()).is_ok()
}

/// Before the window opens, so that it is never shown in another size first.
pub(crate) fn load() {
    ON.set(file().is_some_and(|file| read(&file)));
}
pub(crate) fn is_on() -> bool {
    ON.get()
}
/// For the next start. Returns whether it was saved, and changes nothing otherwise.
#[must_use]
pub(crate) fn choose(on: bool) -> bool {
    let saved = file().is_some_and(|file| write(&file, on));
    if saved {
        ON.set(on);
    }
    saved
}

/// How the window of the app opens: what it goes back to from fullscreen stays what it was.
pub(crate) fn opening(bounds: gpui::WindowBounds, on: bool) -> gpui::WindowBounds {
    if on {
        gpui::WindowBounds::Fullscreen(bounds.get_bounds())
    } else {
        bounds
    }
}

/// Whether leaving a video leaves fullscreen first. Not when the app was in it before the video and
/// is meant to be: then one press goes back to the page, also with a gamepad.
pub(crate) fn leaves_first(fullscreen: bool, over_app: bool, before: Option<bool>, on: bool) -> bool {
    let belongs_to_app = on && over_app && before != Some(false);
    fullscreen && !belongs_to_app
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Bounds, WindowBounds, point, px, size};

    #[test]
    fn it_is_off_until_chosen_and_stays_chosen() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("fullscreen.properties");
        assert!(!read(&file));
        assert!(write(&file, true) && read(&file));
        assert!(write(&file, false) && !read(&file));
    }

    #[test]
    fn the_window_keeps_its_place_for_later() {
        let place = Bounds::new(point(px(10.), px(20.)), size(px(900.), px(600.)));
        for usual in [WindowBounds::Windowed(place), WindowBounds::Maximized(place)] {
            assert_eq!(opening(usual, true), WindowBounds::Fullscreen(place));
            assert_eq!(opening(usual, false), usual);
        }
    }

    #[test]
    fn a_video_gives_back_only_the_fullscreen_it_took() {
        // Without the setting Escape always leaves fullscreen first.
        assert!(leaves_first(true, true, None, false));
        assert!(!leaves_first(true, true, None, true));
        // The video went into fullscreen itself.
        assert!(leaves_first(true, true, Some(false), true));
        assert!(!leaves_first(true, true, Some(true), true));
        // A file that was opened without the app.
        assert!(leaves_first(true, false, None, true));
        assert!(!leaves_first(false, true, None, false));
    }
}
