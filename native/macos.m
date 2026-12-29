#import <AppKit/AppKit.h>
#import <Carbon/Carbon.h>
#include <stdio.h>
#include <unistd.h>

// The accessory process owns the menu bar item. It never activates the
// application on a background update.
@interface MuxMenu : NSObject
@property (strong) NSStatusItem *item;
@end

@implementation MuxMenu
- (void)choose:(NSMenuItem *)sender {
    NSScreen *primary = NSScreen.screens.firstObject;
    if ([sender.representedObject isEqualToString:@"recover"] && primary) {
        // AppKit measures from the bottom. The window command uses top-left points.
        NSRect area = primary.visibleFrame;
        printf("recover/%d/%d/%d/%d\n", (int)NSMinX(area),
               (int)(NSMaxY(primary.frame) - NSMaxY(area)),
               (int)area.size.width, (int)area.size.height);
        return;
    }
    puts([sender.representedObject UTF8String]);
}

- (void)update:(NSString *)line {
    NSArray<NSString *> *parts = [line componentsSeparatedByString:@"\t"];
    if (!self.item || parts.count < 4) return;
    self.item.button.title = self.item.button.image ? parts[1] : [@"MR " stringByAppendingString:parts[1]];
    self.item.button.toolTip = parts[3];
    NSMenu *menu = [[NSMenu alloc] initWithTitle:@"MuxRoost"];
    menu.autoenablesItems = NO;
    for (NSUInteger i = 2; i + 1 < parts.count; i += 2) {
        NSMenuItem *entry = [menu addItemWithTitle:parts[i+1] action:@selector(choose:) keyEquivalent:@""];
        entry.target = self;
        entry.enabled = ![parts[i] isEqualToString:@"-"];
        entry.representedObject = parts[i];
    }
    self.item.menu = menu;
}
@end

static OSStatus hotkey(EventHandlerCallRef next, EventRef event, void *context) {
    EventHotKeyID key;
    OSStatus result = GetEventParameter(event, kEventParamDirectObject, typeEventHotKeyID,
                                        NULL, sizeof(key), NULL, &key);
    if (result == noErr && key.signature == 'MxRt') puts(key.id == 1 ? "toggle" : "pin");
    return result;
}

static void bind_shortcuts(int mini, int pin) {
    static const UInt32 codes[] = {
        kVK_ANSI_A,kVK_ANSI_B,kVK_ANSI_C,kVK_ANSI_D,kVK_ANSI_E,kVK_ANSI_F,kVK_ANSI_G,
        kVK_ANSI_H,kVK_ANSI_I,kVK_ANSI_J,kVK_ANSI_K,kVK_ANSI_L,kVK_ANSI_M,kVK_ANSI_N,
        kVK_ANSI_O,kVK_ANSI_P,kVK_ANSI_Q,kVK_ANSI_R,kVK_ANSI_S,kVK_ANSI_T,kVK_ANSI_U,
        kVK_ANSI_V,kVK_ANSI_W,kVK_ANSI_X,kVK_ANSI_Y,kVK_ANSI_Z
    };
    EventTypeSpec spec = {kEventClassKeyboard,kEventHotKeyPressed};
    EventHotKeyRef first = NULL, second = NULL;
    EventTargetRef target = GetApplicationEventTarget();
    if (InstallApplicationEventHandler(hotkey,1,&spec,NULL,NULL) != noErr ||
        RegisterEventHotKey(codes[mini-'A'],controlKey|optionKey,(EventHotKeyID){'MxRt',1},target,0,&first) != noErr ||
        RegisterEventHotKey(codes[pin-'A'],controlKey|optionKey,(EventHotKeyID){'MxRt',2},target,0,&second) != noErr) {
        if (first) UnregisterEventHotKey(first);
        puts("keys Shortcut unavailable. Choose another letter.");
    } else puts("keys Registered with Control + Option (US key positions)");
}

void mux_desktop(int tray, int mini, int pin) {
    @autoreleasepool {
        setvbuf(stdout,NULL,_IOLBF,0);
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyAccessory];
        MuxMenu *menu = [MuxMenu new];
        if (tray) {
            menu.item = [[NSStatusBar systemStatusBar] statusItemWithLength:NSVariableStatusItemLength];
            NSImage *owl = [NSImage imageNamed:@"ShellOwlTemplate"];
            if (owl) {
                owl.template = YES;
                owl.size = NSMakeSize(18, 18);
                menu.item.button.image = owl;
                menu.item.button.imagePosition = NSImageLeft;
            } else {
                menu.item.button.title = @"MR";
            }
            puts("tray Menu bar enabled");
        }
        if (mini) bind_shortcuts(mini,pin);
        dispatch_async(dispatch_get_global_queue(QOS_CLASS_UTILITY,0), ^{
            char *buffer = NULL;
            size_t capacity = 0;
            ssize_t length;
            while ((length = getline(&buffer,&capacity,stdin)) > 0) {
                @autoreleasepool {
                    if (buffer[length-1] == '\n') buffer[length-1] = 0;
                    NSString *line = [NSString stringWithUTF8String:buffer];
                    if (line) dispatch_async(dispatch_get_main_queue(), ^{ [menu update:line]; });
                }
            }
            free(buffer);
            dispatch_async(dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
        });
        [NSApp run];
    }
}

static NSWindow *main_window(void) {
    for (NSWindow *window in NSApp.windows) {
        if (window.canBecomeMainWindow && window.visible) return window;
    }
    return nil;
}

// FullScreenPrimary keeps the window's own fullscreen button working.
static void set_spaces(NSWindow *window, BOOL join) {
    NSWindowCollectionBehavior behavior = window.collectionBehavior;
    behavior &= ~(NSWindowCollectionBehaviorCanJoinAllSpaces | NSWindowCollectionBehaviorFullScreenPrimary);
    behavior |= NSWindowCollectionBehaviorFullScreenAuxiliary |
                (join ? NSWindowCollectionBehaviorCanJoinAllSpaces : NSWindowCollectionBehaviorFullScreenPrimary);
    window.collectionBehavior = behavior;
}

// Let a pinned window float over other applications' fullscreen Spaces. macOS
// only honors this for a window that an accessory application first shows at
// floating level with both behaviors set. FullScreenAuxiliary must then stay
// set. Launch that way, then restore the Dock icon and the requested state.
int mux_join_spaces(int join) {
    static BOOL started = NO, ready = NO, wanted = NO;
    if (!NSThread.isMainThread || !NSApp) return 0;
    NSWindow *window = main_window();
    if (!window) return 0;
    wanted = join != 0;
    if (ready) {
        set_spaces(window, wanted);
        return 1;
    }
    if (started) return 1;
    started = YES;
    set_spaces(window, YES);
    window.level = NSFloatingWindowLevel;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC / 2), dispatch_get_main_queue(), ^{
        ready = YES;
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        // Opened from Finder or the Dock. The policy change can drop focus.
        if (getppid() == 1) [NSApp activateIgnoringOtherApps:YES];
        if (wanted) return;
        set_spaces(window, NO);
        window.level = NSNormalWindowLevel;
    });
    return 1;
}

#import <UserNotifications/UserNotifications.h>

typedef void (*MuxClick)(const char *);

@interface MuxNotices : NSObject <UNUserNotificationCenterDelegate>
@property (copy) NSString *instance;
@property (assign) MuxClick click;
@end

@implementation MuxNotices
- (void)userNotificationCenter:(UNUserNotificationCenter *)center
       willPresentNotification:(UNNotification *)notification
         withCompletionHandler:(void (^)(UNNotificationPresentationOptions))done {
#if __MAC_OS_X_VERSION_MIN_REQUIRED < 110000
    if (@available(macOS 11.0, *)) {
        done(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList);
    } else {
        done(UNNotificationPresentationOptionAlert);
    }
#else
    done(UNNotificationPresentationOptionBanner | UNNotificationPresentationOptionList);
#endif
}

- (void)userNotificationCenter:(UNUserNotificationCenter *)center
 didReceiveNotificationResponse:(UNNotificationResponse *)response
          withCompletionHandler:(void (^)(void))done {
    NSDictionary *info = response.notification.request.content.userInfo;
    if ([response.actionIdentifier isEqualToString:UNNotificationDefaultActionIdentifier] &&
        [self.instance isEqualToString:info[@"instance"]]) {
        self.click([info[@"action"] UTF8String]);
    }
    done();
}
@end

int mux_notify(const char *body, const char *action, MuxClick click) {
    @autoreleasepool {
        if (!NSBundle.mainBundle.bundleIdentifier) return 0;
        NSString *text = [NSString stringWithUTF8String:body];
        NSString *target = [NSString stringWithUTF8String:action];
        dispatch_async(dispatch_get_main_queue(), ^{
            static MuxNotices *delegate;
            UNUserNotificationCenter *center = UNUserNotificationCenter.currentNotificationCenter;
            if (!delegate) {
                delegate = [MuxNotices new];
                delegate.instance = NSUUID.UUID.UUIDString;
                delegate.click = click;
                center.delegate = delegate;
            }
            UNMutableNotificationContent *content = [UNMutableNotificationContent new];
            content.title = @"MuxRoost";
            content.body = text;
            content.userInfo = @{@"instance": delegate.instance, @"action": target};
            [center requestAuthorizationWithOptions:UNAuthorizationOptionAlert
                                  completionHandler:^(BOOL granted, NSError *error) {
                if (!granted) return;
                UNNotificationRequest *request = [UNNotificationRequest
                    requestWithIdentifier:NSUUID.UUID.UUIDString content:content trigger:nil];
                [center addNotificationRequest:request withCompletionHandler:nil];
            }];
        });
        return 1;
    }
}

// With input methods enabled, macOS shows an accent menu instead of repeating
// a held key. A terminal needs key repeat. This default stays in this process.
void mux_enable_key_repeat(void) {
    @autoreleasepool {
        [NSUserDefaults.standardUserDefaults
            registerDefaults:@{@"ApplePressAndHoldEnabled": @NO}];
    }
}

void mux_discard_marked_text(void) {
    if (NSThread.isMainThread) {
        [NSTextInputContext.currentInputContext discardMarkedText];
    }
}
