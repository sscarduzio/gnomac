// SPDX-License-Identifier: GPL-2.0-or-later
// In full screen the shortcuts macOS keeps for itself (⌘Space, ⌘Tab, ⌃←, screenshots) go to Linux
#import <AppKit/AppKit.h>
enum { LINUX, MAC, BACK }; // whose a shortcut is meanwhile: lock, full screen and force quit stay the Mac's; ⌃⌥Esc gives it all of them back
static inline int whose(int code, NSUInteger flags) {
    bool ctl = flags & NSEventModifierFlagControl, opt = flags & NSEventModifierFlagOption, cmd = flags & NSEventModifierFlagCommand, shift = flags & NSEventModifierFlagShift;
    if (code == 53 && opt) return ctl && !cmd ? BACK : cmd && !ctl ? MAC : LINUX;
    return ctl && cmd && ((code == 3 && opt) || (code == 12 && !shift)) ? MAC : LINUX; }
void capture_start(NSWindow *w, void (^let_go)(void)); // let_go: Linux gets an "up" for every key it still has down
bool capture_key(NSEvent *e);                          // it was not for Linux
void capture_allow(bool on);                           // the app's switch, CMD_CAPTURE=0 at the start
void capture_ask(bool on);                             // whether it may ask for the permission
void capture_say(void);
