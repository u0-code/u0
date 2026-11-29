//! Dictating into the composer: listening on ⇧⌘D or gpui-kit's speech
//! button, what is heard shown as it comes, put in once it ends (cleaned
//! up by the writer where you asked); and reading aloud.

use std::time::{Duration, Instant};

use gpui::component::speech::{
    SpeechError, SpeechEvent, SpeechState, SpeechStatus, SystemRecognizer,
};
use gpui::{AppContext as _, Context, Entity, SharedString, Subscription, Window};

use super::Desk;
use crate::{settings::VoiceKey, voice};

/// The system's speech recognition, as your settings ask it to listen: the
/// state the speech button and the key start and stop, what it says heard
/// by the desk. Made again when those settings change.
pub struct Speech {
    pub state: Entity<SpeechState>,
    pub error: Option<SharedString>,
    words_stamp: Vec<String>,
    _heard: Subscription,
}

/// Dictation under way.
pub struct Dictation {
    /// All heard so far.
    pub heard: String,
    /// When it began, which tells a tap of the key from a hold.
    since: Instant,
    /// The key that began it is still down.
    held: bool,
    /// The session this dictation belongs to.
    pub session: Option<u64>,
    /// What was heard is with the writer to be cleaned up.
    pub cleaning: Option<String>,
}

impl Dictation {
    /// Dictation begun now, by the key (`held`) or the button, in `session`.
    fn new(held: bool, session: Option<u64>) -> Self {
        Self {
            heard: String::new(),
            since: Instant::now(),
            held,
            session,
            cleaning: None,
        }
    }
}

pub(crate) fn append_dictated(dst: &mut String, text: &str) {
    if text.is_empty() {
        return;
    }
    if dst.chars().last().is_some_and(|c| !c.is_whitespace()) {
        dst.push(' ');
    }
    dst.push_str(text);
}

/// Held this long, the dictation key listens till it is let go.
const HOLD: Duration = Duration::from_millis(400);

impl Desk {
    /// Project-specific dictionary lines (`prefs.dictionary`) for the active project.
    fn active_project_dictionary(&self) -> Vec<String> {
        let Some(place) = self.chosen_project() else {
            return Vec::new();
        };
        if self.is_scratch(&place) {
            return Vec::new();
        }
        self.prefs(&place).dictionary
    }

    /// The speech recognition dictation goes through, made as your
    /// settings say where there is none yet.
    pub(crate) fn speech(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<SpeechState> {
        let extra = self.active_project_dictionary();
        let combined: Vec<String> = self
            .settings
            .voice
            .dictionary
            .iter()
            .chain(extra.iter())
            .cloned()
            .collect();
        if self.dictation.is_none()
            && self
                .speech
                .as_ref()
                .is_some_and(|s| s.words_stamp != combined)
        {
            self.speech = None;
        }
        if let Some(s) = &self.speech {
            return s.state.clone();
        }
        let v = &self.settings.voice;
        let (words, _) = voice::dictionary(&combined);
        let mut recognizer = SystemRecognizer::new().expected_phrases(words);
        if let Some(language) = &v.language {
            recognizer = recognizer.locale(language.clone());
        }
        let state = cx.new(|cx| SpeechState::new(cx).recognizer(recognizer));
        let heard = cx.subscribe_in(&state, window, |this, _, e, window, cx| {
            this.heard(e, window, cx);
        });
        self.speech = Some(Speech {
            state: state.clone(),
            error: None,
            words_stamp: combined,
            _heard: heard,
        });
        state
    }

    /// Clear any `.tc-dict--failed` error banner shown above the composer.
    pub(crate) fn dismiss_dictation_error(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = &mut self.speech
            && s.error.take().is_some()
        {
            cx.notify();
        }
    }

    fn composer_shows_dictation(&self) -> bool {
        self.guest_machine().is_none() && self.has_writable_composer()
    }

    /// Active dictation belonging to the session currently on screen.
    pub(crate) fn current_dictation(&self) -> Option<&Dictation> {
        self.dictation
            .as_ref()
            .filter(|d| d.session.is_none() || d.session == self.current)
    }

    /// Start dictating into the active thread composer (`held` when started by
    /// the keyboard shortcut so push-to-talk release detection applies).
    pub(crate) fn start_composer_dictation(
        &mut self,
        held: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.composer_shows_dictation() {
            return;
        }
        if let Some(prev) = self.dictation.take() {
            if let Some(s) = &self.speech {
                s.state.update(cx, SpeechState::cancel);
            }
            if let Some(heard) = prev.cleaning {
                self.deliver_dictated(prev.session, &heard, window, cx);
            }
        }
        self.ensure_thread_session(window, cx);
        let composer = gpui::Focusable::focus_handle(self.composer.input.read(cx), cx);
        window.focus(&composer, cx);
        self.dictation = Some(Dictation::new(held, self.current));
        let speech = self.speech(window, cx);
        if let Some(s) = &mut self.speech {
            s.error = None;
        }
        speech.update(cx, SpeechState::start);
        cx.notify();
    }

    /// The dictation key: begin listening for the composer, or finish.
    /// Elsewhere than a writable composer, macOS's own dictation types into
    /// the field that has the keys.
    pub(crate) fn dictate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let composer = gpui::Focusable::focus_handle(self.composer.input.read(cx), cx);
        match self.current_dictation() {
            // A key held down repeats; only a new press finishes.
            Some(d) if d.held => {}
            Some(_) => self.finish_dictation(cx),
            None => {
                if !self.composer_shows_dictation() || !composer.contains_focused(window, cx) {
                    crate::macos::dictate();
                    return;
                }
                self.start_composer_dictation(true, window, cx);
            }
        }
    }

    /// The dictation key let go: where it was held to talk, that is the
    /// end.
    pub(crate) fn dictate_key_up(&mut self, cx: &mut Context<Self>) {
        let Some(d) = &mut self.dictation else {
            return;
        };
        let was_held = std::mem::replace(&mut d.held, false);
        let hold = match self.settings.voice.key {
            VoiceKey::Hold => true,
            VoiceKey::Auto => d.since.elapsed() >= HOLD,
            VoiceKey::Toggle => false,
        };
        if was_held && hold && d.cleaning.is_none() {
            self.finish_dictation(cx);
        }
    }

    fn not_allowed(&mut self, cx: &mut Context<Self>) {
        self.dictation = None;
        let inline = self.composer_shows_dictation() && self.speech.is_some();
        if let Some(s) = &mut self.speech {
            s.error = Some(crate::tr(
                "Not heard — u0 may not use speech recognition. Allow Speech Recognition and Microphone in System Settings › Privacy & Security.",
            ));
        }
        if !inline {
            self.trouble(
                crate::tr("u0 may not use speech recognition"),
                Some(
                    crate::tr(
                        "Allow Speech Recognition and Microphone in System Settings › Privacy & Security.",
                    )
                    .into(),
                ),
                None,
            );
        }
        cx.notify();
    }

    /// Stop listening: what was heard goes in once it ends. Asked again
    /// while the writer cleans it up, what was heard goes in as it was;
    /// asked before it listened, it is let go.
    pub(crate) fn finish_dictation(&mut self, cx: &mut Context<Self>) {
        let Some(speech) = self.speech.as_ref().map(|s| s.state.clone()) else {
            return;
        };
        if speech.read(cx).status() == SpeechStatus::Recording {
            speech.update(cx, SpeechState::stop);
        } else if let Some(d) = self.dictation.take() {
            speech.update(cx, SpeechState::cancel);
            if let Some(heard) = d.cleaning {
                self.queue_dictated(d.session, &heard);
            }
        }
        cx.notify();
    }

    /// Stop listening and let what was heard go; or, while the writer
    /// cleans it up, put it in as it was heard.
    pub(crate) fn cancel_dictation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(d) = self.dictation.take() {
            if let Some(s) = &self.speech {
                s.state.update(cx, SpeechState::cancel);
            }
            if let Some(heard) = d.cleaning {
                self.deliver_dictated(d.session, &heard, window, cx);
            }
        }
        cx.notify();
    }

    /// What speech recognition said. Begun from the speech button, it is
    /// dictation into the composer from here on.
    fn heard(&mut self, said: &SpeechEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.dictation.is_none()
            && self.composer_shows_dictation()
            && matches!(said, SpeechEvent::Started | SpeechEvent::Error(_))
        {
            self.ensure_thread_session(window, cx);
            let composer = gpui::Focusable::focus_handle(self.composer.input.read(cx), cx);
            window.focus(&composer, cx);
            self.dictation = Some(Dictation::new(false, self.current));
        }
        let extra = self.active_project_dictionary();
        let Some(d) = &mut self.dictation else {
            return;
        };
        let heard = match said {
            SpeechEvent::Started => {
                if let Some(s) = &mut self.speech {
                    s.error = None;
                }
                cx.notify();
                return;
            }
            SpeechEvent::Cancelled => return,
            SpeechEvent::Partial(words) => {
                d.heard = words.to_string();
                cx.notify();
                return;
            }
            SpeechEvent::Final(text) => text.to_string(),
            SpeechEvent::Error(SpeechError::PermissionDenied) => return self.not_allowed(cx),
            // What was heard before a fault is kept.
            SpeechEvent::Error(_) if !d.heard.is_empty() => d.heard.clone(),
            SpeechEvent::Error(why) => {
                let (pill_msg, detail) = match why {
                    SpeechError::Unsupported => (
                        crate::tr(
                            "Not heard — Language not on this Mac: add it in System Settings › Keyboard › Dictation.",
                        ),
                        crate::tr(
                            "Language not on this Mac: add it in System Settings › Keyboard › Dictation.",
                        )
                        .into(),
                    ),
                    other => (
                        crate::tr_with("Not heard — %{why}", &[("why", &other)]),
                        other.to_string(),
                    ),
                };
                self.dictation = None;
                let inline = self.composer_shows_dictation() && self.speech.is_some();
                if let Some(s) = &mut self.speech {
                    s.error = Some(pill_msg);
                }
                if !inline {
                    self.trouble(crate::tr("u0 couldn't hear that"), Some(detail), None);
                }
                cx.notify();
                return;
            }
        };
        let text = voice::tidy(&heard, &self.settings.voice, &extra);
        let target = d.session.or(self.current);
        match target {
            Some(key) if self.settings.voice.clean && !text.is_empty() => {
                d.session = Some(key);
                d.cleaning = Some(text.clone());
                self.ask_writer(key, crate::writer::Ask::Transcript { heard: text });
            }
            session => {
                self.dictation = None;
                self.deliver_dictated(session, &text, window, cx);
            }
        }
        cx.notify();
    }

    /// The writer's clean copy of `heard` for `key`, put in unless you went on
    /// without it.
    pub(super) fn cleaned(
        &mut self,
        key: u64,
        heard: &str,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dictation.as_ref().is_some_and(|d| {
            d.cleaning.as_deref() == Some(heard) && d.session.unwrap_or(key) == key
        }) {
            let session = self.dictation.take().and_then(|d| d.session).or(Some(key));
            self.deliver_dictated(
                session,
                if text.is_empty() { heard } else { text },
                window,
                cx,
            );
        }
    }

    /// Put `text` into `session`'s draft (the live composer when `session` is
    /// on screen, else `s.meta.unsent`).
    pub(crate) fn deliver_dictated(
        &mut self,
        session: Option<u64>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if text.is_empty() {
            return;
        }
        if session.is_none() || self.current == session {
            if self.session().is_none_or(|s| !self.session_shut(s)) {
                self.put_dictated(text, window, cx);
            }
            return;
        }
        if let Some(key) = session
            && self.sessions.at(key).is_some_and(|s| !self.session_shut(s))
            && let Some(s) = self.sessions.at_mut(key)
        {
            append_dictated(&mut s.meta.unsent, text);
            self.save_index();
        }
    }

    /// Queue `text` for `session` from paths without `Window` access.
    pub(crate) fn queue_dictated(&mut self, session: Option<u64>, text: &str) {
        if text.is_empty() {
            return;
        }
        if session.is_none() || self.current == session {
            if self.session().is_none_or(|s| !self.session_shut(s)) {
                match &mut self.composer.pending_dictated {
                    Some((prev_s, prev)) if *prev_s == session => append_dictated(prev, text),
                    slot => *slot = Some((session, text.to_owned())),
                }
            }
            return;
        }
        if let Some(key) = session
            && self.sessions.at(key).is_some_and(|s| !self.session_shut(s))
            && let Some(s) = self.sessions.at_mut(key)
        {
            append_dictated(&mut s.meta.unsent, text);
            self.save_index();
        }
    }

    /// `text` typed in the composer where its cursor is, a space before it
    /// where it follows a word.
    pub(crate) fn put_dictated(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        if text.is_empty() {
            return;
        }
        self.composer.input.update(cx, |i, cx| {
            let at = i.selected_range().start;
            let before = i.value();
            let space = before[..at.min(before.len())]
                .chars()
                .last()
                .is_some_and(|c| !c.is_whitespace());
            i.insert(
                if space {
                    format!(" {text}")
                } else {
                    text.to_owned()
                },
                window,
                cx,
            );
        });
    }

    /// Read aloud what is chosen in the composer, else the agent's last
    /// answer in the session on screen.
    pub(crate) fn read_aloud(&self, cx: &Context<Self>) {
        let chosen = self.composer.input.read(cx).selected_value().to_string();
        let text = if chosen.trim().is_empty() {
            self.session()
                .and_then(|s| {
                    s.items.iter().rev().find_map(|i| match i {
                        crate::session::Item::Agent(t) => Some(t.clone()),
                        _ => None,
                    })
                })
                .unwrap_or_default()
        } else {
            chosen
        };
        if !text.trim().is_empty() {
            voice::speak(&text);
        }
    }
}
