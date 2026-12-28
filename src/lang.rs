//! Every text people can read, in every language. `Texts` lists what there is to say; each file
//! in `lang` says it in one language. A missing text does not compile, and `tests/lang.rs` checks
//! that everything fits its place.
//!
//! A new language: copy `lang/en.rs`, translate it, and add it to `LANGS`, `code` and `texts`.
//!
//! Not translated: names in files (`Tool::id`), names of screenshots and `--bench`. Reasons
//! after "Not saved" and the like come from Windows, in its own language.

mod en;
mod ru;

use crate::model::*;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    English,
    Russian,
}
pub const LANGS: [Lang; 2] = [Lang::English, Lang::Russian];

impl Lang {
    /// As in the settings file.
    pub fn code(self) -> &'static str {
        match self {
            Lang::English => "en",
            Lang::Russian => "ru",
        }
    }
    pub fn from_code(s: &str) -> Option<Lang> {
        LANGS.into_iter().find(|l| l.code() == s)
    }
    pub const fn texts(self) -> &'static Texts {
        match self {
            Lang::English => &en::TEXTS,
            Lang::Russian => &ru::TEXTS,
        }
    }
    /// The language Windows itself is shown in, or English if there is no translation.
    pub fn of_windows() -> Lang {
        Lang::from_windows(unsafe { GetUserDefaultUILanguage() })
    }
    fn from_windows(id: u16) -> Lang {
        // The low 10 bits are the language, the rest is the country
        match id & 0x3ff {
            0x19 => Lang::Russian,
            _ => Lang::English,
        }
    }
}

type One = fn(&str) -> String;
type Two = fn(&str, &str) -> String;

pub struct Texts {
    /// The language's own name for itself.
    pub language: &'static str,

    // Tools and styles. In the ring, so short. A soft hyphen (\u{ad}) shows where a long word
    // may be broken.
    pub tools: [&'static str; TOOLS.len()],
    pub arrows: [&'static str; ARROWS],
    pub shapes: [&'static str; SHAPES],
    pub lines: [&'static str; LINES],
    pub shape_fills: [&'static str; FILLS],
    pub text_fills: [&'static str; FILLS],
    pub colors: [&'static str; COLORS.len()],
    pub widths: [&'static str; 5],
    pub sizes: [&'static str; 5],
    pub kind: &'static str,
    pub line: &'static str,
    pub fill: &'static str,
    pub width: &'static str,
    pub size: &'static str,
    pub opacity: &'static str,
    pub color: &'static str,
    pub delete: &'static str,
    pub duplicate: &'static str,

    // Editor
    pub save: &'static str,
    pub done: &'static str,
    pub on_clipboard: &'static str,
    pub tip_step: &'static str,
    pub tip_style: &'static str,
    pub tip_undo: &'static str,
    pub tip_redo: &'static str,
    pub tip_save: &'static str,
    pub tip_done: &'static str,
    pub copied: &'static str,
    pub not_copied: &'static str,
    pub clipboard_busy: &'static str,
    /// On the little window, like "Copied".
    pub saved_it: &'static str,
    /// The file.
    pub saved: One,
    /// The reason.
    pub not_saved: One,

    // Recent screenshots
    pub recent: &'static str,
    pub click_to_copy: &'static str,
    pub open_folder: &'static str,
    pub undo_delete: &'static str,
    pub copy: &'static str,
    pub edit: &'static str,
    pub open: &'static str,
    /// The shortcut.
    pub none_yet: One,
    pub none_left: &'static str,
    /// The time.
    pub yesterday: One,
    /// Short, as in "23 Dec 14:32".
    pub months: [&'static str; 12],

    // Recording
    pub picture: &'static str,
    pub video: &'static str,
    pub record: &'static str,
    pub stop: &'static str,
    pub pause: &'static str,
    pub go_on: &'static str,
    /// Under the icon of the sound and the microphone.
    pub off: &'static str,
    pub starting: &'static str,
    pub paused: &'static str,
    pub saving: &'static str,
    pub play: &'static str,
    /// The number.
    pub megabytes: One,
    pub computer_sound: &'static str,
    pub microphone: &'static str,
    /// After those two.
    pub is_on: &'static str,
    pub is_off: &'static str,
    pub tip_cancel: &'static str,
    /// Its name.
    pub mic_used: One,
    pub mic_missing: &'static str,
    pub mic_blocked: &'static str,
    pub bar_hidden: &'static str,
    /// The reason, here and below.
    pub no_video: One,
    pub video_cut: One,
    pub video_rescued: &'static str,

    // Tray
    pub record_video: &'static str,
    pub stop_recording: &'static str,
    pub smooth_video: &'static str,
    /// The shortcut.
    pub tray_recording: One,
    pub capture: &'static str,
    pub change_shortcut: &'static str,
    pub choose_language: &'static str,
    pub like_windows: &'static str,
    pub start_with_windows: &'static str,
    pub exit: &'static str,
    /// The shortcut.
    pub tray: One,
    pub tray_with_recent: One,
    pub ready: One,
    /// The new version, here and below.
    pub update_to: One,
    pub update_ready: One,
    pub updating: One,
    pub updated: One,
    /// The version it has.
    pub up_to_date: One,
    pub update_failed: &'static str,
    pub update_damaged: &'static str,
    pub check_updates: &'static str,
    pub no_capture: &'static str,
    pub no_copy: &'static str,
    pub no_open: &'static str,

    // Choosing a shortcut
    pub press_shortcut: &'static str,
    /// The current shortcut.
    pub esc_keeps: One,
    pub esc_cancels: &'static str,
    pub add_modifier: &'static str,
    pub shortcut_taken: One,
    /// The wanted shortcut and the stand-in.
    pub using_other: Two,
    /// The wanted shortcut.
    pub using_none: One,
    /// PrtSc opens the Snipping Tool: the menu entry, the box to tick in setup, and the message
    /// with the stand-in.
    pub take_prtsc: &'static str,
    pub prtsc_for_us: &'static str,
    pub prtsc_not_ours: One,
    pub key_space: &'static str,
    /// Its number.
    pub key_other: One,

    // Setup: version, folder
    pub install: Two,
    pub data_comes: &'static str,
    /// The version.
    pub renamed: One,
    pub update: One,
    /// From, to.
    pub update_from: Two,
    /// The version.
    pub again: One,
    /// The installed version, this one.
    pub go_back: Two,
    pub data_stays: &'static str,
    /// The reason, here and below.
    pub setup_unreadable: One,
    pub install_failed: One,
    /// The old folder, the reason.
    pub data_failed: Two,
    pub start_failed: One,
    pub register_failed: &'static str,
    pub shortcut_info: &'static str,
    pub not_installed: &'static str,
    pub uninstall: &'static str,
    pub erase: &'static str,
    /// The file, the reason.
    pub delete_failed: Two,
    pub uninstalled: &'static str,
    pub still_running: &'static str,
    pub no_folder: One,
}

impl Texts {
    pub fn tool(&self, t: Tool) -> &'static str {
        self.tools[t as usize]
    }
    pub fn kinds(&self, t: Tool) -> &[&'static str] {
        match t {
            Tool::Arrow | Tool::Curve => &self.arrows,
            Tool::Shape => &self.shapes,
            _ => &[],
        }
    }
    pub fn fills(&self, t: Tool) -> &[&'static str] {
        match t {
            Tool::Shape => &self.shape_fills,
            Tool::Text => &self.text_fills,
            _ => &[],
        }
    }
    /// What the width of this tool is called.
    pub fn width_of(&self, t: Tool) -> &'static str {
        match t {
            Tool::Text | Tool::Step => self.size,
            _ => self.width,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_windows() {
        assert_eq!(Lang::from_windows(0x0419), Lang::Russian);
        assert_eq!(Lang::from_windows(0x0819), Lang::Russian, "Moldova");
        assert_eq!(Lang::from_windows(0x0409), Lang::English);
        assert_eq!(Lang::from_windows(0x0407), Lang::English, "no German yet");
        for l in LANGS {
            assert_eq!(Lang::from_code(l.code()), Some(l));
        }
    }
}
