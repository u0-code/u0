//! The window's keys: what each does, the keys it is bound to, and those
//! you bind yourself in `~/.u0/keybindings.json`, as t3code takes its
//! keymap from a file:
//!
//! ```json
//! [ { "key": "cmd-k", "action": "palette" },
//!   { "key": "cmd-shift-n", "action": "new_session" } ]
//! ```
//!
//! The actions are named as in `ACTIONS`. A binding of yours comes after the
//! window's own, so it wins; a file that does not read is said so in the
//! log and left out.

use std::path::Path;

use gpui::component::kbd::Kbd;
use gpui::{Action, AnyWindowHandle, App, Context, Entity, KeyBinding, Keystroke, Window, actions};
use serde::Deserialize;
use u0ui::u0::primitives::key_recorder::{combo, key_name};

use crate::{desk::Desk, pages::Tab};

actions!(
    desk,
    [
        Quit,
        NewSession,
        NewHere,
        ToggleSidebar,
        Stop,
        Minimize,
        Find,
        FindNext,
        FindPrevious,
        UseSelectionForFind,
        Drawer,
        Palette,
        OpenSettings,
        NextSession,
        PreviousSession,
        Model,
        Session1,
        Session2,
        Session3,
        Session4,
        Session5,
        Session6,
        Session7,
        Session8,
        Session9,
        Review,
        RightColumn,
        WholeRight,
        Usage,
        LightOrDark,
        Mode,
        Effort,
        CopyPr,
        CopyId,
        Settle,
        Pin,
        Archive,
        TakeBack,
        OpenFolder,
        Dictate,
        NewScratch,
        Back,
        Ahead,
        NextArea,
        PreviousArea,
        NextTerminal,
        PreviousTerminal,
        GoToFile,
        SearchWords,
        About,
        Hide,
        HideOthers,
        ShowAll,
        Stash,
        SendAside,
        TranscriptView,
        OpenSurface,
        ReopenSurface,
        CloseSurface,
        PullRequests,
        Issues,
        Workflows,
        ClearTerminal,
        EditQueued,
        PreviousTurn,
        NextTurn,
        FullScreen,
        ZoomIn,
        ZoomOut,
        ActualSize,
        StartSpeaking,
        StopSpeaking,
        CheckForUpdates,
        ZoomWindow,
        BringAllToFront,
        PairDevice,
        ShowPairingCode,
        SnapshotWindow
    ]
);

/// Each action a binding of yours can name: its name, what it does, and
/// the action. The keys page lists them in this order.
type Make = fn() -> Box<dyn Action>;
pub const ACTIONS: [(&str, &str, Make); 58] = [
    ("palette", "Go to anything", || Box::new(Palette)),
    ("new_session", "New thread", || Box::new(NewSession)),
    ("new_here", "New thread in this project", || {
        Box::new(NewHere)
    }),
    ("find", "Find in the thread", || Box::new(Find)),
    ("find_next", "Find next", || Box::new(FindNext)),
    ("find_previous", "Find previous", || Box::new(FindPrevious)),
    ("use_selection_for_find", "Use selection for find", || {
        Box::new(UseSelectionForFind)
    }),
    ("drawer", "Terminal", || Box::new(Drawer)),
    ("model", "Choose the model", || Box::new(Model)),
    ("stop", "Stop the turn", || Box::new(Stop)),
    ("next_session", "Next thread", || Box::new(NextSession)),
    ("previous_session", "Previous thread", || {
        Box::new(PreviousSession)
    }),
    ("toggle_sidebar", "Show or hide the sidebar", || {
        Box::new(ToggleSidebar)
    }),
    ("settings", "Settings", || Box::new(OpenSettings)),
    ("minimize", "Minimize the window", || Box::new(Minimize)),
    ("quit", "Quit u0", || Box::new(Quit)),
    ("review", "Review the changes", || Box::new(Review)),
    ("right_column", "Show or hide the right column", || {
        Box::new(RightColumn)
    }),
    (
        "whole_right",
        "Widen the right column over the thread",
        || Box::new(WholeRight),
    ),
    ("usage", "What threads spent, and what runs", || {
        Box::new(Usage)
    }),
    ("light_or_dark", "Light or dark", || Box::new(LightOrDark)),
    ("mode", "Choose the mode", || Box::new(Mode)),
    ("effort", "Choose how hard it thinks", || Box::new(Effort)),
    ("copy_pr", "Copy the pull request's address", || {
        Box::new(CopyPr)
    }),
    ("copy_id", "Copy the thread's id", || Box::new(CopyId)),
    ("settle", "Done, or not done", || Box::new(Settle)),
    ("pin", "Pin, or unpin", || Box::new(Pin)),
    ("archive", "Archive the thread", || Box::new(Archive)),
    (
        "take_back",
        "Take back what was deleted or archived",
        || Box::new(TakeBack),
    ),
    ("open_folder", "Open its folder in your editor", || {
        Box::new(OpenFolder)
    }),
    ("dictate", "Dictate", || Box::new(Dictate)),
    ("new_scratch", "New scratch thread", || Box::new(NewScratch)),
    ("back", "Back to the thread before", || Box::new(Back)),
    ("ahead", "Ahead again", || Box::new(Ahead)),
    ("next_area", "Keys to the next part of the window", || {
        Box::new(NextArea)
    }),
    (
        "previous_area",
        "Keys to the part of the window before",
        || Box::new(PreviousArea),
    ),
    ("next_terminal", "The next terminal", || {
        Box::new(NextTerminal)
    }),
    ("previous_terminal", "The terminal before", || {
        Box::new(PreviousTerminal)
    }),
    ("go_to_file", "Go to a file", || Box::new(GoToFile)),
    ("search_words", "Search the project's files", || {
        Box::new(SearchWords)
    }),
    ("open_surface", "Open a tab in the right column", || {
        Box::new(OpenSurface)
    }),
    ("reopen_surface", "Reopen the tab closed last", || {
        Box::new(ReopenSurface)
    }),
    ("close_surface", "Close the right column's tab", || {
        Box::new(CloseSurface)
    }),
    ("pull_requests", "Pull requests", || Box::new(PullRequests)),
    ("issues", "Issues", || Box::new(Issues)),
    ("workflows", "Workflows", || Box::new(Workflows)),
    ("clear_terminal", "Clear the terminal", || {
        Box::new(ClearTerminal)
    }),
    ("previous_turn", "To what you said before", || {
        Box::new(PreviousTurn)
    }),
    ("next_turn", "To what you said next", || Box::new(NextTurn)),
    ("full_screen", "Full screen, or not", || {
        Box::new(FullScreen)
    }),
    (
        "transcript_view",
        "Transcript view: normal, thinking, verbose",
        || Box::new(TranscriptView),
    ),
    ("zoom_in", "Everything larger", || Box::new(ZoomIn)),
    ("zoom_out", "Everything smaller", || Box::new(ZoomOut)),
    ("actual_size", "Everything at its actual size", || {
        Box::new(ActualSize)
    }),
    ("check_for_updates", "Check for updates", || {
        Box::new(CheckForUpdates)
    }),
    ("pair_device", "Pair a device: control another Mac", || {
        Box::new(PairDevice)
    }),
    (
        "show_pairing_code",
        "Show pairing link: let another device control this Mac",
        || Box::new(ShowPairingCode),
    ),
    (
        "snapshot_window",
        "Capture a window into the composer",
        || Box::new(SnapshotWindow),
    ),
];

/// A binding of yours: `action` is a name in `ACTIONS`, or "none" to
/// take the key from whatever has it, or `-` and a name to take the key
/// from that action alone (as VS Code and t3code write it); `when`, where it holds, as a key
/// context predicate over the window's parts ("Terminal", "Composer",
/// with `!`, `&&` and `||`), as t3code's `when` clauses.
#[derive(Debug, Deserialize, serde::Serialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    key: String,
    action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    when: Option<String>,
}

impl Binding {
    /// Whether it binds the action `name` or takes keys from it.
    fn is_for(&self, name: &str) -> bool {
        self.action.strip_prefix('-').unwrap_or(&self.action) == name
    }
}

/// Run the script named so of the repository on screen: bound as
/// `"action": "script:<name>"`, as t3code's `script.{id}.run`.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = desk, no_json)]
pub struct RunScript(pub String);

/// The action named `name` in `ACTIONS`, or a script's (`script:<name>`).
pub fn action(name: &str) -> Option<Box<dyn Action>> {
    if let Some(script) = name.strip_prefix("script:") {
        return Some(Box::new(RunScript(script.to_owned())));
    }
    let (_, _, make) = ACTIONS.iter().find(|(n, _, _)| *n == name)?;
    Some(make())
}

/// A binding of yours as the window's: none where its action, keys or
/// `when` do not read, which is said in the log.
fn binding(cx: &App, b: &Binding) -> Option<KeyBinding> {
    let made = match b.action.strip_prefix('-') {
        _ if b.action == "none" => Some(Box::new(gpui::NoAction) as Box<dyn Action>),
        Some(name) => action(name).map(|_| Box::new(gpui::NoAction) as Box<dyn Action>),
        None => action(&b.action),
    };
    let Some(made) = made else {
        tracing::warn!(
            "keybindings.json: no action is named {:?}; the names are {:?}",
            b.action,
            ACTIONS.map(|(n, _, _)| n)
        );
        return None;
    };
    let when = match b
        .when
        .as_deref()
        .map(gpui::KeyBindingContextPredicate::parse)
    {
        Some(Ok(p)) => Some(std::rc::Rc::new(p)),
        Some(Err(e)) => {
            tracing::warn!(
                "keybindings.json: {:?} does not read as a when: {e}",
                b.when
            );
            return None;
        }
        None => None,
    };
    KeyBinding::load(&b.key, made, when, false, None, cx).ok()
}

/// ⌘ and the digit `n`, which goes to the nth of a list (a session, a
/// choice in a menu open).
pub fn numbered(n: usize) -> Keystroke {
    Keystroke {
        modifiers: gpui::Modifiers::command(),
        key: n.to_string(),
        key_char: None,
    }
}

/// `what`, with the keys the action named `name` is bound to now after it.
pub fn hint(cx: &App, what: &str, name: &str) -> String {
    let what = crate::tr(what);
    match written(&keys_of(cx, name)) {
        keys if keys.is_empty() => what.to_string(),
        keys => format!("{what} · {keys}"),
    }
}

/// The binding the action named `name` goes by now, yours over the
/// window's; none when it has none.
fn last_binding(cx: &App, name: &str) -> Option<KeyBinding> {
    let action = action(name)?;
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    keymap.bindings_for_action(action.as_ref()).last().cloned()
}

/// The keystrokes the action named `name` is bound to now, yours over the
/// window's; none when it has none.
pub fn keys_of(cx: &App, name: &str) -> Vec<Keystroke> {
    last_binding(cx, name)
        .map(|binding| {
            binding
                .keystrokes()
                .iter()
                .map(|k| Keystroke {
                    modifiers: *k.modifiers(),
                    key: k.key().into(),
                    key_char: None,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Every key the action named `name` is bound to, yours and the window's,
/// as the keymap writes them ("cmd-shift-k"): what to take from it to
/// leave it none.
pub fn every_key_of(cx: &App, name: &str) -> Vec<String> {
    let Some(action) = action(name) else {
        return Vec::new();
    };
    let os = cx.platform_info().os;
    let keymap = cx.key_bindings();
    let keymap = keymap.borrow();
    keymap
        .bindings_for_action(action.as_ref())
        .map(|b| {
            b.keystrokes()
                .iter()
                .map(|k| {
                    Keystroke {
                        modifiers: *k.modifiers(),
                        key: k.key().into(),
                        key_char: None,
                    }
                    .unparse(os)
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

/// An action as Settings › Keybindings lists it: its keys now, as the key
/// recorder writes them ("⇧+⌘+K"; empty, none), where they hold, and
/// whether they are yours (from your keybindings.json).
pub struct Bound {
    pub name: &'static str,
    pub does: &'static str,
    pub keys: String,
    pub when: Option<String>,
    pub yours: bool,
}

/// Each action in `ACTIONS`, as it is bound now over `yours`.
pub fn bound(cx: &App, yours: &[Binding]) -> Vec<Bound> {
    ACTIONS
        .iter()
        .map(|&(name, does, _)| {
            let binding = last_binding(cx, name);
            let keys = binding.as_ref().map_or_else(String::new, |b| {
                b.keystrokes()
                    .iter()
                    .map(|k| combo(k.modifiers(), key_name(k.key()).as_deref()))
                    .collect::<Vec<_>>()
                    .join(" ")
            });
            Bound {
                name,
                does,
                keys,
                when: binding.and_then(|b| b.predicate()).map(|p| p.to_string()),
                yours: yours.iter().any(|b| b.is_for(name)),
            }
        })
        .collect()
}

/// The action other than `of` among `all` that has the same keys where
/// they hold: one of the two never runs.
pub fn clash<'a>(all: &'a [Bound], of: &Bound) -> Option<&'a Bound> {
    (!of.keys.is_empty())
        .then(|| {
            all.iter()
                .find(|b| b.name != of.name && b.keys == of.keys && b.when == of.when)
        })
        .flatten()
}

/// Keystrokes as gpui-kit's key chip writes them ("⇧⌘M"), one after
/// another.
pub fn written(keys: &[Keystroke]) -> String {
    keys.iter().map(Kbd::format).collect::<Vec<_>>().join(" ")
}

/// What you set for an action's keys.
pub enum Keys {
    /// u0's again: yours for it taken away.
    Defaults,
    /// These ("cmd-shift-k"), where `when` holds; none, everywhere.
    Yours { key: String, when: Option<String> },
    /// None: the keys it has now taken from it.
    Off(Vec<String>),
}

/// Set the keys of the action `name` in your keybindings.json as `keys`
/// says: your bindings now. A file that does not read is left alone.
/// Blocking.
pub fn set_yours(home: &Path, name: &str, keys: Keys) -> Result<Vec<Binding>, String> {
    let path = home.join("keybindings.json");
    let mut list: Vec<Binding> = crate::whole::read_json(&path)?;
    list.retain(|b| !b.is_for(name));
    let off = format!("-{name}");
    let bound = |key, action: &str, when| Binding {
        key,
        action: action.to_owned(),
        when,
    };
    match keys {
        Keys::Defaults => {}
        Keys::Yours { key, when } => list.push(bound(key, name, when)),
        Keys::Off(keys) => list.extend(keys.into_iter().map(|k| bound(k, &off, None))),
    }
    keep(&path, list)
}

/// Every action's keys u0's again: your keybindings.json emptied, your
/// bindings now (none). A file that does not read is left alone. Blocking.
pub fn forget_yours(home: &Path) -> Result<Vec<Binding>, String> {
    let path = home.join("keybindings.json");
    crate::whole::read_json::<Vec<Binding>>(&path)?;
    keep(&path, Vec::new())
}

/// `list` written whole to `path`, and given back.
fn keep(path: &Path, list: Vec<Binding>) -> Result<Vec<Binding>, String> {
    let text = serde_json::to_vec_pretty(&list).map_err(|e| e.to_string())?;
    crate::whole::write(path, &text).map_err(|e| e.to_string())?;
    Ok(list)
}

/// The bindings in `home`'s `keybindings.json`; none where there is none,
/// or why it did not read (also said in the log), leaving the file as it is.
pub fn yours(home: &Path) -> (Vec<Binding>, Option<String>) {
    match crate::whole::read_json(&home.join("keybindings.json")) {
        Ok(list) => (list, None),
        Err(why) => {
            tracing::warn!("{why}");
            (Vec::new(), Some(why))
        }
    }
}

/// Convert a `KeyRecorder` combo (`"⌃+⇧+⌘+W"`) or GPUI key string
/// (`"ctrl-shift-cmd-w"`) into GPUI's `KeyBinding::load` format.
pub fn snapshot_keystroke(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if !trimmed.contains(['⌃', '⌥', '⇧', '⌘', '+']) {
        return Some(trimmed.to_lowercase());
    }
    let parts: Vec<String> = trimmed
        .split('+')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| match p {
            "⌃" => "ctrl".to_owned(),
            "⌥" => "alt".to_owned(),
            "⇧" => "shift".to_owned(),
            "⌘" => "cmd".to_owned(),
            other => other.to_lowercase(),
        })
        .collect();
    (!parts.is_empty()).then(|| parts.join("-"))
}

/// Bind the window's keys, `snapshots` shortcut when enabled, then `yours` over them.
pub fn bind(cx: &mut App, yours: &[Binding], snapshots: &crate::settings::Snapshots) {
    let composer = Some(crate::desk::mention::CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-n", NewSession, None),
        KeyBinding::new("cmd-shift-n", NewHere, None),
        KeyBinding::new("cmd-b", ToggleSidebar, None),
        KeyBinding::new("cmd-.", Stop, None),
        KeyBinding::new("cmd-m", Minimize, None),
        KeyBinding::new("cmd-f", Find, None),
        KeyBinding::new("cmd-g", FindNext, None),
        KeyBinding::new("cmd-shift-g", FindPrevious, None),
        KeyBinding::new("cmd-e", UseSelectionForFind, None),
        KeyBinding::new("cmd-j", Drawer, None),
        KeyBinding::new("cmd-k", Palette, None),
        KeyBinding::new("cmd-,", OpenSettings, None),
        KeyBinding::new("cmd-}", NextSession, None),
        KeyBinding::new("cmd-{", PreviousSession, None),
        KeyBinding::new("cmd-shift-m", Model, None),
        KeyBinding::new("cmd-d", Review, None),
        KeyBinding::new("cmd-alt-b", RightColumn, None),
        KeyBinding::new("cmd-shift-b", WholeRight, None),
        KeyBinding::new("cmd-u", Usage, None),
        KeyBinding::new("cmd-alt-a", LightOrDark, None),
        KeyBinding::new("cmd-shift-a", Mode, None),
        KeyBinding::new("cmd-shift-e", Effort, None),
        KeyBinding::new("cmd-shift-k", CopyPr, None),
        KeyBinding::new("cmd-shift-c", CopyId, None),
        KeyBinding::new("cmd-shift-s", Settle, None),
        KeyBinding::new("cmd-shift-p", Pin, None),
        KeyBinding::new("ctrl-cmd-a", Archive, None),
        KeyBinding::new("cmd-z", TakeBack, None),
        KeyBinding::new("cmd-o", OpenFolder, None),
        KeyBinding::new("cmd-shift-d", Dictate, None),
        KeyBinding::new("cmd-alt-n", NewScratch, None),
        KeyBinding::new("cmd-alt-[", Back, None),
        KeyBinding::new("cmd-t", OpenSurface, None),
        KeyBinding::new("cmd-shift-t", ReopenSurface, None),
        KeyBinding::new("cmd-w", CloseSurface, None),
        KeyBinding::new("cmd-alt-]", Ahead, None),
        KeyBinding::new("f6", NextArea, None),
        KeyBinding::new("shift-f6", PreviousArea, None),
        KeyBinding::new("cmd-}", NextTerminal, Some(crate::desk::runs::CONTEXT)),
        KeyBinding::new("cmd-{", PreviousTerminal, Some(crate::desk::runs::CONTEXT)),
        KeyBinding::new("cmd-p", GoToFile, None),
        KeyBinding::new("cmd-shift-f", SearchWords, None),
        KeyBinding::new("ctrl-o", TranscriptView, None),
        KeyBinding::new("ctrl-shift-up", PreviousTurn, None),
        KeyBinding::new("ctrl-cmd-f", FullScreen, None),
        KeyBinding::new("ctrl-shift-down", NextTurn, None),
        KeyBinding::new("cmd-h", Hide, None),
        KeyBinding::new("cmd-alt-h", HideOthers, None),
        KeyBinding::new("cmd-1", Session1, None),
        KeyBinding::new("cmd-2", Session2, None),
        KeyBinding::new("cmd-3", Session3, None),
        KeyBinding::new("cmd-4", Session4, None),
        KeyBinding::new("cmd-5", Session5, None),
        KeyBinding::new("cmd-6", Session6, None),
        KeyBinding::new("cmd-7", Session7, None),
        KeyBinding::new("cmd-8", Session8, None),
        KeyBinding::new("cmd-9", Session9, None),
        // ⌘+ is ⌘= on most keyboards, and the key written for it.
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", ActualSize, None),
        KeyBinding::new("cmd-s", Stash, composer),
        KeyBinding::new("cmd-shift-enter", SendAside, composer),
        KeyBinding::new("alt-up", EditQueued, composer),
        // Pasted as text, however long, not attached.
        KeyBinding::new("cmd-shift-v", gpui::component::input::Paste, composer),
    ]);
    if snapshots.shortcut
        && let Some(key) = snapshot_keystroke(&snapshots.keys)
        && let Ok(kb) = KeyBinding::load(&key, Box::new(SnapshotWindow), None, false, None, cx)
    {
        cx.bind_keys([kb]);
    }
    let yours: Vec<KeyBinding> = yours.iter().filter_map(|b| binding(cx, b)).collect();
    cx.bind_keys(yours);
}

/// The desk, and the window it is drawn in under gpui-kit's root.
#[derive(Clone)]
pub struct Shown {
    pub window: AnyWindowHandle,
    pub desk: Entity<Desk>,
}

impl Shown {
    pub(crate) fn update<R>(
        &self,
        cx: &mut App,
        f: impl FnOnce(&mut Desk, &mut Window, &mut Context<Desk>) -> R,
    ) -> Option<R> {
        self.window
            .update(cx, |_, window, cx| {
                self.desk.update(cx, |d, cx| f(d, window, cx))
            })
            .ok()
    }
}

/// What each action does in the window.
pub fn handle(cx: &mut App, shown: &Shown) {
    let quitting = shown.clone();
    cx.on_action(move |_: &Quit, cx| {
        let shown = quitting.clone();
        cx.defer(move |cx| {
            let quit = shown.update(cx, |d, _, cx| {
                let may = d.may_quit(crate::macos::key_held(), cx);
                cx.notify();
                may
            });
            if quit.unwrap_or(true) {
                cx.quit();
            }
        });
    });
    let scripts = shown.clone();
    cx.on_action(move |run: &RunScript, cx| {
        let (shown, name) = (scripts.clone(), run.0.clone());
        cx.defer(move |cx| {
            shown.update(cx, |d, window, cx| d.run_script(&name, window, cx));
        });
    });
    cx.on_action(|_: &Hide, cx| cx.hide());
    cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
    cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
    on::<About>(cx, shown, |d, window, cx| {
        d.open_tab(Tab::About, window, cx);
    });
    on::<Minimize>(cx, shown, |_, window, _| window.minimize_window());
    on_workspace::<NewSession>(cx, shown, Desk::new_anywhere);
    on_workspace::<NewHere>(cx, shown, Desk::new_default);
    on_workspace::<Find>(cx, shown, Desk::toggle_find);
    on_workspace::<FindNext>(cx, shown, |d, _, cx| d.find_next(false, cx));
    on_workspace::<FindPrevious>(cx, shown, |d, _, cx| d.find_next(true, cx));
    on_workspace::<UseSelectionForFind>(cx, shown, Desk::use_selection_for_find);
    on_workspace::<Drawer>(cx, shown, Desk::toggle_drawer);
    on_workspace::<Palette>(cx, shown, Desk::toggle_palette);
    on::<OpenSettings>(cx, shown, |d, window, cx| {
        if d.pages.open {
            d.close_settings(window, cx);
        } else {
            d.open_settings_tab(d.pages.tab, window, cx);
        }
    });
    on_workspace::<NextSession>(cx, shown, |d, window, cx| d.step_session(1, window, cx));
    on_workspace::<PreviousSession>(cx, shown, |d, window, cx| d.step_session(-1, window, cx));
    on_workspace::<Model>(cx, shown, Desk::open_model);
    on_workspace::<ToggleSidebar>(cx, shown, |d, window, cx| d.toggle_sidebar(window, cx));
    on_workspace::<Stop>(cx, shown, |d, _, cx| d.stop(cx));
    on_workspace::<Review>(cx, shown, |d, window, cx| {
        d.ensure_thread_session(window, cx);
        if d.session().is_some() {
            d.show_changes(crate::git::Scope::All, cx);
        }
    });
    on_workspace::<RightColumn>(cx, shown, Desk::toggle_aside);
    on_workspace::<WholeRight>(cx, shown, Desk::toggle_whole);
    on_workspace::<OpenSurface>(cx, shown, Desk::toggle_surfaces);
    on_workspace::<ReopenSurface>(cx, shown, Desk::reopen_tab);
    on::<CloseSurface>(cx, shown, |d, _, cx| {
        if !d.close_shown(cx) {
            cx.hide();
        }
    });
    on_workspace::<ClearTerminal>(cx, shown, |d, _, cx| d.clear_terminal(cx));
    on_workspace::<PullRequests>(cx, shown, |d, window, cx| {
        d.open_forge(crate::github::Kind::Pr, window, cx);
    });
    on_workspace::<Issues>(cx, shown, |d, window, cx| {
        d.open_forge(crate::github::Kind::Issue, window, cx);
    });
    on_workspace::<Workflows>(cx, shown, |d, window, cx| {
        d.open_page(crate::desk::Page::Workflows, window, cx);
    });
    on_workspace::<Usage>(cx, shown, |d, window, cx| {
        d.open_page(crate::desk::Page::Usage, window, cx);
    });
    on::<LightOrDark>(cx, shown, |d, window, cx| {
        if d.setting_locked_on(crate::hub::Host::HERE, &["look"]) {
            return;
        }
        // From the look as drawn now, the other one.
        d.settings.look = if crate::theme::is_light() {
            crate::settings::Look::Dark
        } else {
            crate::settings::Look::Light
        };
        d.sync_appearance(window, cx);
        d.save_settings();
        cx.notify();
    });
    on_workspace::<Mode>(cx, shown, Desk::open_mode);
    on_workspace::<Effort>(cx, shown, |d, window, cx| {
        d.open_model(window, cx);
    });
    on_workspace::<TranscriptView>(cx, shown, |d, _, cx| d.set_view(d.settings.view.next(), cx));
    on_workspace::<PreviousTurn>(cx, shown, |d, _, cx| d.step_turn(false, cx));
    on_workspace::<NextTurn>(cx, shown, |d, _, cx| d.step_turn(true, cx));
    on::<FullScreen>(cx, shown, |_, window, _| window.toggle_fullscreen());
    on::<ZoomIn>(cx, shown, |d, _, cx| {
        rescale(d, crate::settings::next_scale(d.settings.scale, true), cx);
    });
    on::<ZoomOut>(cx, shown, |d, _, cx| {
        rescale(d, crate::settings::next_scale(d.settings.scale, false), cx);
    });
    on::<ActualSize>(cx, shown, |d, _, cx| rescale(d, 100, cx));
    on_workspace::<CopyPr>(cx, shown, |d, _, cx| {
        d.copy_of_session(|s| s.git.pr.as_ref().map(|p| p.url.clone()), cx);
    });
    on_workspace::<CopyId>(cx, shown, |d, _, cx| {
        d.copy_of_session(|s| s.meta.id.as_ref().map(|i| i.0.to_string()), cx);
    });
    on_workspace::<Settle>(cx, shown, |d, window, cx| {
        if let Some(key) = d.current {
            if !d
                .sessions
                .at(key)
                .is_some_and(|s| d.can_organize_session(s))
            {
                return;
            }
            // Settled, it leaves what is at hand: the next session comes
            // up, as t3code's settle and advance.
            if d.sessions
                .at(key)
                .is_some_and(|s| s.meta.flags.settled.is_none())
            {
                d.step_session(1, window, cx);
            }
            d.toggle_settled(key, cx);
        }
    });
    on_workspace::<Pin>(cx, shown, |d, _, cx| {
        if let Some(key) = d.current {
            d.toggle_pin(key, cx);
        }
    });
    on_workspace::<Archive>(cx, shown, |d, _, cx| {
        if let Some(s) = d.session()
            && d.can_organize_session(s)
            && !s.meta.flags.archived
            && !matches!(
                s.state,
                crate::session::State::Working | crate::session::State::Opening
            )
        {
            let key = s.key;
            d.archive(key, cx);
        }
    });
    on_workspace::<TakeBack>(cx, shown, |d, _, cx| d.take_back(cx));
    on_workspace::<OpenFolder>(cx, shown, |d, _, _| {
        if let Some(s) = d.session().filter(|s| s.host == crate::hub::Host::HERE) {
            let folder = if d.worktree_removed(s) {
                s.meta.project.clone()
            } else {
                s.meta.folder.clone()
            };
            d.edit(folder, None);
        }
    });
    on_workspace::<StartSpeaking>(cx, shown, |d, _, cx| d.read_aloud(cx));
    on::<CheckForUpdates>(cx, shown, Desk::check_update_shown);
    on::<PairDevice>(cx, shown, |d, window, cx| {
        d.open_pair_another_dialog(None, window, cx);
    });
    on::<ShowPairingCode>(cx, shown, |d, window, cx| {
        d.open_pairing_dialog(false, window, cx);
    });
    on_workspace::<SnapshotWindow>(cx, shown, |d, _, cx| {
        d.capture(None, cx);
    });
    on::<ZoomWindow>(cx, shown, |_, window, _| window.zoom_window());
    cx.on_action(|_: &BringAllToFront, cx| cx.activate(true));
    cx.on_action(|_: &StopSpeaking, _| crate::voice::stop_speaking());
    on_workspace::<Dictate>(cx, shown, Desk::dictate);
    on_workspace::<NewScratch>(cx, shown, Desk::new_scratch);
    on_workspace::<Back>(cx, shown, |d, window, cx| d.step_trail(false, window, cx));
    on_workspace::<Ahead>(cx, shown, |d, window, cx| d.step_trail(true, window, cx));
    on_workspace::<GoToFile>(cx, shown, |d, window, cx| {
        d.open_palette(crate::desk::palette::Through::Files, window, cx);
    });
    on_workspace::<SearchWords>(cx, shown, |d, window, cx| {
        d.open_palette(crate::desk::palette::Through::Words, window, cx);
    });
    on_workspace::<NextArea>(cx, shown, |d, window, cx| d.next_area(false, window, cx));
    on_workspace::<PreviousArea>(cx, shown, |d, window, cx| d.next_area(true, window, cx));
    on_workspace::<NextTerminal>(cx, shown, |d, _, cx| d.next_terminal(false, cx));
    on_workspace::<PreviousTerminal>(cx, shown, |d, _, cx| d.next_terminal(true, cx));
    on_workspace::<Session1>(cx, shown, |d, window, cx| d.nth_session(0, window, cx));
    on_workspace::<Session2>(cx, shown, |d, window, cx| d.nth_session(1, window, cx));
    on_workspace::<Session3>(cx, shown, |d, window, cx| d.nth_session(2, window, cx));
    on_workspace::<Session4>(cx, shown, |d, window, cx| d.nth_session(3, window, cx));
    on_workspace::<Session5>(cx, shown, |d, window, cx| d.nth_session(4, window, cx));
    on_workspace::<Session6>(cx, shown, |d, window, cx| d.nth_session(5, window, cx));
    on_workspace::<Session7>(cx, shown, |d, window, cx| d.nth_session(6, window, cx));
    on_workspace::<Session8>(cx, shown, |d, window, cx| d.nth_session(7, window, cx));
    on_workspace::<Session9>(cx, shown, |d, window, cx| d.nth_session(8, window, cx));
}

/// Do `f` to the desk on each `A`, once the action's dispatch is over: a
/// key or a menu dispatches in the window, which is lent to that dispatch
/// until it ends, so updating the window from inside it fails.
/// The whole window drawn at `scale` percent, kept for the next run.
fn rescale(d: &mut Desk, scale: u16, cx: &mut Context<Desk>) {
    if d.setting_locked_on(crate::hub::Host::HERE, &["scale"]) {
        return;
    }
    d.settings.scale = scale;
    d.save_settings();
    cx.notify();
}

fn on<A: Action>(cx: &mut App, shown: &Shown, f: fn(&mut Desk, &mut Window, &mut Context<Desk>)) {
    let shown = shown.clone();
    cx.on_action(move |_: &A, cx| {
        let shown = shown.clone();
        cx.defer(move |cx| {
            shown.update(cx, f);
        });
    });
}

fn on_workspace<A: Action>(
    cx: &mut App,
    shown: &Shown,
    f: fn(&mut Desk, &mut Window, &mut Context<Desk>),
) {
    let shown = shown.clone();
    cx.on_action(move |_: &A, cx| {
        let shown = shown.clone();
        cx.defer(move |cx| {
            shown.update(cx, move |d, window, cx| {
                if !d.welcome_shown() {
                    f(d, window, cx);
                }
            });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_of_yours_replaces_your_last_for_that_action_and_a_broken_file_is_left_alone() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        let mine = |key: &str| Keys::Yours {
            key: key.into(),
            when: None,
        };
        set_yours(home, "palette", mine("cmd-shift-k")).unwrap();
        let list = set_yours(home, "palette", mine("cmd-y")).unwrap();
        assert_eq!(list.len(), 1);
        let (loaded, refused) = yours(home);
        assert_eq!(loaded[0].key, "cmd-y");
        assert!(refused.is_none());
        // Taken away, its keys go to nothing; given back, nothing of yours is left.
        let list = set_yours(home, "palette", Keys::Off(vec!["cmd-k".into()])).unwrap();
        assert_eq!((list.len(), list[0].action.as_str()), (1, "-palette"));
        assert!(
            set_yours(home, "palette", Keys::Defaults)
                .unwrap()
                .is_empty()
        );
        // Where it holds is kept with it; every action given back empties the file.
        let when = Some("Terminal".to_owned());
        let list = set_yours(
            home,
            "clear_terminal",
            Keys::Yours {
                key: "ctrl-l".into(),
                when: when.clone(),
            },
        )
        .unwrap();
        assert_eq!(list[0].when, when);
        set_yours(home, "palette", mine("cmd-y")).unwrap();
        assert!(forget_yours(home).unwrap().is_empty());
        assert!(yours(home).0.is_empty());
        std::fs::write(home.join("keybindings.json"), "{ not json").unwrap();
        assert!(yours(home).1.is_some());
        assert!(set_yours(home, "palette", Keys::Defaults).is_err());
        assert!(forget_yours(home).is_err());
        assert_eq!(
            std::fs::read_to_string(home.join("keybindings.json")).unwrap(),
            "{ not json"
        );
    }

    #[test]
    fn each_name_a_binding_can_take_is_an_action() {
        for (name, _, _) in ACTIONS {
            assert!(action(name).is_some(), "{name}");
        }
        assert!(action("no_such_action").is_none());
    }

    #[test]
    fn keys_clash_only_with_the_same_keys_where_they_hold_alike() {
        let b = |name, keys: &str, when: Option<&str>| Bound {
            name,
            does: name,
            keys: keys.into(),
            when: when.map(Into::into),
            yours: false,
        };
        let all = [
            b("drawer", "⌘+J", None),
            b("review", "⌘+J", None),
            b("next_terminal", "⌘+}", Some("Terminal")),
            b("next_session", "⌘+}", None),
            b("issues", "", None),
            b("pull_requests", "", None),
        ];
        assert_eq!(clash(&all, &all[0]).map(|b| b.name), Some("review"));
        assert_eq!(clash(&all, &all[1]).map(|b| b.name), Some("drawer"));
        assert!(clash(&all, &all[2]).is_none());
        assert!(clash(&all, &all[4]).is_none());
    }

    #[test]
    fn a_when_of_yours_reads_as_the_window_s_key_contexts() {
        let b: Binding = serde_json::from_str(
            r#"{"key":"cmd-}","action":"next_terminal","when":"Terminal && !Composer"}"#,
        )
        .unwrap();
        let when = b.when.unwrap();
        assert!(gpui::KeyBindingContextPredicate::parse(&when).is_ok());
        assert!(gpui::KeyBindingContextPredicate::parse("Terminal &&").is_err());
        assert!(when.contains(crate::desk::runs::CONTEXT));
    }

    #[test]
    fn snapshot_keystroke_converts_recorder_symbols_to_gpui_keys() {
        assert_eq!(
            snapshot_keystroke("⌃+⇧+⌘+W"),
            Some("ctrl-shift-cmd-w".into())
        );
        assert_eq!(snapshot_keystroke("⌥+⌘+S"), Some("alt-cmd-s".into()));
        assert_eq!(
            snapshot_keystroke("cmd-shift-4"),
            Some("cmd-shift-4".into())
        );
        assert_eq!(snapshot_keystroke("   "), None);
    }
}
