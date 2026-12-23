#import <AppKit/AppKit.h>
#import <objc/runtime.h>

#include "bridge.h"

// Blood's own thread-safe door into a window's event queue.
extern uint64_t blood_ui_post_event(uint64_t host, uint64_t kind, uint64_t mods, int64_t a, int64_t b);

enum { EV_MOVE = 3, EV_DOWN = 4, EV_UP = 5, EV_KEY = 7 };
enum { MOD_CMD = 1, MOD_SHIFT = 2, RIGHT_BUTTON = 1 << 16 };

static const CGFloat BAR_H = 48.0;
static const CGFloat LIGHTS_X = 16.0;

static uint64_t g_host = 0;
static __weak NSWindow *g_window = nil;
static __weak NSView *g_view = nil;
static NSEvent *g_press = nil;
static id g_monitor = nil;

static void post_at(uint64_t kind, uint64_t mods, NSPoint in_window) {
    NSView *view = g_view;
    if (!view) return;
    NSPoint p = [view convertPoint:in_window fromView:nil];
    (void)blood_ui_post_event(g_host, kind, mods, llround(p.x * 16.0), llround(p.y * 16.0));
}

@interface ViyalBridge : NSObject <NSDraggingSource, NSMenuItemValidation>
@property(nonatomic) NSInteger picked;
@end

static ViyalBridge *g_bridge = nil;

@implementation ViyalBridge

// Menus. An app item's name is its `representedObject`.
- (void)command:(NSMenuItem *)item { viyal_push(VIYAL_MENU, [item.representedObject UTF8String]); }

// Edit items act on whatever has the keyboard, so they go in as the keys they stand for.
- (void)editKey:(NSMenuItem *)item {
    uint64_t mods = MOD_CMD;
    if (item.keyEquivalentModifierMask & NSEventModifierFlagShift) mods |= MOD_SHIFT;
    (void)blood_ui_post_event(g_host, EV_KEY, mods, [item.keyEquivalent.lowercaseString characterAtIndex:0], 0);
}

- (void)pick:(NSMenuItem *)item { self.picked = item.tag; }
- (BOOL)validateMenuItem:(NSMenuItem *)item { (void)item; return YES; }

// Look.
- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object change:(NSDictionary *)change context:(void *)context {
    (void)path; (void)object; (void)change; (void)context;
    viyal_push(VIYAL_LOOK, viyal_is_dark() ? "1" : "0");
}

// Drag out.
- (NSDragOperation)draggingSession:(NSDraggingSession *)session sourceOperationMaskForDraggingContext:(NSDraggingContext)context {
    (void)session; (void)context;
    return NSDragOperationCopy;
}

- (void)draggingSession:(NSDraggingSession *)session endedAtPoint:(NSPoint)point operation:(NSDragOperation)operation {
    (void)session; (void)point;
    viyal_push(VIYAL_DRAG_ENDED, operation == NSDragOperationNone ? "0" : "1");
}

// Traffic lights, centred in the app's own title band.
- (void)placeLights:(NSNotification *)note {
    (void)note;
    NSWindow *w = g_window;
    if (!w || (w.styleMask & NSWindowStyleMaskFullScreen)) return;
    NSButton *close = [w standardWindowButton:NSWindowCloseButton];
    NSButton *mini = [w standardWindowButton:NSWindowMiniaturizeButton];
    NSButton *zoom = [w standardWindowButton:NSWindowZoomButton];
    NSView *band = close.superview.superview;
    if (!close || !mini || !zoom || !band) return;
    CGFloat step = NSMinX(mini.frame) - NSMinX(close.frame);
    NSRect r = band.frame;
    r.size.height = BAR_H;
    r.origin.y = NSHeight(w.frame) - BAR_H;
    band.frame = r;
    CGFloat x = LIGHTS_X;
    for (NSButton *b in @[close, mini, zoom]) {
        [b setFrameOrigin:NSMakePoint(x, (BAR_H - NSHeight(b.frame)) / 2.0)];
        x += step;
    }
}

@end

int32_t viyal_is_dark(void) {
    [NSApplication sharedApplication];
    NSAppearanceName best = [NSApp.effectiveAppearance bestMatchFromAppearancesWithNames:@[NSAppearanceNameAqua, NSAppearanceNameDarkAqua]];
    return [best isEqualToString:NSAppearanceNameDarkAqua];
}

// Drops. The window's view takes these as its dragging-destination methods.
static NSArray<NSURL *> *files_of(id<NSDraggingInfo> info) {
    return [info.draggingPasteboard readObjectsForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}];
}

static NSDragOperation drag_updated(id self, SEL _cmd, id<NSDraggingInfo> info) {
    (void)self; (void)_cmd;
    if (![info.draggingPasteboard canReadObjectForClasses:@[NSURL.class] options:@{NSPasteboardURLReadingFileURLsOnlyKey: @YES}]) return NSDragOperationNone;
    viyal_push(VIYAL_DRAG_OVER, "");
    post_at(EV_MOVE, 0, info.draggingLocation);
    return NSDragOperationCopy;
}

static void drag_exited(id self, SEL _cmd, id<NSDraggingInfo> info) {
    (void)self; (void)_cmd; (void)info;
    viyal_push(VIYAL_DRAG_LEAVE, "");
}

static BOOL drag_prepare(id self, SEL _cmd, id<NSDraggingInfo> info) { (void)self; (void)_cmd; (void)info; return YES; }

static BOOL drag_perform(id self, SEL _cmd, id<NSDraggingInfo> info) {
    (void)self; (void)_cmd;
    NSMutableArray<NSString *> *paths = [NSMutableArray array];
    for (NSURL *u in files_of(info)) if (u.path) [paths addObject:u.path];
    if (paths.count == 0) return NO;
    viyal_push(VIYAL_DROP, [paths componentsJoinedByString:@"\n"].UTF8String);
    return YES;
}

static NSView *find_view(NSView *v, Class c) {
    if ([v isKindOfClass:c]) return v;
    for (NSView *sub in v.subviews) {
        NSView *hit = find_view(sub, c);
        if (hit) return hit;
    }
    return nil;
}

static void add(NSMenu *menu, NSInteger at, NSString *title, NSString *name, NSString *key, NSEventModifierFlags mods) {
    NSMenuItem *it;
    if (title.length == 0) {
        it = [NSMenuItem separatorItem];
    } else {
        it = [[NSMenuItem alloc] initWithTitle:title action:@selector(command:) keyEquivalent:key];
        it.keyEquivalentModifierMask = mods;
        it.target = g_bridge;
        it.representedObject = name;
    }
    if (at < 0) [menu addItem:it]; else [menu insertItem:it atIndex:at];
}

static NSMenu *menu_named(NSString *title) {
    for (NSMenuItem *top in NSApp.mainMenu.itemArray) if ([top.submenu.title isEqualToString:title]) return top.submenu;
    return nil;
}

static void build_menus(void) {
    const NSEventModifierFlags cmd = NSEventModifierFlagCommand, shift = NSEventModifierFlagShift, opt = NSEventModifierFlagOption, ctrl = NSEventModifierFlagControl;
    NSMenu *bar = NSApp.mainMenu;
    if (bar.numberOfItems == 0) return;

    NSMenu *app = [bar itemAtIndex:0].submenu;
    [app insertItem:[[NSMenuItem alloc] initWithTitle:@"About Viyal" action:@selector(orderFrontStandardAboutPanel:) keyEquivalent:@""] atIndex:0];
    add(app, 1, @"Check for Updates…", @"check-updates", @"", 0);
    [app insertItem:[NSMenuItem separatorItem] atIndex:2];

    NSMenu *file = [[NSMenu alloc] initWithTitle:@"File"];
    add(file, -1, @"Import…", @"import", @"o", cmd);
    add(file, -1, @"Browse Iconify…", @"iconify", @"o", cmd | shift);
    add(file, -1, @"Export…", @"export", @"e", cmd);
    add(file, -1, @"", nil, @"", 0);
    add(file, -1, @"New Group", @"new-group", @"n", cmd | opt);
    add(file, -1, @"New Set", @"new-set", @"", 0);
    NSMenuItem *file_item = [[NSMenuItem alloc] init];
    file_item.submenu = file;
    [bar insertItem:file_item atIndex:1];

    NSMenu *edit = menu_named(@"Edit");
    for (NSMenuItem *it in edit.itemArray) {
        if (it.isSeparatorItem || it.keyEquivalent.length == 0) continue;
        it.target = g_bridge;
        it.action = @selector(editKey:);
    }
    add(edit, -1, @"", nil, @"", 0);
    add(edit, -1, @"Copy SVG", @"copy-svg", @"", 0);
    add(edit, -1, @"Copy JSX", @"copy-jsx", @"c", cmd | shift);
    add(edit, -1, @"Move to Trash", @"trash", @"\b", cmd);
    add(edit, -1, @"", nil, @"", 0);
    add(edit, -1, @"Find", @"find", @"f", cmd);

    NSMenu *view = menu_named(@"View");
    add(view, 0, @"Bigger Icons", @"zoom-in", @"=", cmd);
    add(view, 1, @"Smaller Icons", @"zoom-out", @"-", cmd);
    add(view, 2, @"", nil, @"", 0);
    add(view, 3, @"Show Sidebar", @"toggle-sidebar", @"s", cmd | ctrl);
    add(view, 4, @"Show Inspector", @"toggle-inspector", @"i", cmd);
    add(view, 5, @"", nil, @"", 0);
}

void viyal_attach(uint64_t host) {
    @autoreleasepool {
        Class view_class = NSClassFromString(@"UiMetalView");
        NSWindow *window = nil;
        NSView *view = nil;
        for (NSWindow *w in NSApp.windows) {
            view = view_class ? find_view(w.contentView, view_class) : nil;
            if (view) { window = w; break; }
        }
        if (!window) return;
        g_host = host;
        g_window = window;
        g_view = view;
        if (g_bridge) return;
        g_bridge = [[ViyalBridge alloc] init];
        build_menus();

        class_addMethod(view_class, @selector(draggingEntered:), (IMP)drag_updated, "Q@:@");
        class_addMethod(view_class, @selector(draggingUpdated:), (IMP)drag_updated, "Q@:@");
        class_addMethod(view_class, @selector(draggingExited:), (IMP)drag_exited, "v@:@");
        class_addMethod(view_class, @selector(prepareForDragOperation:), (IMP)drag_prepare, "c@:@");
        class_addMethod(view_class, @selector(performDragOperation:), (IMP)drag_perform, "c@:@");
        [view registerForDraggedTypes:@[NSPasteboardTypeFileURL]];

        [NSApp addObserver:g_bridge forKeyPath:@"effectiveAppearance" options:0 context:NULL];

        // The host forwards only left clicks, so right clicks (and Control-clicks) go in by hand.
        NSEventMask mask = NSEventMaskLeftMouseDown | NSEventMaskLeftMouseDragged | NSEventMaskRightMouseDown;
        g_monitor = [NSEvent addLocalMonitorForEventsMatchingMask:mask handler:^NSEvent *(NSEvent *e) {
            if (e.window != g_window) return e;
            BOOL right = e.type == NSEventTypeRightMouseDown || (e.type == NSEventTypeLeftMouseDown && (e.modifierFlags & NSEventModifierFlagControl));
            if (!right) {
                g_press = e;
                return e;
            }
            post_at(EV_DOWN, RIGHT_BUTTON, e.locationInWindow);
            post_at(EV_UP, RIGHT_BUTTON, e.locationInWindow);
            return nil;
        }];

        // Only empty parts of the title band move the window; Viyal asks for that itself.
        window.movable = NO;
        NSNotificationCenter *nc = NSNotificationCenter.defaultCenter;
        for (NSNotificationName n in @[NSWindowDidResizeNotification, NSWindowDidExitFullScreenNotification, NSWindowDidBecomeKeyNotification]) {
            [nc addObserver:g_bridge selector:@selector(placeLights:) name:n object:window];
        }
        [g_bridge placeLights:nil];
    }
}

int32_t viyal_popup(const char *items) {
    @autoreleasepool {
        NSMenu *menu = [[NSMenu alloc] init];
        NSInteger tag = 0;
        for (NSString *line in [@(items) componentsSeparatedByString:@"\n"]) {
            if (line.length == 0) {
                [menu addItem:[NSMenuItem separatorItem]];
            } else {
                NSMenuItem *it = [menu addItemWithTitle:line action:@selector(pick:) keyEquivalent:@""];
                it.target = g_bridge;
                it.tag = tag;
            }
            tag++;
        }
        g_bridge.picked = -1;
        [menu popUpMenuPositioningItem:nil atLocation:NSEvent.mouseLocation inView:nil];
        return (int32_t)g_bridge.picked;
    }
}

int32_t viyal_drag(const char *files, const char *text) {
    @autoreleasepool {
        NSView *view = g_view;
        NSEvent *press = g_press;
        if (!view || !press) return 0;
        NSPoint at = [view convertPoint:press.locationInWindow fromView:nil];
        NSMutableArray<NSDraggingItem *> *items = [NSMutableArray array];
        for (NSString *path in [@(files) componentsSeparatedByString:@"\n"]) {
            if (path.length == 0) continue;
            NSPasteboardItem *board = [[NSPasteboardItem alloc] init];
            [board setString:[NSURL fileURLWithPath:path].absoluteString forType:NSPasteboardTypeFileURL];
            if (items.count == 0 && text[0]) [board setString:@(text) forType:NSPasteboardTypeString];
            NSDraggingItem *item = [[NSDraggingItem alloc] initWithPasteboardWriter:board];
            CGFloat nudge = MIN(items.count, 8) * 3.0;
            [item setDraggingFrame:NSMakeRect(at.x - 24 + nudge, at.y - 24 + nudge, 48, 48) contents:[NSWorkspace.sharedWorkspace iconForFile:path]];
            [items addObject:item];
        }
        if (items.count == 0) return 0;
        NSDraggingSession *session = [view beginDraggingSessionWithItems:items event:press source:g_bridge];
        session.draggingFormation = NSDraggingFormationPile;
        // The drag takes the mouse from here, so the window's own press ends now.
        post_at(EV_UP, 0, press.locationInWindow);
        return 1;
    }
}

void viyal_move_window(void) {
    NSWindow *w = g_window;
    NSEvent *press = g_press;
    if (!w || !press) return;
    w.movable = YES;
    [w performWindowDragWithEvent:press];
    w.movable = NO;
    post_at(EV_UP, 0, press.locationInWindow);
}

void viyal_zoom_window(void) {
    NSWindow *w = g_window;
    NSString *action = [NSUserDefaults.standardUserDefaults stringForKey:@"AppleActionOnDoubleClick"];
    if ([action isEqualToString:@"Minimize"]) [w performMiniaturize:nil];
    else if (![action isEqualToString:@"None"]) [w performZoom:nil];
}
