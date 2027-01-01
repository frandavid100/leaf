//! New versions on a Mac, which has no store or package manager to bring them.
//!
//! Sparkle (<https://sparkle-project.org>) looks for them once a day, shows its own windows and
//! replaces the application. `tools/package_macos.py` puts it in the package, with the address of
//! the list of versions and the key that they have to be signed with. It is loaded while Leaf
//! runs: one built without the package simply has no updates.
use super::*;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::unix::ffi::OsStrExt;

type Id = *mut c_void;

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: c_int) -> *mut c_void;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFNotificationCenterGetLocalCenter() -> Id;
    fn CFNotificationCenterAddObserver(
        center: Id,
        observer: *const c_void,
        callback: extern "C" fn(Id, Id, Id, Id, Id),
        name: Id,
        object: *const c_void,
        when_suspended: isize,
    );
}
const RTLD_NOW: c_int = 2;

/// Call a method with these types. Like any message, `nil` answers nothing.
macro_rules! send {
    ($to:expr, $name:expr $(, $value:expr => $kind:ty)* => $answer:ty) => {{
        let call: unsafe extern "C" fn(Id, Id $(, $kind)*) -> $answer =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        call($to, sel_registerName($name.as_ptr()) $(, $value)*)
    }};
}

fn load() -> Option<()> {
    let program = std::env::current_exe().ok()?;
    let library = program
        .parent()?
        .join("../Frameworks/Sparkle.framework/Sparkle");
    if !library.is_file() {
        return None;
    }
    let library = CString::new(library.as_os_str().as_bytes()).ok()?;
    // SAFETY: a library of the package, signed with it.
    (!unsafe { dlopen(library.as_ptr(), RTLD_NOW) }.is_null()).then_some(())
}

/// Start looking for new versions, and add the entry that looks now to the menu with the name of
/// the application. Call it once, in the main thread, when that menu exists.
pub(super) fn start() {
    if load().is_none() {
        return;
    }
    let Ok(title) = CString::new(wordcraft_gnome::t!("Check for Updates…")) else {
        return;
    };
    // SAFETY: the types are those of the methods in Apple's and Sparkle's headers. The updater is
    // never released, because it lasts as long as Leaf.
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let updater = new_updater();
        if !updater.is_null() {
            add_entry(&title, updater);
            CFNotificationCenterAddObserver(
                CFNotificationCenterGetLocalCenter(),
                std::ptr::null(),
                keyboard_leaves,
                text(c"NSWindowDidResignKeyNotification"),
                std::ptr::null(),
                0,
            );
        }
        objc_autoreleasePoolPop(pool);
    }
}

unsafe fn text(text: &CStr) -> Id {
    unsafe {
        let class = objc_getClass(c"NSString".as_ptr());
        send!(class, c"stringWithUTF8String:", text.as_ptr() => *const c_char => Id)
    }
}

/// When one of Sparkle's windows closes, macOS leaves the keyboard without any window, and what is
/// typed next would be lost until a click: give it back to the document.
extern "C" fn keyboard_leaves(_: Id, _: Id, _: Id, _: Id, _: Id) {
    glib::idle_add_local_once(|| {
        // SAFETY: as in `start`; windows change in the main thread.
        let lost = unsafe {
            let class = objc_getClass(c"NSApplication".as_ptr());
            let app = send!(class, c"sharedApplication" => Id);
            let key = send!(app, c"keyWindow" => Id);
            // A `nil` window isn't visible either.
            send!(app, c"isActive" => i8) != 0
                && send!(app, c"modalWindow" => Id).is_null()
                && send!(key, c"isVisible" => i8) == 0
        };
        let app = gio::Application::default().and_downcast::<Application>();
        let window = app
            .and_then(|app| application::current_workspace(&app))
            .map(|host| host.window.clone());
        if let Some(window) = window.filter(|window| lost && window.is_visible()) {
            let state = window
                .surface()
                .and_downcast::<gdk::Toplevel>()
                .map(|surface| surface.state());
            if !state.is_some_and(|state| state.contains(gdk::ToplevelState::MINIMIZED)) {
                window.present();
            }
        }
    });
}

unsafe fn new_updater() -> Id {
    unsafe {
        let class = objc_getClass(c"SPUStandardUpdaterController".as_ptr());
        let new = send!(class, c"alloc" => Id);
        let nil = std::ptr::null_mut();
        send!(
            new,
            c"initWithStartingUpdater:updaterDelegate:userDriverDelegate:",
            1 => i8, nil => Id, nil => Id => Id
        )
    }
}

/// Put Leaf in front of other applications. `activate`, which replaces this since macOS 14, left
/// them there in the tests of Leaf's sister app Petal.
pub(super) fn come_forward() {
    // SAFETY: as in `start`; GTK has made the application, and calls this in the main thread.
    unsafe {
        let app = send!(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication" => Id);
        send!(app, c"activateIgnoringOtherApps:", 1 => i8 => ());
    }
}

/// Below About, where the applications of a Mac have it.
unsafe fn add_entry(title: &CStr, updater: Id) {
    unsafe {
        let app = send!(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication" => Id);
        let bar = send!(app, c"mainMenu" => Id);
        if bar.is_null() || send!(bar, c"numberOfItems" => isize) < 1 {
            return;
        }
        let first = send!(bar, c"itemAtIndex:", 0 => isize => Id);
        let menu = send!(first, c"submenu" => Id);
        if menu.is_null() || send!(menu, c"numberOfItems" => isize) < 1 {
            return;
        }
        let entry = send!(
            menu,
            c"insertItemWithTitle:action:keyEquivalent:atIndex:",
            text(title) => Id,
            sel_registerName(c"checkForUpdates:".as_ptr()) => Id,
            text(c"") => Id,
            1 => isize
            => Id
        );
        send!(entry, c"setTarget:", updater => Id => ());
    }
}
