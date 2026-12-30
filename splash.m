// SPDX-License-Identifier: GPL-2.0-or-later
// What the window shows while there is no desktop: our hills with the gnome, one line on what we are waiting for.
// Linux's own text is there for debugging: View > Show Boot Messages, remembered.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#include <stdatomic.h>
#include <sys/socket.h>
#include <sys/un.h>
#include "splash.h"
#define PREF @"showBootMessages"

@interface Splash : NSView { CALayer *hills; CATextLayer *line; NSProgressIndicator *spin; } - (void)say:(NSString *)s; @end
static Splash *over; static _Atomic bool up; static int asked; // up: the window waits for a desktop

@implementation Splash
- (instancetype)initWithFrame:(NSRect)r { self = [super initWithFrame:r]; self.wantsLayer = YES; self.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable; self.layer.backgroundColor = NSColor.blackColor.CGColor;
    NSImage *i = [[NSImage alloc] initWithContentsOfFile:[NSBundle.mainBundle pathForResource:@"art/hills" ofType:@"svg"]]; i.size = NSMakeSize(1920, 1200); // without an app around win, the "bundle" is the folder win is in
    hills = [CALayer layer]; hills.contents = [i layerContentsForContentsScale:2]; hills.contentsGravity = kCAGravityResizeAspectFill; hills.masksToBounds = YES;
    line = [CATextLayer layer]; line.font = (__bridge CFTypeRef)[NSFont systemFontOfSize:17 weight:NSFontWeightMedium]; line.fontSize = 17; line.alignmentMode = kCAAlignmentCenter; line.contentsScale = 2; line.foregroundColor = NSColor.whiteColor.CGColor;
    [self.layer addSublayer:hills]; [self.layer addSublayer:line];
    spin = [NSProgressIndicator new]; spin.style = NSProgressIndicatorStyleSpinning; spin.appearance = [NSAppearance appearanceNamed:NSAppearanceNameDarkAqua]; spin.frameSize = NSMakeSize(32, 32); [spin startAnimation:nil]; [self addSubview:spin]; return self; }
- (void)layout { [super layout]; [CATransaction begin]; CATransaction.disableActions = YES; NSRect b = self.bounds; CGFloat y = b.size.height * 0.6;
    hills.frame = b; line.frame = CGRectMake(0, y - 44, b.size.width, 24); spin.frameOrigin = NSMakePoint(NSMidX(b) - 16, y); [CATransaction commit]; }
- (NSView *)hitTest:(NSPoint)p { return nil; } // mouse and keys are Linux's all the time
- (void)say:(NSString *)s { line.string = s; self.accessibilityElement = YES; self.accessibilityRole = NSAccessibilityStaticTextRole; self.accessibilityLabel = s; }
@end

static void on_main(void (^b)(void)) { if (NSThread.isMainThread) b(); else dispatch_async(dispatch_get_main_queue(), b); } // while we quit, macOS leaves the main queue waiting
static void say(NSString *s) { on_main(^{ [over say:s]; }); }
void splash_say(const char *s) { if (up) say(@(s)); }
bool splash_up(void) { return up; }
void splash_show(const char *s) {
    if (atomic_exchange(&up, true)) return;
    NSString *t = @(s); on_main(^{
        NSView *v = NSApp.mainWindow.contentView ?: NSApp.windows.firstObject.contentView; int n = ++asked;
        over = [[Splash alloc] initWithFrame:v.bounds]; over.hidden = [NSUserDefaults.standardUserDefaults boolForKey:PREF]; [over say:t]; [v addSubview:over]; [v.window invalidateCursorRectsForView:v]; // whose pointer it is
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 40 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ if (up && n == asked) say(@"This is taking longer than usual. View > Show Boot Messages shows what Linux is doing"); }); }); }
void splash_lift(void) {
    if (!atomic_exchange(&up, false)) return;
    dispatch_async(dispatch_get_main_queue(), ^{ Splash *o = over; over = nil; [o.window invalidateCursorRectsForView:o.superview]; // gone afterwards: a layer above would cost power
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext *c) { c.duration = 0.35; o.animator.alphaValue = 0; } completionHandler:^{ [o removeFromSuperview]; }]; }); }
// A text screen is black nearly everywhere, a desktop is not. 64 points of the picture.
bool splash_desktop(const void *p, size_t row, int w, int h) { int lit = 0;
    for (int i = 0; i < 64; i++) { const uint8_t *q = (const uint8_t *)p + row * (h * (2 * (i / 8) + 1) / 16) + 4 * (w * (2 * (i % 8) + 1) / 16); lit += q[0] + q[1] + q[2] > 24; }
    return lit >= 40; }

// Quit, or closing the window: Linux's programs are asked to close (quit.js), they ask about unsaved work, and then Linux shuts down; that ends us (krun_vmm_run_and_exit).
// The Mac's own log-out is refused meanwhile: the questions have to be answered first.
static void ssh(NSString *cmd, void (^then)(bool ok)) { NSTask *t = [NSTask new]; t.launchPath = [NSBundle.mainBundle pathForResource:@"ssh" ofType:@"sh"]; t.arguments = @[cmd];
    t.terminationHandler = ^(NSTask *x) { bool ok = x.terminationStatus == 0; dispatch_async(dispatch_get_main_queue(), ^{ then(ok); }); }; [t launch]; }
static void force(CFTimeInterval end) { // Linux may still be starting: 15 s to reach it, then 60 s for it to finish
    ssh(@"sudo poweroff", ^(bool ok) { if (!ok && CACurrentMediaTime() < end) { dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{ force(end); }); return; }
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, ok ? 60 * NSEC_PER_SEC : 0), dispatch_get_main_queue(), ^{ fprintf(stderr, "Linux did not %s, closing anyway\n", ok ? "finish" : "answer"); exit(1); }); }); }
// "Gnomac Settings", here or in Linux, is a word for the app, which listens on vm/open.sock. No Gnomac beside us (plain Gnomac Next): no button, no menu item
static NSString *gnomac(void) { return [NSBundle.mainBundle pathForAuxiliaryExecutable:@"Gnomac"]; }
static bool ask(void) { struct sockaddr_un a = {.sun_family = AF_UNIX, .sun_path = "vm/open.sock"}; int s = socket(AF_UNIX, SOCK_STREAM, 0), on = 1; setsockopt(s, SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on);
    bool ok = !connect(s, (struct sockaddr *)&a, sizeof a) && write(s, "settings", 8) == 8; close(s); return ok; }
static void ask_until(CFTimeInterval end) { if (ask() || CACurrentMediaTime() > end) return; dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 5), dispatch_get_main_queue(), ^{ ask_until(end); }); }
static void launch(void) { NSTask *t = [NSTask new]; t.launchPath = @"/usr/bin/open"; NSString *me = NSBundle.mainBundle.bundlePath; bool quiet = getenv("GNOMAC_BACKGROUND");
    t.arguments = quiet ? @[@"-n", @"-g", me] : @[@"-n", me]; // -n: we are the same app to macOS, which would only bring us to the front
    NSMutableDictionary *env = [NSMutableDictionary new]; // it gets ours, but not what start.sh and the app set for this Linux (TITLE, CPUS, FULL); GNOMAC_...: where tests keep their machines
    [NSProcessInfo.processInfo.environment enumerateKeysAndObjectsUsingBlock:^(NSString *k, NSString *v, BOOL *stop) { if ([k hasPrefix:@"GNOMAC_"] || [@[@"HOME", @"USER", @"LOGNAME", @"PATH", @"SHELL", @"TMPDIR", @"LANG"] containsObject:k]) env[k] = v; }];
    t.environment = env; [t launch]; }

@interface Menu : NSObject <NSApplicationDelegate> @end
@implementation Menu
- (void)force { static bool going; if (going) return; going = true; splash_show("Closing your desktop"); say(@"Closing your desktop"); force(CACurrentMediaTime() + 15); }
- (void)still { NSWindow *w = NSApp.windows.firstObject; if (w.attachedSheet) return; NSAlert *a = [NSAlert new]; a.messageText = @"Linux is still open"; a.informativeText = @"A program there may be asking about unsaved work. Shutting down now loses it.";
    [a addButtonWithTitle:@"Go Back"]; [a addButtonWithTitle:@"Shut Down Anyway"].hasDestructiveAction = YES;
    [a beginSheetModalForWindow:w completionHandler:^(NSModalResponse r) { if (r == NSAlertSecondButtonReturn) [self force]; }]; }
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)a { static CFTimeInterval last; CFTimeInterval now = CACurrentMediaTime();
    if (up) [self force]; // no desktop, nothing to save
    else if (last && now - last < 30) [self still];
    else { last = now; ssh(@"gnomac-quit", ^(bool ok) { if (!ok) [self still]; }); }
    return NSTerminateCancel; }
- (void)settings:(id)s { static CFTimeInterval end; CFTimeInterval now = CACurrentMediaTime(); if (ask() || now < end) return; end = now + 20; // the app takes a moment to listen
    bool runs = false; for (NSRunningApplication *a in [NSRunningApplication runningApplicationsWithBundleIdentifier:NSBundle.mainBundle.bundleIdentifier]) runs |= [a.executableURL.lastPathComponent isEqual:@"Gnomac"];
    if (!runs) launch(); ask_until(end); }
- (void)licences:(id)s { [NSWorkspace.sharedWorkspace openURL:[NSBundle.mainBundle.resourceURL URLByAppendingPathComponent:@"licences"]]; }
- (void)boot:(NSMenuItem *)i { NSUserDefaults *d = NSUserDefaults.standardUserDefaults; bool on = ![d boolForKey:PREF]; [d setBool:on forKey:PREF]; over.hidden = on; }
- (BOOL)validateMenuItem:(NSMenuItem *)i { if (i.action == @selector(boot:)) i.state = [NSUserDefaults.standardUserDefaults boolForKey:PREF]; return YES; }
@end
static Menu *m; static NSButton *gear;
void splash_toggle(void) { [m boot:nil]; }
void splash_settings(void) { [gear performClick:nil]; }
void splash_button(NSWindow *w) { if (!gnomac()) return; // in the title bar, which in full screen comes down at the top
    gear = [NSButton buttonWithImage:[NSImage imageWithSystemSymbolName:@"gearshape" accessibilityDescription:nil] target:m action:@selector(settings:)]; gear.bordered = NO; gear.refusesFirstResponder = YES; // the keys stay Linux's
    gear.toolTip = gear.accessibilityLabel = @"Gnomac Settings"; gear.frameSize = NSMakeSize(36, 28);
    NSTitlebarAccessoryViewController *c = [NSTitlebarAccessoryViewController new]; c.view = gear; c.layoutAttribute = NSLayoutAttributeRight; [w addTitlebarAccessoryViewController:c]; }
void splash_menu(void) { NSWindow.allowsAutomaticWindowTabbing = NO; m = [Menu new]; NSMenu *bar = [NSMenu new], *app = [NSMenu new], *view = [[NSMenu alloc] initWithTitle:@"View"]; // no shortcuts: the keys are Linux's
    if (gnomac()) { [app addItemWithTitle:@"Gnomac Settings…" action:@selector(settings:) keyEquivalent:@""].target = m; [app addItem:NSMenuItem.separatorItem]; }
    NSString *name = [NSBundle.mainBundle objectForInfoDictionaryKey:@"CFBundleName"] ?: @"Gnomac Next"; [app addItemWithTitle:[@"About " stringByAppendingString:name] action:@selector(orderFrontStandardAboutPanel:) keyEquivalent:@""]; [app addItemWithTitle:@"Licences" action:@selector(licences:) keyEquivalent:@""].target = m; [app addItem:NSMenuItem.separatorItem];
    [app addItemWithTitle:@"Hide" action:@selector(hide:) keyEquivalent:@""]; [app addItem:NSMenuItem.separatorItem]; [app addItemWithTitle:@"Shut Down Linux and Quit" action:@selector(terminate:) keyEquivalent:@""]; NSApp.delegate = m;
    [view addItemWithTitle:@"Enter Full Screen" action:@selector(toggleFullScreen:) keyEquivalent:@"f"].keyEquivalentModifierMask = NSEventModifierFlagControl | NSEventModifierFlagOption | NSEventModifierFlagCommand; [view addItem:NSMenuItem.separatorItem];
    [view addItemWithTitle:@"Show Boot Messages" action:@selector(boot:) keyEquivalent:@""].target = m;
    for (NSMenu *x in @[app, view]) { NSMenuItem *i = [NSMenuItem new]; i.submenu = x; [bar addItem:i]; } NSApp.mainMenu = bar; }
