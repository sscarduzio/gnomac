// What the window shows while there is no desktop: our hills with the gnome, one line on what we are waiting for.
// Linux's own text is there for debugging: View > Show Boot Messages, remembered.
#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>
#include <stdatomic.h>
#include "splash.h"
#define PREF @"showBootMessages"

@interface Splash : NSView { CALayer *hills; CATextLayer *line; NSProgressIndicator *spin; } - (void)say:(NSString *)s; @end
static Splash *over; static _Atomic bool up; static int asked; // up: the window waits for a desktop

@implementation Splash
- (instancetype)initWithFrame:(NSRect)r { self = [super initWithFrame:r]; self.wantsLayer = YES; self.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable; self.layer.backgroundColor = NSColor.blackColor.CGColor;
    NSImage *i = [[NSImage alloc] initWithContentsOfFile:@"art/hills.svg"]; i.size = NSMakeSize(1920, 1200); // run.sh starts us in our folder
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
        over = [[Splash alloc] initWithFrame:v.bounds]; over.hidden = [NSUserDefaults.standardUserDefaults boolForKey:PREF]; [over say:t]; [v addSubview:over];
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 40 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{ if (up && n == asked) say(@"This is taking longer than usual. View > Show Boot Messages shows what Linux is doing"); }); }); }
void splash_lift(void) {
    if (!atomic_exchange(&up, false)) return;
    dispatch_async(dispatch_get_main_queue(), ^{ Splash *o = over; over = nil; // gone afterwards: a layer above would cost power
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext *c) { c.duration = 0.35; o.animator.alphaValue = 0; } completionHandler:^{ [o removeFromSuperview]; }]; }); }
// A text screen is black nearly everywhere, a desktop is not. 64 points of the picture.
bool splash_desktop(const void *p, size_t row, int w, int h) { int lit = 0;
    for (int i = 0; i < 64; i++) { const uint8_t *q = (const uint8_t *)p + row * (h * (2 * (i / 8) + 1) / 16) + 4 * (w * (2 * (i % 8) + 1) / 16); lit += q[0] + q[1] + q[2] > 24; }
    return lit >= 40; }

// Quit, or closing the window: Linux shuts down, and that ends us (krun_vmm_run_and_exit). A Mac logging out waits for it.
@interface Menu : NSObject <NSApplicationDelegate> @end
@implementation Menu
- (NSApplicationTerminateReply)applicationShouldTerminate:(NSApplication *)a { static bool going; if (going) return NSTerminateLater; going = true;
    splash_show("Closing your desktop"); say(@"Closing your desktop");
    [NSThread detachNewThreadWithBlock:^{ bool told = false; // Linux may still be starting: 15 s to reach it, then 60 s for it to finish
        for (CFTimeInterval end = CACurrentMediaTime() + 15; !told && CACurrentMediaTime() < end;) { NSTask *t = [NSTask new]; t.launchPath = @"./ssh.sh"; t.arguments = @[@"sudo poweroff"]; [t launch]; [t waitUntilExit]; told = t.terminationStatus == 0; if (!told) sleep(1); }
        if (told) sleep(60); fprintf(stderr, "Linux did not %s, closing anyway\n", told ? "finish" : "answer"); exit(1); }];
    return NSTerminateLater; }
- (void)boot:(NSMenuItem *)i { NSUserDefaults *d = NSUserDefaults.standardUserDefaults; bool on = ![d boolForKey:PREF]; [d setBool:on forKey:PREF]; over.hidden = on; }
- (BOOL)validateMenuItem:(NSMenuItem *)i { i.state = [NSUserDefaults.standardUserDefaults boolForKey:PREF]; return YES; }
@end
void splash_toggle(void) { static Menu *m; if (!m) m = [Menu new]; [m boot:nil]; }
void splash_menu(void) { NSWindow.allowsAutomaticWindowTabbing = NO; static Menu *m; m = [Menu new]; NSMenu *bar = [NSMenu new], *app = [NSMenu new], *view = [[NSMenu alloc] initWithTitle:@"View"]; // no shortcuts: the keys are Linux's
    [app addItemWithTitle:@"Hide" action:@selector(hide:) keyEquivalent:@""]; [app addItem:NSMenuItem.separatorItem]; [app addItemWithTitle:@"Shut Down Linux and Quit" action:@selector(terminate:) keyEquivalent:@""]; NSApp.delegate = m;
    [view addItemWithTitle:@"Enter Full Screen" action:@selector(toggleFullScreen:) keyEquivalent:@""]; [view addItem:NSMenuItem.separatorItem];
    [view addItemWithTitle:@"Show Boot Messages" action:@selector(boot:) keyEquivalent:@""].target = m;
    for (NSMenu *x in @[app, view]) { NSMenuItem *i = [NSMenuItem new]; i.submenu = x; [bar addItem:i]; } NSApp.mainMenu = bar; }
