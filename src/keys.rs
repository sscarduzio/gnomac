//! Cmd as Super while the desktop is the frontmost full-screen window: what to capture (this file) and the macOS side
//! (tap.rs). OrbStack never passes Cmd to Linux and macOS keeps Cmd-Tab, Cmd-Space and Mission Control for itself, so a
//! session event tap (needs the Accessibility permission, granted by the user) takes Cmd chords and sends them to the
//! desktop through key-sink.py in the machine. Everything else keeps going through OrbStack. Control-Option-Esc hands the
//! keyboard back to macOS until the desktop leaves the front; Control-Option-Command-F and Control-Command-Q (lock the Mac) stay Gnomac's.
//! Nothing here logs which keys were pressed: only capture state.

use std::collections::BTreeSet;

pub mod tap;

pub const CMD: u64 = 1 << 20;
pub const ALT: u64 = 1 << 19;
pub const CTRL: u64 = 1 << 18;
const SHIFT: u64 = 1 << 17;
const KEY_LEFTALT: u32 = 56;
const KEY_LEFTMETA: u32 = 125;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ev {
    Key {
        code: u16,
        down: bool,
        flags: u64,
    },
    /// A modifier changed: `code` is the Mac key code of the modifier, `flags` the new modifier state.
    Flags {
        code: u16,
        flags: u64,
    },
}

/// The capture decisions, without macOS: what to swallow and which evdev (code, down) to send to the desktop.
#[derive(Default)]
pub struct Capture {
    sent: BTreeSet<u32>,
    cmd: bool,
    escaped: bool,
}

impl Capture {
    /// `active`: the desktop's window is frontmost and full screen, the setting is on and the helper is connected.
    /// Returns (swallow the Mac event, keys to send to the desktop).
    pub fn event(&mut self, active: bool, ev: Ev) -> (bool, Vec<(u32, bool)>) {
        if !active {
            self.escaped = false; // the desktop left the front: capture again when it is back
            return (false, self.release());
        }
        if self.escaped {
            return (false, vec![]);
        }
        let mut out = vec![];
        match ev {
            Ev::Flags { code: 54 | 55, flags } => {
                let now = flags & CMD != 0;
                if now == self.cmd {
                    return (true, out);
                }
                self.cmd = now;
                if !now {
                    if self.sent.remove(&KEY_LEFTMETA) {
                        out.push((KEY_LEFTMETA, false));
                    } else {
                        // A lone Cmd tap opens the overview, like a lone Option tap (the overlay key here).
                        out.extend([(KEY_LEFTALT, true), (KEY_LEFTALT, false)]);
                    }
                }
                (true, out)
            }
            Ev::Flags { code, flags } => {
                let Some((ev_code, bit)) = modifier(code) else { return (false, out) };
                let down = flags & bit != 0;
                if self.cmd && down {
                    self.super_down(&mut out);
                    self.sent.insert(ev_code);
                    out.push((ev_code, true));
                    (true, out)
                } else if !down && self.sent.remove(&ev_code) {
                    out.push((ev_code, false));
                    (true, out)
                } else {
                    (false, out)
                }
            }
            Ev::Key { code: 53, down: true, flags } if flags & (CTRL | ALT | CMD) == CTRL | ALT => {
                self.escaped = true;
                (true, self.release())
            }
            // Gnomac's own keys for full screen and to lock the Mac, Carbon hot keys (gui/hotkey.rs): macOS must see them
            Ev::Key { code: 3, flags, .. } if flags & (CTRL | ALT | CMD) == CTRL | ALT | CMD => (false, self.release()),
            Ev::Key { code: 12, flags, .. } if flags & (CTRL | ALT | CMD | SHIFT) == CTRL | CMD => (false, self.release()),
            Ev::Key { code, down, .. } => {
                let mapped = evdev(code);
                if self.cmd {
                    if let Some(c) = mapped {
                        self.super_down(&mut out);
                        if down {
                            self.sent.insert(c);
                        } else {
                            self.sent.remove(&c);
                        }
                        out.push((c, down));
                    }
                    (true, out) // an unmapped key with Cmd held goes nowhere rather than to OrbStack
                } else if let Some(c) = mapped.filter(|c| !down && self.sent.remove(c)) {
                    out.push((c, false)); // pressed with Cmd, released after it
                    (true, out)
                } else {
                    (false, out)
                }
            }
        }
    }

    pub fn escaped(&self) -> bool {
        self.escaped
    }

    fn super_down(&mut self, out: &mut Vec<(u32, bool)>) {
        if self.sent.insert(KEY_LEFTMETA) {
            out.push((KEY_LEFTMETA, true));
        }
    }

    /// Key-ups for everything the desktop still has held from us.
    fn release(&mut self) -> Vec<(u32, bool)> {
        self.cmd = false;
        std::mem::take(&mut self.sent).into_iter().map(|c| (c, false)).collect()
    }
}

/// Mac modifier key code -> (evdev code, its flag bit).
fn modifier(code: u16) -> Option<(u32, u64)> {
    Some(match code {
        56 => (42, SHIFT),
        60 => (54, SHIFT),
        59 => (29, CTRL),
        62 => (97, CTRL),
        58 => (56, ALT),
        61 => (100, ALT),
        _ => return None,
    })
}

/// Mac virtual key code (ANSI/ISO position) -> Linux evdev key code.
pub fn evdev(mac: u16) -> Option<u32> {
    const T: &[(u16, u32)] = &[
        (0, 30),
        (1, 31),
        (2, 32),
        (3, 33),
        (4, 35),
        (5, 34),
        (6, 44),
        (7, 45),
        (8, 46),
        (9, 47),
        (10, 86),
        (11, 48),
        (12, 16),
        (13, 17),
        (14, 18),
        (15, 19),
        (16, 21),
        (17, 20),
        (18, 2),
        (19, 3),
        (20, 4),
        (21, 5),
        (22, 7),
        (23, 6),
        (24, 13),
        (25, 10),
        (26, 8),
        (27, 12),
        (28, 9),
        (29, 11),
        (30, 27),
        (31, 24),
        (32, 22),
        (33, 26),
        (34, 23),
        (35, 25),
        (36, 28),
        (37, 38),
        (38, 36),
        (39, 40),
        (40, 37),
        (41, 39),
        (42, 43),
        (43, 51),
        (44, 53),
        (45, 49),
        (46, 50),
        (47, 52),
        (48, 15),
        (49, 57),
        (50, 41),
        (51, 14),
        (53, 1),
        (96, 63),
        (97, 64),
        (98, 65),
        (99, 61),
        (100, 66),
        (101, 67),
        (103, 87),
        (109, 68),
        (111, 88),
        (114, 110),
        (115, 102),
        (116, 104),
        (117, 111),
        (118, 62),
        (119, 107),
        (120, 60),
        (121, 109),
        (122, 59),
        (123, 105),
        (124, 106),
        (125, 108),
        (126, 103),
    ];
    T.iter().find(|(m, _)| *m == mac).map(|(_, e)| *e)
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u16 = 17; // Mac "T" -> evdev 20
    fn cmd(c: &mut Capture, on: bool) -> (bool, Vec<(u32, bool)>) {
        c.event(true, Ev::Flags { code: 55, flags: if on { CMD } else { 0 } })
    }
    fn key(c: &mut Capture, code: u16, down: bool, flags: u64) -> (bool, Vec<(u32, bool)>) {
        c.event(true, Ev::Key { code, down, flags })
    }

    #[test]
    fn evdev_table_invariants() {
        let all: Vec<(u16, u32)> = (0..=127).filter_map(|m| evdev(m).map(|e| (m, e))).collect();
        let evs: std::collections::HashSet<u32> = all.iter().map(|&(_, e)| e).collect();
        assert_eq!(evs.len(), all.len(), "two Mac keys map to one evdev code");
        // no modifiers: Mac 54-63 (Cmd, Shift, Caps, Option, Control, Fn), evdev Ctrl/Shift/Alt/Meta/Caps
        assert!(all.iter().all(|&(m, _)| !(54..=63).contains(&m)), "Mac modifier in the table");
        assert!(evs.iter().all(|e| ![29, 42, 54, 56, 58, 97, 100, 125, 126].contains(e)), "evdev modifier in the table");
        assert_eq!(evdev(T), Some(20));
    }

    #[test]
    fn cmd_chord_becomes_super_chord() {
        let mut c = Capture::default();
        assert_eq!(cmd(&mut c, true), (true, vec![]));
        assert_eq!(key(&mut c, T, true, CMD), (true, vec![(125, true), (20, true)]));
        assert_eq!(key(&mut c, T, false, CMD), (true, vec![(20, false)]));
        assert_eq!(cmd(&mut c, false), (true, vec![(125, false)]));
    }

    #[test]
    fn lone_cmd_tap_opens_overview() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        assert_eq!(cmd(&mut c, false), (true, vec![(56, true), (56, false)]));
    }

    #[test]
    fn keys_without_cmd_pass_to_orbstack() {
        let mut c = Capture::default();
        assert_eq!(key(&mut c, T, true, 0), (false, vec![]));
        assert_eq!(c.event(true, Ev::Flags { code: 56, flags: SHIFT }), (false, vec![]));
    }

    #[test]
    fn key_released_after_cmd_is_released_in_gnome() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        key(&mut c, T, true, CMD);
        assert_eq!(cmd(&mut c, false), (true, vec![(125, false)]));
        assert_eq!(key(&mut c, T, false, 0), (true, vec![(20, false)]));
        assert_eq!(key(&mut c, T, true, 0), (false, vec![]), "next plain T goes through OrbStack again");
    }

    #[test]
    fn modifier_with_cmd_is_forwarded() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        assert_eq!(c.event(true, Ev::Flags { code: 56, flags: CMD | SHIFT }), (true, vec![(125, true), (42, true)]));
        assert_eq!(c.event(true, Ev::Flags { code: 56, flags: CMD }), (true, vec![(42, false)]));
    }

    #[test]
    fn focus_loss_releases_everything_held() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        key(&mut c, T, true, CMD);
        let (swallow, mut out) = c.event(false, Ev::Key { code: T, down: false, flags: 0 });
        out.sort();
        assert!(!swallow);
        assert_eq!(out, vec![(20, false), (125, false)]);
        assert_eq!(cmd(&mut c, false), (true, vec![]), "state was reset: no stray Super or overview");
    }

    #[test]
    fn escape_chord_hands_keyboard_back_until_focus_returns() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        key(&mut c, T, true, CMD);
        let (swallow, mut out) = key(&mut c, 53, true, CTRL | ALT);
        out.sort();
        assert!(swallow && c.escaped());
        assert_eq!(out, vec![(20, false), (125, false)]);
        assert_eq!(cmd(&mut c, true), (false, vec![]), "escaped: Cmd goes to macOS");
        c.event(false, Ev::Flags { code: 55, flags: 0 }); // another app in front
        assert!(!c.escaped());
        assert_eq!(cmd(&mut c, true), (true, vec![]), "GNOME back in front: captured again");
    }

    #[test]
    fn full_screen_key_reaches_gnomac() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        c.event(true, Ev::Flags { code: 59, flags: CMD | CTRL });
        c.event(true, Ev::Flags { code: 58, flags: CMD | CTRL | ALT });
        let (swallow, mut out) = key(&mut c, 3, true, CTRL | ALT | CMD);
        out.sort();
        assert!(!swallow, "macOS gets Control-Option-Command-F");
        assert_eq!(out, vec![(29, false), (56, false), (125, false)], "and Linux is left with nothing held");
        assert_eq!(key(&mut c, 3, false, CTRL | ALT | CMD), (false, vec![]));
        assert_eq!(cmd(&mut c, false), (true, vec![]), "no overview when Cmd is let go");
        assert_eq!(key(&mut c, 3, true, CMD), (false, vec![]));
        cmd(&mut c, true);
        assert!(key(&mut c, 3, true, CMD).0, "Cmd-F alone is still captured");
    }

    #[test]
    fn lock_key_reaches_gnomac() {
        let mut c = Capture::default();
        cmd(&mut c, true);
        c.event(true, Ev::Flags { code: 59, flags: CMD | CTRL });
        let (swallow, mut out) = key(&mut c, 12, true, CTRL | CMD);
        out.sort();
        assert!(!swallow, "macOS gets Control-Command-Q");
        assert_eq!(out, vec![(29, false), (125, false)], "and Linux is left with nothing held");
        cmd(&mut c, false);
        cmd(&mut c, true);
        assert!(key(&mut c, 12, true, CMD).0, "Cmd-Q alone is still captured");
    }

    #[test]
    fn keymap_spot_checks() {
        assert_eq!(evdev(0), Some(30)); // A
        assert_eq!(evdev(48), Some(15)); // Tab
        assert_eq!(evdev(49), Some(57)); // Space
        assert_eq!(evdev(126), Some(103)); // Up
        assert_eq!(evdev(57), None); // Caps Lock: not forwarded
    }
}
