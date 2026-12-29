// SPDX-License-Identifier: GPL-2.0-or-later
// macOS does it: PushSymbolicHotKeyMode, for programs with the Accessibility permission, while they are in front; it ends by itself if we die
#import <Carbon/Carbon.h>
#include "capture.h"
#include "splash.h"
#define ASKED @"askedForShortcuts"
static NSWindow *win; static void (^let_go)(void); static void *token; static bool on, may_ask, back, passing;

static bool front(void) { return NSApp.active && win.keyWindow && win.onActiveSpace && !win.miniaturized && !win.attachedSheet; }
static bool full(void) { return win.styleMask & NSWindowStyleMaskFullScreen; }
void capture_say(void) { fprintf(stderr, "shortcuts: %s (switch %d, allowed %d, front %d, full screen %d, given back %d)\n", token ? "Linux's" : "the Mac's", on, AXIsProcessTrusted(), front(), full(), back); }
static void look(void) {
    if (!front()) back = false;
    bool want = on && !back && !passing && front() && full() && AXIsProcessTrusted(); if (want == (token != NULL)) return;
    if (want) token = PushSymbolicHotKeyMode(kHIHotKeyModeAllDisabledExceptUniversalAccess); else { PopSymbolicHotKeyMode(token); token = NULL; let_go(); }
    capture_say(); }

bool capture_key(NSEvent *e) { int w = token ? whose(e.keyCode, e.modifierFlags) : LINUX; if (w == LINUX) return false;
    if (w == BACK) back = true; else passing = true;
    look();
    if (w == MAC && e.CGEvent) { CGEventPost(kCGSessionEventTap, e.CGEvent); // once more, now that macOS listens
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 2), dispatch_get_main_queue(), ^{ passing = false; look(); }); }
    else { passing = false; look(); }
    return true; }

// once, and never while Linux starts
static void ask(void) { NSUserDefaults *d = NSUserDefaults.standardUserDefaults;
    if (!on || !may_ask || !front() || !full() || AXIsProcessTrusted() || [d boolForKey:ASKED]) return;
    if (splash_up()) { dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 2 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ ask(); }); return; }
    [d setBool:YES forKey:ASKED]; NSAlert *a = [NSAlert new]; a.messageText = @"Should ⌘Space, ⌘Tab and the like go to Linux in full screen?";
    a.informativeText = @"macOS keeps them for itself unless you turn Gnomac on under Privacy & Security → Accessibility. ⌃⌥Esc gives them back to the Mac at any time.\n\nOr use Option as the Super key, which needs no permission: it is in Gnomac's settings.";
    [a addButtonWithTitle:@"Open System Settings"]; [a addButtonWithTitle:@"Not Now"];
    [a beginSheetModalForWindow:win completionHandler:^(NSModalResponse r) { if (r != NSAlertFirstButtonReturn) return;
        AXIsProcessTrustedWithOptions((__bridge CFDictionaryRef)@{(__bridge id)kAXTrustedCheckOptionPrompt: @YES}); // puts us on the list
        [NSWorkspace.sharedWorkspace openURL:[NSURL URLWithString:@"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"]]; }]; }

void capture_allow(bool o) { on = o; look(); }
void capture_ask(bool o) { may_ask = o; }
void capture_start(NSWindow *w, void (^f)(void)) { win = w; let_go = f; NSNotificationCenter *c = NSNotificationCenter.defaultCenter;
    void (^see)(NSNotification *) = ^(NSNotification *n) { dispatch_async(dispatch_get_main_queue(), ^{ look(); }); }; // afterwards: AppKit tells first and changes then
    for (NSNotificationName n in @[NSWindowDidBecomeKeyNotification, NSWindowDidResignKeyNotification, NSWindowDidEnterFullScreenNotification, NSWindowDidExitFullScreenNotification, NSWindowDidMiniaturizeNotification, NSWindowDidEndSheetNotification])
        [c addObserverForName:n object:w queue:nil usingBlock:see];
    for (NSNotificationName n in @[NSApplicationDidBecomeActiveNotification, NSApplicationDidResignActiveNotification]) [c addObserverForName:n object:nil queue:nil usingBlock:see];
    [NSWorkspace.sharedWorkspace.notificationCenter addObserverForName:NSWorkspaceActiveSpaceDidChangeNotification object:nil queue:nil usingBlock:see];
    [c addObserverForName:NSWindowDidEnterFullScreenNotification object:w queue:nil usingBlock:^(NSNotification *n) { dispatch_async(dispatch_get_main_queue(), ^{ ask(); }); }]; }
