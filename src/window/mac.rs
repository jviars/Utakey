//! The Mac's window and menu bar.
//!
//! Everything here runs on the main thread, some of it from within a frame.
//! What makes the window change size must not: macroquad would be told about
//! the new size while it is still drawing. That waits for `later`.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::ptr::NonNull;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool, Imp, NSObject, Sel};
use objc2::encode::{Encoding, RefEncode};
use objc2::{class, define_class, msg_send, sel, ClassType, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::{
    NSAppearance, NSAppearanceCustomization, NSAppearanceNameAqua, NSAppearanceNameDarkAqua, NSApplication, NSColor, NSControlStateValueOff, NSControlStateValueOn, NSEvent, NSEventMask, NSEventModifierFlags, NSEventTrackingRunLoopMode, NSImage, NSMenu,
    NSMenuItem, NSPasteboard, NSView, NSWindow, NSWindowButton, NSWindowStyleMask, NSWindowTitleVisibility,
};
use objc2_foundation::{ns_string, NSArray, NSBundle, NSPoint, NSRange, NSRect, NSRunLoop, NSSize, NSString, NSUserDefaults, NSURL};

use crate::menubar::{Command, Entry, Key, Menu, System};
use crate::i18n::say;

/// from the edge of the window to the first coloured button
const LEFT: f64 = 20.0;
/// the least the window can be made
const LEAST: NSSize = NSSize { width: 760.0, height: 520.0 };

thread_local! {
    static HAND: RefCell<Option<Retained<Hand>>> = const { RefCell::new(None) };
    static ROW: Cell<f64> = const { Cell::new(0.0) };
    /// how far down the app takes the mouse as if for a title bar
    static TOP: Cell<f64> = const { Cell::new(0.0) };
    static HELD: Cell<bool> = const { Cell::new(true) };
    static SHOWN: Cell<f64> = const { Cell::new(1.0) };
    /// from one coloured button to the next, as the system had it
    static APART: Cell<f64> = const { Cell::new(20.0) };
    static DARK: Cell<bool> = const { Cell::new(false) };
    static DRESSED: Cell<bool> = const { Cell::new(false) };
    static CG_SOURCE: Cell<*mut std::ffi::c_void> = const { Cell::new(std::ptr::null_mut()) };
    /// is the icon in the Dock the dark one?
    static WORN: Cell<bool> = const { Cell::new(false) };
    /// frames until the next look at what the Mac is set to
    static NEXT_LOOK: Cell<u8> = const { Cell::new(0) };
    static PICKED: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
    /// what each line of the menus does; its tag is its place in here
    static DOES: RefCell<Vec<Command>> = const { RefCell::new(Vec::new()) };
    static MENUS: RefCell<Vec<Menu>> = const { RefCell::new(Vec::new()) };
    /// what was let go over the window, until somebody asks
    static DROPPED: RefCell<Vec<PathBuf>> = const { RefCell::new(Vec::new()) };
}

define_class!(
    /// what the system calls when something of ours is picked, or due
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UtakeyHand"]
    struct Hand;

    impl Hand {
        #[unsafe(method(picked:))]
        fn picked(&self, item: &NSMenuItem) {
            let does = DOES.with_borrow(|all| all.get(item.tag() as usize).cloned());
            PICKED.with_borrow_mut(|picked| picked.extend(does));
        }

        #[unsafe(method(dress:))]
        fn dress(&self, _: Option<&AnyObject>) {
            if let Some(window) = window() {
                put_on(&window);
            }
        }

        #[unsafe(method(shade:))]
        fn shade(&self, _: Option<&AnyObject>) {
            if let Some(window) = window() {
                tint(&window);
            }
        }
    }
);

impl Hand {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(());
        unsafe { msg_send![super(this), init] }
    }
}

fn hand() -> Option<Retained<Hand>> {
    let mtm = MainThreadMarker::new()?;
    HAND.with_borrow_mut(|hand| Some(hand.get_or_insert_with(|| Hand::new(mtm)).clone()))
}

fn window() -> Option<Retained<NSWindow>> {
    let view = macroquad::miniquad::window::apple_view() as *mut NSView;
    // miniquad keeps its view for as long as the app runs
    unsafe { view.as_ref() }?.window()
}

/// between this frame and the next
fn later(what: Sel) {
    if let Some(hand) = hand() {
        let nothing: Option<&AnyObject> = None;
        let () = unsafe { msg_send![&*hand, performSelector: what, withObject: nothing, afterDelay: 0.0f64] };
    }
}

pub fn dress(row: f32) {
    ROW.set(row as f64);
    later(sel!(dress:));
    take_drops();
}

// ---- what is dropped ----

/// The view of the graphics library takes files, but reads each one from end
/// to end, a gigabyte of piano as well, and leaves out folders. This does it in its place.
fn take_drops() {
    let view = macroquad::miniquad::window::apple_view() as *mut AnyObject;
    // SAFETY: miniquad keeps its view for as long as the app runs
    let Some(takes) = (unsafe { view.as_ref() }).and_then(|view| view.class().instance_method(sel!(performDragOperation:))) else { return };
    let ours: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> Bool = let_go;
    // SAFETY: that is what a function of this name takes and gives
    unsafe { takes.set_implementation(std::mem::transmute::<extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> Bool, Imp>(ours)) };
}

extern "C-unwind" fn let_go(_: &AnyObject, _: Sel, hand: &AnyObject) -> Bool {
    // SAFETY: whatever is dragged comes with a pasteboard
    let board: Retained<NSPasteboard> = unsafe { msg_send![hand, draggingPasteboard] };
    let files = files_on(&board);
    let any = !files.is_empty();
    DROPPED.with_borrow_mut(|dropped| dropped.extend(files));
    Bool::new(any)
}

/// the files and folders on a pasteboard
fn files_on(board: &NSPasteboard) -> Vec<PathBuf> {
    // SAFETY: it is asked for addresses, and those are what it gives
    let found = unsafe { board.readObjectsForClasses_options(&NSArray::from_slice(&[NSURL::class()]), None) };
    let path = |found: Retained<AnyObject>| found.downcast::<NSURL>().ok().filter(|url| url.isFileURL())?.path();
    found.iter().flatten().filter_map(path).map(|path| path.to_string().into()).collect()
}

pub fn dropped() -> Vec<PathBuf> {
    DROPPED.take()
}

// ---- how the window looks ----

fn put_on(window: &NSWindow) {
    let size = window.contentView().map_or(window.frame().size, |v| v.frame().size);
    window.setTitlebarAppearsTransparent(true);
    window.setTitleVisibility(NSWindowTitleVisibility::Hidden);
    tint(window);
    if let Some([first, second, _]) = coloured(window) {
        APART.set(second.frame().origin.x - first.frame().origin.x);
    }
    window.setStyleMask(window.styleMask() | NSWindowStyleMask::FullSizeContentView);
    window.setContentMinSize(LEAST);
    // The picture is as large as before, now with no bar on top. The new size
    // is also what tells macroquad to measure again.
    let was = window.frame();
    let top = was.origin.y + was.size.height;
    let frame = NSRect::new(NSPoint::new(was.origin.x, top - size.height), size);
    // it may have been larger the last time, on another screen
    let room = window.screen().map_or(frame, |screen| screen.visibleFrame());
    window.setFrame_display(within(frame, room), true);
    DRESSED.set(true);
    place(window);
    move_by_the_top();
}

/// a window of this size and in this place, or as near to that as there is room
fn within(frame: NSRect, room: NSRect) -> NSRect {
    let (x, w) = super::along(frame.origin.x, frame.size.width, room.origin.x, room.size.width);
    let (y, h) = super::along(frame.origin.y, frame.size.height, room.origin.y, room.size.height);
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

/// the app has a theme of its own, whatever the rest of the Mac looks like
fn tint(window: &NSWindow) {
    let dark = DARK.get();
    window.setAppearance(NSAppearance::appearanceNamed(unsafe { if dark { NSAppearanceNameDarkAqua } else { NSAppearanceNameAqua } }).as_deref());
    window.setBackgroundColor(Some(&*if dark { NSColor::blackColor() } else { NSColor::whiteColor() }));
}

/// is the Mac itself set to dark?
pub fn dark_outside() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let (light, dark) = unsafe { (NSAppearanceNameAqua, NSAppearanceNameDarkAqua) };
    let nearest = NSApplication::sharedApplication(mtm).effectiveAppearance().bestMatchFromAppearancesWithNames(&NSArray::from_slice(&[light, dark]));
    nearest.is_some_and(|name| *name == *dark)
}

/// The icon in the Dock goes with the Mac while the app is open. Where icons
/// have been given a style of their own in System Settings, the Mac sees to it
/// by itself, open or not.
fn wear_icon() {
    let left = NEXT_LOOK.get();
    NEXT_LOOK.set(left.checked_sub(1).unwrap_or(30));
    if left > 0 {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let has_style = NSUserDefaults::standardUserDefaults().stringForKey(ns_string!("AppleIconAppearanceTheme")).is_some();
    let dark = !has_style && dark_outside();
    if WORN.replace(dark) == dark {
        return;
    }
    let ours = NSBundle::mainBundle().pathForResource_ofType(Some(ns_string!("dark")), Some(ns_string!("icns")));
    let icon = ours.filter(|_| dark).and_then(|path| NSImage::initWithContentsOfFile(mtm.alloc(), &path));
    // without one it is the app's own again
    unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(icon.as_deref()) };
}

pub fn shade(dark: bool) {
    if DARK.replace(dark) != dark && DRESSED.get() {
        later(sel!(shade:));
    }
}

fn coloured(window: &NSWindow) -> Option<[Retained<objc2_app_kit::NSButton>; 3]> {
    let button = |which| window.standardWindowButton(which);
    Some([button(NSWindowButton::CloseButton)?, button(NSWindowButton::MiniaturizeButton)?, button(NSWindowButton::ZoomButton)?])
}

/// The coloured buttons in line with the app's own. The system puts them back
/// whenever the window changes, so this looks every frame and mostly finds
/// nothing to do.
fn place(window: &NSWindow) {
    if !DRESSED.get() || window.styleMask().contains(NSWindowStyleMask::FullScreen) {
        return;
    }
    let Some(all) = coloured(window) else { return };
    // the strip they are in, and what holds that at the top of the window
    let Some(strip) = (unsafe { all[0].superview() }) else { return };
    let Some(holder) = (unsafe { strip.superview() }) else { return };
    let (whole, tall) = (window.frame().size, ROW.get() * 2.0);
    let wanted = NSRect::new(NSPoint::new(0.0, whole.height - tall), NSSize::new(whole.width, tall));
    if holder.frame() != wanted {
        holder.setFrame(wanted);
    }
    for (i, button) in all.iter().enumerate() {
        let at = NSPoint::new(LEFT + APART.get() * i as f64, ((strip.frame().size.height - button.frame().size.height) / 2.0).round());
        if button.frame().origin != at {
            button.setFrameOrigin(at);
        }
    }
    if (holder.alphaValue() - SHOWN.get()).abs() > 0.004 {
        holder.setAlphaValue(SHOWN.get());
    }
}

/// Pressing the free part of the top row moves the window, and twice does
/// what twice on a title bar does on this Mac.
fn move_by_the_top() {
    let block = RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        let pass = event.as_ptr();
        let event = unsafe { event.as_ref() };
        let Some(window) = window() else { return pass };
        let ours = MainThreadMarker::new().and_then(|mtm| event.window(mtm)).is_some_and(|w| *w == *window);
        let at = event.locationInWindow();
        let from_top = window.frame().size.height - at.y;
        let filled = window.styleMask().contains(NSWindowStyleMask::FullScreen);
        if !ours || filled || HELD.get() || from_top > TOP.get() || at.x < lights() as f64 {
            return pass;
        }
        if event.clickCount() == 2 {
            let wish = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleActionOnDoubleClick")).map(|s| s.to_string());
            match wish.as_deref() {
                Some("Minimize") => window.performMiniaturize(None),
                Some("None") => {}
                _ => window.performZoom(None),
            }
        } else {
            if !window.isKeyWindow() {
                window.makeKeyAndOrderFront(None);
            }
            window.performWindowDragWithEvent(event);
        }
        // the app would only wait for a button that never comes up
        std::ptr::null_mut()
    });
    let watching = unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown, &block) };
    // for as long as the app runs
    std::mem::forget(watching);
}

/// the system does all that is done before the page hears of it
pub fn has_hold() -> bool {
    false
}

pub fn edge() -> Option<macroquad::miniquad::CursorIcon> {
    None
}

pub fn outlined() -> bool {
    false
}

pub fn buttons() -> Option<super::Buttons> {
    None
}

pub fn fill_screen(on: bool) {
    macroquad::miniquad::window::set_fullscreen(on);
}

pub fn lights() -> f32 {
    let there = DRESSED.get() && !fills_screen().unwrap_or(false);
    if there { (LEFT + APART.get() * 2.0 + 14.0) as f32 } else { 0.0 }
}

pub fn keep(top: f32, held: bool, shown: f32) {
    TOP.set(top as f64);
    HELD.set(held);
    SHOWN.set(shown as f64);
    wear_icon();
    if let Some(window) = window() {
        place(&window);
    }
}

pub fn in_front() -> bool {
    MainThreadMarker::new().is_none_or(|mtm| NSApplication::sharedApplication(mtm).isActive())
}

pub fn fills_screen() -> Option<bool> {
    window().map(|w| w.styleMask().contains(NSWindowStyleMask::FullScreen))
}

pub fn picked() -> Vec<Command> {
    PICKED.with_borrow_mut(std::mem::take)
}

// ---- the menu bar ----

pub fn show_menus(menus: &[Menu]) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if MENUS.with_borrow(|shown| shown == menus) {
        return;
    }
    // one that is open would close under the mouse
    let tracking = unsafe { NSEventTrackingRunLoopMode };
    if NSRunLoop::currentRunLoop().currentMode().is_some_and(|mode| *mode == *tracking) {
        return;
    }
    let app = NSApplication::sharedApplication(mtm);
    let mut does = Vec::new();
    // Where the menus are the same and only their lines differ, the lines are
    // changed in place: a new bar would flicker.
    let same = MENUS.with_borrow(|shown| shown.len() == menus.len() && shown.iter().zip(menus).all(|(a, b)| a.name == b.name));
    let bar = app.mainMenu().filter(|_| same);
    match bar {
        Some(bar) => {
            for (i, menu) in menus.iter().enumerate() {
                let Some(inside) = bar.itemAtIndex(i as isize).and_then(|item| item.submenu()) else { continue };
                let changed = MENUS.with_borrow(|shown| shown[i] != *menu);
                if changed {
                    inside.removeAllItems();
                }
                fill(&inside, &menu.lines, &mut does, changed, mtm);
            }
        }
        None => {
            let bar = NSMenu::new(mtm);
            for menu in menus {
                let item = NSMenuItem::new(mtm);
                let inside = titled(&menu.name, mtm);
                fill(&inside, &menu.lines, &mut does, true, mtm);
                item.setTitle(&NSString::from_str(&menu.name));
                item.setSubmenu(Some(&inside));
                bar.addItem(&item);
                match menu.id.as_str() {
                    "window" => app.setWindowsMenu(Some(&inside)),
                    "help" => app.setHelpMenu(Some(&inside)),
                    _ => {}
                }
            }
            app.setMainMenu(Some(&bar));
        }
    }
    DOES.set(does);
    MENUS.set(menus.to_vec());
}

fn titled(name: &str, mtm: MainThreadMarker) -> Retained<NSMenu> {
    let menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(name));
    // each line says itself whether it can be picked
    menu.setAutoenablesItems(false);
    menu
}

/// Put `lines` in a menu. Where it already has them, only count what they do,
/// and tell each line its new number.
fn fill(menu: &NSMenu, lines: &[Entry], does: &mut Vec<Command>, afresh: bool, mtm: MainThreadMarker) {
    for (i, line) in lines.iter().enumerate() {
        let old = if afresh { None } else { menu.itemAtIndex(i as isize) };
        match line {
            Entry::Line => {
                if afresh {
                    menu.addItem(&NSMenuItem::separatorItem(mtm));
                }
            }
            Entry::Item { name, does: command, key, ticked, on, .. } => {
                let item = old.unwrap_or_else(|| {
                    let item = item(name, Some(sel!(picked:)), key.as_ref(), mtm);
                    let hand = hand();
                    unsafe { item.setTarget(hand.as_ref().map(|h| &***h as &AnyObject)) };
                    item.setEnabled(*on);
                    item.setState(if *ticked { NSControlStateValueOn } else { NSControlStateValueOff });
                    menu.addItem(&item);
                    item
                });
                item.setTag(does.len() as isize);
                does.push(command.clone());
            }
            Entry::More { name, lines, .. } => match old {
                Some(item) => {
                    if let Some(inside) = item.submenu() {
                        fill(&inside, lines, does, false, mtm);
                    }
                }
                None => {
                    let item = item(name, None, None, mtm);
                    let inside = titled(name, mtm);
                    fill(&inside, lines, does, true, mtm);
                    item.setSubmenu(Some(&inside));
                    item.setEnabled(!lines.is_empty());
                    menu.addItem(&item);
                }
            },
            Entry::System(what) => {
                if afresh {
                    let (name, action, key) = own(*what);
                    // whoever is in front answers these: the window, or the app
                    menu.addItem(&item(name, Some(action), key.as_ref(), mtm));
                }
            }
        }
    }
}

thread_local! {
    /// what the system gave for keeping the screen on, to give back
    static AWAKE: Cell<Option<u32>> = const { Cell::new(None) };
}

#[link(name = "IOKit", kind = "framework")]
extern "C" {
    fn IOPMAssertionCreateWithName(kind: *const NSString, level: u32, name: *const NSString, id: *mut u32) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

pub fn stay_awake(on: bool) {
    const ON: u32 = 255;
    // SAFETY: both words are strings of the system's own kind, `id` is only
    // read if it was written, and each is given back once
    unsafe {
        if let Some(id) = AWAKE.take() {
            IOPMAssertionRelease(id);
        }
        let mut id = 0;
        if on && IOPMAssertionCreateWithName(ns_string!("PreventUserIdleDisplaySleep"), ON, ns_string!("Music is playing"), &mut id) == 0 {
            AWAKE.set(Some(id));
        }
    }
}

/// what the system does by itself
fn own(what: System) -> (&'static str, Sel, Option<Key>) {
    match what {
        System::About => (say("About Utakey"), sel!(orderFrontStandardAboutPanel:), None),
        System::Hide => (say("Hide Utakey"), sel!(hide:), Some(Key::of('h'))),
        System::HideOthers => (say("Hide Others"), sel!(hideOtherApplications:), Some(Key { option: true, ..Key::of('h') })),
        System::ShowAll => (say("Show All"), sel!(unhideAllApplications:), None),
        System::Quit => (say("Quit Utakey"), sel!(terminate:), Some(Key::of('q'))),
        System::Close => (say("Close Window"), sel!(performClose:), Some(Key::of('w'))),
        System::Minimize => (say("Minimize"), sel!(performMiniaturize:), Some(Key::of('m'))),
        System::Zoom => (say("Zoom"), sel!(performZoom:), None),
        System::FullScreen(now) => (if now { say("Exit Full Screen") } else { say("Enter Full Screen") }, sel!(toggleFullScreen:), Some(Key { control: true, ..Key::of('f') })),
        System::Front => (say("Bring All to Front"), sel!(arrangeInFront:), None),
    }
}

fn item(name: &str, action: Option<Sel>, key: Option<&Key>, mtm: MainThreadMarker) -> Retained<NSMenuItem> {
    let letter = key.map(|k| k.letter.to_string()).unwrap_or_default();
    let item = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(mtm), &NSString::from_str(name), action, &NSString::from_str(&letter)) };
    if let Some(key) = key {
        let mut with = NSEventModifierFlags::Command;
        with.set(NSEventModifierFlags::Shift, key.shift);
        with.set(NSEventModifierFlags::Option, key.option);
        with.set(NSEventModifierFlags::Control, key.control);
        item.setKeyEquivalentModifierMask(with);
    }
    item
}

/// The picture-taking harness can send the input-client calls an input method
/// sends, without needing the computer's permission to type into other apps.
/// They reach exactly the same view methods; only the road there is shorter.
fn input_view() -> Option<&'static NSView> {
    // SAFETY: miniquad keeps this view for as long as the app runs
    unsafe { (macroquad::miniquad::window::apple_view() as *const NSView).as_ref() }
}

pub fn feign_ime_marked(text: &str) {
    let Some(view) = input_view() else { return };
    let string = NSString::from_str(text);
    let selected = NSRange::new(string.len(), 0);
    let replacement = NSRange::new(isize::MAX as usize, 0);
    unsafe { msg_send![view, setMarkedText: &*string, selectedRange: selected, replacementRange: replacement] }
}

pub fn feign_ime_commit(text: &str) {
    let Some(view) = input_view() else { return };
    let string = NSString::from_str(text);
    let replacement = NSRange::new(isize::MAX as usize, 0);
    unsafe { msg_send![view, insertText: &*string, replacementRange: replacement] }
}

pub fn feign_ime_cancel() {
    if let Some(view) = input_view() {
        unsafe { msg_send![view, unmarkText] }
    }
}

#[repr(C)]
struct CGEvent {
    _private: [u8; 0],
}

unsafe impl RefEncode for CGEvent {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("__CGEvent", &[]));
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceCreate(state: i32) -> *mut std::ffi::c_void;
    fn CGEventCreateKeyboardEvent(source: *mut std::ffi::c_void, keycode: u16, down: bool) -> *mut CGEvent;
    fn CGEventSetFlags(event: *mut CGEvent, flags: u64);
    fn CFRelease(value: *const std::ffi::c_void);
}

/// a private event-source state, so its dead keys and input-method state are
/// the harness's own rather than shared with the computer's other events
const PRIVATE_EVENT_SOURCE: i32 = -1;
const OPTION_FLAG: u64 = 1 << 19;
const CONTROL_FLAG: u64 = 1 << 18;
const COMMAND_FLAG: u64 = 1 << 20;

fn cg_source() -> *mut std::ffi::c_void {
    CG_SOURCE.with(|source| {
        let mut event_source = source.get();
        if event_source.is_null() {
            event_source = unsafe { CGEventSourceCreate(PRIVATE_EVENT_SOURCE) };
            source.set(event_source);
        }
        event_source
    })
}

pub fn select_input_source(id: &str) -> bool {
    let Some(view) = input_view() else { return false };
    unsafe {
        let context: *mut AnyObject = msg_send![view, inputContext];
        if context.is_null() {
            return false;
        }
        let wanted = NSString::from_str(id);
        let () = msg_send![context, setSelectedKeyboardInputSource: &*wanted];
        let selected: *mut AnyObject = msg_send![context, selectedKeyboardInputSource];
        !selected.is_null() && (*(selected as *const NSString)).to_string() == wanted.to_string()
    }
}

pub fn feign_key(keycode: u16, modifiers: u8) {
    let Some(view) = input_view() else { return };
    if let Some(window) = window() {
        unsafe {
            let sender: Option<&AnyObject> = None;
            let () = msg_send![&*window, makeKeyAndOrderFront: sender];
            let _: bool = msg_send![&*window, makeFirstResponder: view];
        }
    }
    for down in [true, false] {
        let cg = unsafe { CGEventCreateKeyboardEvent(cg_source(), keycode, down) };
        if cg.is_null() {
            continue;
        }
        unsafe {
            CGEventSetFlags(cg, if modifiers & 1 != 0 { OPTION_FLAG } else { 0 } | if modifiers & 2 != 0 { CONTROL_FLAG } else { 0 } | if modifiers & 4 != 0 { COMMAND_FLAG } else { 0 });
        }
        let event: *mut AnyObject = unsafe { msg_send![class!(NSEvent), eventWithCGEvent: cg] };
        if !event.is_null() {
            unsafe {
                if down {
                    let () = msg_send![view, keyDown: event];
                } else {
                    let () = msg_send![view, keyUp: event];
                }
            }
        }
        unsafe { CFRelease(cg.cast()) };
    }
}

/// The drawing library gives up its turn once a frame. A Mac takes that as
/// leave to put the window off for a hundredth of a second whenever anything
/// else is busy, and the frame comes late. So on the drawing thread, which
/// already sleeps until the screen is ready for the next one, it does nothing.
#[no_mangle]
extern "C" fn sched_yield() -> i32 {
    extern "C" {
        fn pthread_main_np() -> i32;
        fn swtch_pri(priority: i32) -> i32;
    }
    // SAFETY: neither takes anything of ours; the second is what this function
    // does when it is the system's own
    unsafe {
        if pthread_main_np() == 0 {
            swtch_pri(0);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_and_folders_come_off_a_pasteboard() {
        let there = std::env::temp_dir().canonicalize().unwrap().join(format!("utakey board {}", std::process::id()));
        std::fs::create_dir_all(&there).unwrap();
        let file = there.join("50% off.mid");
        std::fs::write(&file, "").unwrap();
        let address = |path: &std::path::Path| NSURL::fileURLWithPath(&NSString::from_str(path.to_str().unwrap()));
        let web = NSURL::URLWithString(ns_string!("https://example.org/a.mid")).unwrap();
        // one of its own, not the one you copy to
        let board = NSPasteboard::pasteboardWithUniqueName();
        board.clearContents();
        let written: bool = unsafe { msg_send![&*board, writeObjects: &*NSArray::from_retained_slice(&[address(&file), web, address(&there)])] };
        let found = files_on(&board);
        let () = unsafe { msg_send![&*board, releaseGlobally] };
        std::fs::remove_dir_all(&there).unwrap();
        assert!(written);
        assert_eq!(found, [file, there]);
    }
}
