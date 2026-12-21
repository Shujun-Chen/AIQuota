// Minimal AppKit / WebKit bridge for the AIQuota menu bar app.
// All quota logic lives in Go + the Rust CLI; this file only owns the status
// item, the panel window and a WKWebView pointed at the local Go server.

#import <Cocoa/Cocoa.h>
#import <WebKit/WebKit.h>
#import "bridge.h"

@interface AIQuotaDelegate : NSObject <NSApplicationDelegate, NSWindowDelegate>
@property (strong) NSStatusItem *statusItem;
@property (strong) NSWindow *window;
@property (strong) WKWebView *webView;
@property (assign) int port;
@property (strong) NSTimer *timer;
@end

static AIQuotaDelegate *gDelegate = nil;

static NSColor *colorFromHex(NSString *hex) {
    if (hex.length != 7 || ![hex hasPrefix:@"#"]) return [NSColor secondaryLabelColor];
    unsigned int value = 0;
    [[NSScanner scannerWithString:[hex substringFromIndex:1]] scanHexInt:&value];
    return [NSColor colorWithSRGBRed:((value >> 16) & 0xFF) / 255.0
                               green:((value >> 8) & 0xFF) / 255.0
                                blue:(value & 0xFF) / 255.0
                               alpha:1.0];
}

@implementation AIQuotaDelegate

- (void)applicationDidFinishLaunching:(NSNotification *)note {
    (void)note;
    [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];

    self.statusItem = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];

    self.statusItem.button.target = self;
    self.statusItem.button.action = @selector(togglePanel:);

    [self updateTitle];
    self.timer = [NSTimer scheduledTimerWithTimeInterval:5.0
                                                  target:self
                                                selector:@selector(updateTitle)
                                                userInfo:nil
                                                 repeats:YES];

    NSRect frame = NSMakeRect(0, 0, 380, 560);
    self.window = [[NSWindow alloc] initWithContentRect:frame
                                              styleMask:(NSWindowStyleMaskTitled | NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable)
                                                backing:NSBackingStoreBuffered
                                                  defer:NO];
    self.window.title = @"AIQuota";
    self.window.releasedWhenClosed = NO;
    self.window.delegate = self;

    WKWebViewConfiguration *config = [[WKWebViewConfiguration alloc] init];
    self.webView = [[WKWebView alloc] initWithFrame:frame configuration:config];
    self.window.contentView = self.webView;
    self.window.contentMinSize = NSMakeSize(320, 400);
}

- (void)updateTitle {
    char *titleC = aiquotaMenuTitle();
    char *colorC = aiquotaMenuColorHex();
    NSString *title = titleC ? [NSString stringWithUTF8String:titleC] : @"—";
    NSString *hex = colorC ? [NSString stringWithUTF8String:colorC] : @"#8E8E93";
    free(titleC);
    free(colorC);

    NSFont *font = [NSFont monospacedDigitSystemFontOfSize:12 weight:NSFontWeightSemibold];
    NSDictionary *attrs = @{
        NSFontAttributeName: font,
        NSForegroundColorAttributeName: colorFromHex(hex),
    };
    self.statusItem.button.attributedTitle = [[NSAttributedString alloc] initWithString:title attributes:attrs];
    self.statusItem.button.toolTip = [NSString stringWithFormat:@"AI 余量最低 %@", title];
}

- (void)togglePanel:(id)sender {
    (void)sender;
    if (self.window.isVisible) {
        [self.window orderOut:nil];
        return;
    }
    NSString *urlString = [NSString stringWithFormat:@"http://127.0.0.1:%d/", self.port];
    [self.webView loadRequest:[NSURLRequest requestWithURL:[NSURL URLWithString:urlString]]];
    [NSApp activateIgnoringOtherApps:YES];
    [self.window center];
    [self.window makeKeyAndOrderFront:nil];
}

- (BOOL)windowShouldClose:(id)sender {
    (void)sender;
    [self.window orderOut:nil];
    return NO;
}

- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)sender {
    (void)sender;
    return NO;
}

@end

void run_menu_bar(int port) {
    @autoreleasepool {
        NSApplication *app = [NSApplication sharedApplication];
        gDelegate = [[AIQuotaDelegate alloc] init];
        gDelegate.port = port;
        [app setDelegate:gDelegate];
        [app run];
    }
}
