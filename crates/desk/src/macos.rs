//! What u0 asks of macOS: its icon, the Dock's badge, dictation, a
//! notification's sound, a Terminal window.
//!
//! The app's own icon is its mark, on the body macOS app icons sit on. A
//! bundle built with `bundle.sh` carries it as `u0.icns`, and Finder,
//! Launchpad and the Dock read it from there. Run straight from cargo there
//! is no bundle, so the desk hands `AppKit` the same picture as it starts,
//! and the Dock shows the mark either way. The picture is
//! `assets/app/icon.png`, rendered from `assets/app/icon.svg`.

/// The 1024-pixel picture, built into the binary.
#[cfg(target_os = "macos")]
const PNG: &[u8] = include_bytes!("../../../assets/app/icon.png");

/// Give the running app its icon. Call once the app has started.
#[cfg(target_os = "macos")]
pub fn set() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let data = NSData::with_bytes(PNG);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        // SAFETY: `image` is a valid `NSImage` made from the bundled PNG,
        // and AppKit retains it on the main thread.
        unsafe {
            NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image));
        }
    }
}

/// Begin macOS dictation into the field that has the focus: what is said
/// is typed there, as by the keyboard.
#[cfg(target_os = "macos")]
pub fn dictate() {
    use objc2::{MainThreadMarker, msg_send, runtime::AnyObject};
    use objc2_app_kit::NSApplication;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    // SAFETY: called on the main thread; `startDictation:` is a standard
    // NSApplication action that takes a sender, which may be nil.
    unsafe {
        let _: () = msg_send![&*app, startDictation: Option::<&AnyObject>::None];
    }
}

#[cfg(not(target_os = "macos"))]
pub fn dictate() {}

/// Whether the event being handled is a key held down (macOS repeating
/// it), or pressed; none when it is not a key at all (a menu clicked).
#[cfg(target_os = "macos")]
pub fn key_held() -> Option<bool> {
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSEventType};

    let mtm = MainThreadMarker::new()?;
    let event = NSApplication::sharedApplication(mtm).currentEvent()?;
    (event.r#type() == NSEventType::KeyDown).then(|| event.isARepeat())
}

#[cfg(not(target_os = "macos"))]
pub fn key_held() -> Option<bool> {
    Some(false)
}

/// Say on the Dock's icon how many things wait for you; nothing at none.
#[cfg(target_os = "macos")]
pub fn badge(n: usize) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    use objc2_foundation::NSString;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let tile = NSApplication::sharedApplication(mtm).dockTile();
    let label = (n > 0).then(|| NSString::from_str(&n.to_string()));
    tile.setBadgeLabel(label.as_deref());
}

#[cfg(not(target_os = "macos"))]
pub fn badge(_: usize) {}

/// Elsewhere the window manager's own icon stands.
#[cfg(not(target_os = "macos"))]
pub fn set() {}

/// `text` as it goes between the quotes of a string in a script for
/// `osascript`.
fn apple_quoted(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Play macOS's Glass, the sound a notification is asked to make.
#[cfg(target_os = "macos")]
pub fn chime() {
    use objc2_app_kit::NSSound;
    use objc2_foundation::NSString;

    if let Some(sound) = NSSound::soundNamed(&NSString::from_str("Glass")) {
        let _ = sound.play();
    }
}

#[cfg(not(target_os = "macos"))]
pub fn chime() {}

/// Announce `text` to macOS `VoiceOver` (`NSAccessibilityAnnouncementRequestedNotification`).
#[cfg(target_os = "macos")]
pub fn announce(text: &str) {
    use objc2::{MainThreadMarker, runtime::AnyObject};
    use objc2_app_kit::NSApplication;
    use objc2_foundation::{NSDictionary, NSNumber, NSString};

    #[link(name = "AppKit", kind = "framework")]
    unsafe extern "C" {
        fn NSAccessibilityPostNotificationWithUserInfo(
            element: &AnyObject,
            notification: &NSString,
            user_info: Option<&NSDictionary<NSString, AnyObject>>,
        );
    }

    let trimmed = text.trim();
    if trimmed.is_empty() {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let k_msg = NSString::from_str("AXAnnouncementKey");
    let k_prio = NSString::from_str("AXPriorityKey");
    let notif = NSString::from_str("AXAnnouncementRequested");
    let msg = NSString::from_str(trimmed);
    let prio = NSNumber::new_isize(90);
    let msg_obj: &AnyObject = msg.as_ref();
    let prio_obj: &AnyObject = prio.as_ref();
    let info = NSDictionary::from_slices(&[&*k_msg, &*k_prio], &[msg_obj, prio_obj]);
    // SAFETY: called on the main thread (`mtm`) with valid Foundation objects.
    unsafe {
        NSAccessibilityPostNotificationWithUserInfo(app.as_ref(), &notif, Some(&info));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn announce(_: &str) {}

/// An open user window on the desktop, for capturing into the composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub id: u32,
    pub title: String,
    pub app: String,
}

/// The visible standard application windows on screen, frontmost first.
#[cfg(target_os = "macos")]
pub fn windows() -> Vec<WindowInfo> {
    use core_foundation::{
        array::CFArray,
        base::{CFType, TCFType},
        dictionary::CFDictionary,
        number::CFNumber,
        string::CFString,
    };
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGWindowListCopyWindowInfo(
            option: u32,
            relative_to_window: u32,
        ) -> core_foundation_sys::array::CFArrayRef;
    }
    const ON_SCREEN_ONLY: u32 = 1 << 0;
    const EXCLUDE_DESKTOP: u32 = 1 << 4;

    // SAFETY: CoreGraphics returns a newly created CFArray of CFDictionaries
    // under the Create rule (or null), which CFArray::wrap_under_create_rule
    // releases on drop.
    let list = unsafe {
        let raw = CGWindowListCopyWindowInfo(ON_SCREEN_ONLY | EXCLUDE_DESKTOP, 0);
        if raw.is_null() {
            return Vec::new();
        }
        CFArray::<CFDictionary>::wrap_under_create_rule(raw)
    };
    let k_num = CFString::from_static_string("kCGWindowNumber");
    let k_layer = CFString::from_static_string("kCGWindowLayer");
    let k_owner = CFString::from_static_string("kCGWindowOwnerName");
    let k_name = CFString::from_static_string("kCGWindowName");
    let mut out = Vec::new();
    for dict in list.iter() {
        let get = |k: &CFString| unsafe {
            dict.find(k.as_CFTypeRef().cast())
                .map(|p| CFType::wrap_under_get_rule((*p).cast()))
        };
        let layer = get(&k_layer)
            .and_then(|v| v.downcast::<CFNumber>())
            .and_then(|n| n.to_i64());
        if layer != Some(0) {
            continue;
        }
        let Some(id) = get(&k_num)
            .and_then(|v| v.downcast::<CFNumber>())
            .and_then(|n| n.to_i64())
            .and_then(|n| u32::try_from(n).ok())
            .filter(|&n| n > 0)
        else {
            continue;
        };
        let app = get(&k_owner)
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string())
            .unwrap_or_default();
        if app.trim().is_empty() || app == "Window Server" {
            continue;
        }
        let title = get(&k_name)
            .and_then(|v| v.downcast::<CFString>())
            .map(|s| s.to_string())
            .unwrap_or_default();
        out.push(WindowInfo { id, title, app });
    }
    out
}

#[cfg(not(target_os = "macos"))]
pub fn windows() -> Vec<WindowInfo> {
    Vec::new()
}

/// Run `program` with `args` and `env` in a Terminal window, for a sign-in
/// that is done by typing: the agent's own login, which it says how to run.
pub fn in_terminal(
    program: &std::path::Path,
    args: &[String],
    env: &[(String, String)],
) -> std::io::Result<()> {
    // A key goes into the line as it is: one that is not a name would be
    // a command of its own, and a remote agent's come from that machine.
    let name = |k: &str| {
        k.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
            && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    if let Some((k, _)) = env.iter().find(|(k, _)| !name(k)) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            crate::tr_with(
                "the agent asks to set %{name}, which is not a name a shell takes",
                &[("name", &format!("{k:?}"))],
            )
            .to_string(),
        ));
    }
    let mut parts: Vec<String> = env
        .iter()
        .map(|(k, v)| format!("{k}={}", shell_words::quote(v)))
        .collect();
    parts.push(shell_words::quote(&program.to_string_lossy()).into_owned());
    parts.extend(args.iter().map(|a| shell_words::quote(a).into_owned()));
    let line = parts.join(" ");
    let script = format!(
        "tell application \"Terminal\" to do script \"{}\"\ntell application \"Terminal\" to activate",
        apple_quoted(&line)
    );
    std::process::Command::new("osascript")
        .arg("-e")
        .arg(script)
        .spawn()
        .map(|_| ())
}

/// The app the system opens a file of this extension's kind with (`mp4`:
/// a player; `html`: your browser), as `LaunchServices` says for the kind,
/// not for any file: what a file really is cannot choose it.
#[cfg(target_os = "macos")]
pub fn app_for_extension(extension: &str) -> Option<std::path::PathBuf> {
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::NSString;
    use objc2_uniform_type_identifiers::UTType;
    let kind = UTType::typeWithFilenameExtension(&NSString::from_str(extension))?;
    let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenContentType(&kind)?;
    app.path().map(|p| std::path::PathBuf::from(p.to_string()))
}

/// A browser on this Mac.
pub struct Browser {
    /// Where it is.
    pub app: std::path::PathBuf,
    /// Whether macOS opens web addresses with it.
    pub default: bool,
    /// Its bundle identifier.
    pub id: String,
    /// Its version, as it says.
    pub version: Option<String>,
}

/// The browsers on this Mac, as `LaunchServices` says, not from a list of
/// ours: the one macOS opens web addresses with first, then each other app
/// that opens `http` and `https` addresses and HTML files (an app that only
/// takes links, as a chat app does, is no browser), each once by its bundle
/// identifier (Safari is found both in `/Applications` and in the
/// system's own volume): installed in an Applications folder (a test
/// runner's Chrome is kept in a cache), and not an Electron app (an editor
/// that also takes links).
#[cfg(target_os = "macos")]
pub fn browsers() -> Vec<Browser> {
    use std::collections::HashSet;

    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSBundle, NSString, NSURL};
    use objc2_uniform_type_identifiers::UTType;
    let workspace = NSWorkspace::sharedWorkspace();
    let web = |at: &str| NSURL::URLWithString(&NSString::from_str(at));
    let (Some(https), Some(http)) = (web("https://example.com"), web("http://example.com")) else {
        return Vec::new();
    };
    let Some(html) = UTType::typeWithFilenameExtension(&NSString::from_str("html")) else {
        return Vec::new();
    };
    let id = |app: &NSURL| {
        NSBundle::bundleWithURL(app)
            .and_then(|b| b.bundleIdentifier())
            .map(|id| id.to_string())
    };
    let ids = |apps: objc2::rc::Retained<objc2_foundation::NSArray<NSURL>>| -> HashSet<String> {
        apps.iter().filter_map(|app| id(&app)).collect()
    };
    let plain = ids(workspace.URLsForApplicationsToOpenURL(&http));
    let files = ids(workspace.URLsForApplicationsToOpenContentType(&html));
    let version = |app: &NSURL| {
        NSBundle::bundleWithURL(app)?
            .objectForInfoDictionaryKey(&NSString::from_str("CFBundleShortVersionString"))?
            .downcast::<NSString>()
            .ok()
            .map(|v| v.to_string())
    };
    let default = workspace.URLForApplicationToOpenURL(&https);
    let mut seen = HashSet::new();
    default
        .into_iter()
        .map(|app| (app, true))
        .chain(
            workspace
                .URLsForApplicationsToOpenURL(&https)
                .iter()
                .map(|app| (app, false)),
        )
        .filter_map(|(app, default)| {
            let id = id(&app)?;
            let at = app.path()?.to_string();
            let electron = std::path::Path::new(&at)
                .join("Contents/Frameworks/Electron Framework.framework")
                .exists();
            let browser = default
                || (plain.contains(&id)
                    && files.contains(&id)
                    && at.contains("/Applications/")
                    && !electron);
            (browser && seen.insert(id.clone())).then(|| Browser {
                version: version(&app),
                app: at.into(),
                default,
                id,
            })
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
pub fn browsers() -> Vec<Browser> {
    Vec::new()
}

/// Forget every cookie, store and cache the Preview tab's pages kept (the
/// app's own `WebKit` data, apart from your browser's), and say so.
#[cfg(target_os = "macos")]
pub fn clear_website_data(tx: crate::hub::Sender) {
    use objc2::MainThreadMarker;
    use objc2_foundation::NSDate;
    use objc2_web_kit::WKWebsiteDataStore;
    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let done = block2::RcBlock::new(move || {
        let _ = tx.send(crate::hub::Msg::Notice(Ok(crate::tr(
            "Website data cleared",
        )
        .to_string())));
    });
    // SAFETY: on the main thread (`mtm`), as WebKit's data store asks.
    unsafe {
        let store = WKWebsiteDataStore::defaultDataStore(mtm);
        store.removeDataOfTypes_modifiedSince_completionHandler(
            &WKWebsiteDataStore::allWebsiteDataTypes(mtm),
            &NSDate::distantPast(),
            &done,
        );
    }
}
