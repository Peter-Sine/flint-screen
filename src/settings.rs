//! Settings live in `FlintScreen.ini` next to the program, so the folder can be moved or deleted whole.

use crate::lang::{Lang, Texts};
use crate::model::*;
use crate::update::Version;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hotkey {
    /// MOD_ALT 1, MOD_CONTROL 2, MOD_SHIFT 4, MOD_WIN 8
    pub mods: u32,
    pub key: u32,
}

pub const PRINT_SCREEN: u32 = 0x2c;

impl Hotkey {
    pub fn name(self, tx: &Texts) -> String {
        let mut s = String::new();
        for (bit, n) in [(8, "Win+"), (2, "Ctrl+"), (1, "Alt+"), (4, "Shift+")] {
            if self.mods & bit != 0 {
                s += n;
            }
        }
        s + &match self.key {
            PRINT_SCREEN => "PrtSc".to_string(),
            0x70..=0x87 => format!("F{}", self.key - 0x6f),
            0x30..=0x39 | 0x41..=0x5a => char::from(self.key as u8).to_string(),
            0x20 => tx.key_space.into(),
            0x2d => "Insert".into(),
            0x13 => "Pause".into(),
            0x91 => "Scroll Lock".into(),
            k => (tx.key_other)(&k.to_string()),
        }
    }
    /// Plain letters would be stolen from every other program.
    pub fn allowed(self) -> bool {
        let special = matches!(self.key, PRINT_SCREEN | 0x13 | 0x91 | 0x70..=0x87);
        let modifier = matches!(self.key, 0x10..=0x12 | 0x5b | 0x5c | 0xa0..=0xa5);
        !modifier && self.key != 0 && (special || self.mods & !4 != 0)
    }
}

#[derive(Clone, Debug)]
pub struct Settings {
    pub hotkey: Hotkey,
    pub styles: Styles,
    /// How many screenshots to keep for later. None at 0.
    pub recent: usize,
    /// The chosen language, or none to follow Windows.
    pub lang: Option<Lang>,
    /// Look for a new version once a day.
    pub updates: bool,
    /// The version there was a message about already.
    pub offered: Option<Version>,
    /// There was a message about PrtSc opening the Snipping Tool already.
    pub told_prtsc: bool,
    /// Videos have the computer's sound, and 60 pictures a second instead of 30.
    pub sound: bool,
    pub smooth: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            hotkey: Hotkey {
                mods: 0,
                key: PRINT_SCREEN,
            },
            styles: Styles::default(),
            recent: 50,
            lang: None,
            updates: true,
            offered: None,
            told_prtsc: false,
            sound: true,
            smooth: false,
        }
    }
}

pub const INI: &str = "FlintScreen.ini";

fn file() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name(INI))
}

impl Settings {
    pub fn load() -> Settings {
        file().map_or_else(Settings::default, |f| Settings::read(&f))
    }
    pub fn read(file: &Path) -> Settings {
        let text = std::fs::read_to_string(file);
        text.map_or_else(|_| Settings::default(), |t| Settings::parse(&t))
    }
    pub fn texts(&self) -> &'static Texts {
        self.lang.unwrap_or_else(Lang::of_windows).texts()
    }
    pub fn save(&self) {
        if let Some(f) = file() {
            // Nothing useful to do when the folder is read-only: the defaults still work
            let _ = std::fs::write(f, self.text());
        }
    }

    fn text(&self) -> String {
        let mut s = format!(
            "hotkey = {} {}\nrecent = {}\nlanguage = {}\nupdates = {}\nsound = {}\nvideo = {}\n",
            self.hotkey.mods,
            self.hotkey.key,
            self.recent,
            self.lang.map_or("windows", Lang::code),
            if self.updates { "on" } else { "off" },
            if self.sound { "on" } else { "off" },
            if self.smooth { 60 } else { 30 },
        );
        if let Some(v) = self.offered {
            s += &format!("offered = {v}\n");
        }
        if self.told_prtsc {
            s += "snipping = told\n";
        }
        for t in TOOLS.into_iter().filter(|t| t.has(Prop::Color)) {
            let q = self.styles.get(t);
            s += &format!(
                "{} = {} {} {} {} {} {:06x}\n",
                t.id(),
                q.kind,
                q.line,
                q.fill,
                q.width,
                q.opacity,
                q.color
            );
        }
        s
    }
    /// Anything missing or out of range keeps its default.
    fn parse(text: &str) -> Settings {
        let mut out = Settings::default();
        for (name, v) in text.lines().filter_map(|l| l.split_once('=')) {
            let v: Vec<&str> = v.split_whitespace().collect();
            let num = |i: usize| (v.get(i)?.parse::<f32>().ok()).filter(|n| n.is_finite());
            if name.trim() == "hotkey" {
                if let (Some(m), Some(k)) = (num(0), num(1)) {
                    let h = Hotkey {
                        mods: m as u32 & 15,
                        key: k as u32,
                    };
                    if h.allowed() {
                        out.hotkey = h;
                    }
                }
            } else if name.trim() == "recent" {
                if let Some(n) = num(0) {
                    out.recent = n.clamp(0.0, 1000.0) as usize;
                }
            } else if name.trim() == "language" {
                out.lang = v.first().and_then(|s| Lang::from_code(s));
            } else if name.trim() == "updates" {
                out.updates = v.first() != Some(&"off");
            } else if name.trim() == "sound" {
                out.sound = v.first() != Some(&"off");
            } else if name.trim() == "video" {
                out.smooth = num(0) == Some(60.0);
            } else if name.trim() == "snipping" {
                out.told_prtsc = v.first() == Some(&"told");
            } else if name.trim() == "offered" {
                out.offered = v.first().and_then(|s| Version::parse(s));
            } else if let Some(t) = TOOLS.into_iter().find(|t| t.id() == name.trim()) {
                let color = v.get(5).and_then(|s| u32::from_str_radix(s, 16).ok());
                let (Some(kind), Some(line), Some(fill)) = (num(0), num(1), num(2)) else {
                    continue;
                };
                let (Some(width), Some(opacity), Some(color)) = (num(3), num(4), color) else {
                    continue;
                };
                let s = Style {
                    kind: kind as usize,
                    line: line as usize,
                    fill: fill as usize,
                    width: width.clamp(2.0, 24.0),
                    opacity: opacity.clamp(0.1, 1.0),
                    color,
                };
                if s.fits(t) {
                    *out.styles.get_mut(t) = s;
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_a_round_trip_and_nonsense() {
        let mut s = Settings {
            hotkey: Hotkey { mods: 6, key: 0x53 },
            recent: 7,
            lang: Some(Lang::Russian),
            updates: false,
            offered: Version::parse("0.6.0"),
            told_prtsc: true,
            sound: false,
            smooth: true,
            ..Settings::default()
        };
        s.styles.get_mut(Tool::Shape).kind = 4;
        s.styles.get_mut(Tool::Arrow).opacity = 0.35;
        let t = Settings::parse(&s.text());
        assert_eq!(t.text(), s.text());
        assert_eq!(t.lang, Some(Lang::Russian));
        assert!(!t.updates && t.offered == s.offered && t.offered.is_some());
        assert!(t.told_prtsc && !Settings::parse("").told_prtsc);
        assert!(Settings::parse("").updates);
        assert!(!t.sound && t.smooth);
        assert!(Settings::parse("").sound && !Settings::parse("video = x").smooth);
        assert_eq!(Settings::parse("language = windows").lang, None);
        assert_eq!(Settings::parse("language = xx").lang, None);
        let bad = "recent = -5\nrecent = many\nhotkey = 0 65\nArrow = 99 0 0 7 1 e5322d\nShape = x\nCurve = 1 1 0 NaN 1 e5322d\n==";
        let t = Settings::parse(bad);
        assert_eq!(t.hotkey, Settings::default().hotkey);
        assert_eq!(t.recent, 0);
        assert_eq!(Settings::parse("").recent, 50);
        assert_eq!(t.styles.get(Tool::Arrow).kind, 0);
        assert!(t.styles.get(Tool::Curve).width.is_finite());
    }

    #[test]
    fn hotkey_names() {
        let h = |mods, key| Hotkey { mods, key }.name(Lang::English.texts());
        assert_eq!(h(0, PRINT_SCREEN), "PrtSc");
        assert_eq!(h(6, 0x53), "Ctrl+Shift+S");
        assert_eq!(h(0, 0x7b), "F12");
    }
}
