//! Settings › Voice (`SetVoice.dc.html`): macOS Microphone & Speech
//! Recognition permissions, live 4-step composer preview, Apple's on-device
//! dictation settings (including microphone selection and `KeyRecorder`),
//! transcript cleanup, and global + project dictionaries.

use gpui::{AnyElement, Context, FontWeight, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        ButtonSize, ButtonVariant,
        tabs::{Tabs, TabsTrigger, TabsVariant},
    },
    t3::{
        composer::{VoiceInputPill, VoiceState, VoiceTexts},
        workspace::{Permission, PermissionChecklist, PermissionTexts, settings::SettingsSection},
    },
    tokens::ColorRole,
    u0::{
        primitives::{KeyRecorder, key_recorder::keystroke},
        settings::{DictionaryEditor, DictionaryTexts},
    },
};

use super::srow::{SGroup, SRow, carbon_page_with_tail, whole_row};
use crate::{
    desk::{Desk, Place},
    fonts::{Faces, Weighted as _},
    hub::Host,
    keys::{self, Keys},
    settings::{Voice, VoiceKey},
    theme, ui, voice,
};

#[cfg(target_os = "macos")]
fn microphone_granted() -> bool {
    use objc2::{msg_send, runtime::AnyClass};
    use objc2_foundation::NSString;
    let Some(cls) = AnyClass::get(c"AVCaptureDevice") else {
        return false;
    };
    let media = NSString::from_str("soun");
    // SAFETY: `AVCaptureDevice authorizationStatusForMediaType:` returns NSInteger (3 = Authorized).
    let status: isize = unsafe { msg_send![cls, authorizationStatusForMediaType: &*media] };
    status == 3
}

#[cfg(not(target_os = "macos"))]
fn microphone_granted() -> bool {
    true
}

#[cfg(target_os = "macos")]
fn speech_granted() -> bool {
    use objc2::{msg_send, runtime::AnyClass};
    let Some(cls) = AnyClass::get(c"SFSpeechRecognizer") else {
        return false;
    };
    // SAFETY: `SFSpeechRecognizer authorizationStatus` returns NSInteger (3 = Authorized).
    let status: isize = unsafe { msg_send![cls, authorizationStatus] };
    status == 3
}

#[cfg(not(target_os = "macos"))]
fn speech_granted() -> bool {
    true
}

#[cfg(target_os = "macos")]
fn input_microphones() -> Vec<String> {
    use objc2::{msg_send, runtime::AnyClass};
    use objc2_foundation::{NSArray, NSObject, NSString};
    let Some(cls) = AnyClass::get(c"AVCaptureDevice") else {
        return Vec::new();
    };
    let media = NSString::from_str("soun");
    // SAFETY: `devicesWithMediaType:` returns an NSArray of AVCaptureDevice on macOS.
    let devices: objc2::rc::Retained<NSArray<NSObject>> =
        unsafe { msg_send![cls, devicesWithMediaType: &*media] };
    devices
        .iter()
        .filter_map(|dev| {
            let name: objc2::rc::Retained<NSString> = unsafe { msg_send![&*dev, localizedName] };
            let s = name.to_string();
            (!s.trim().is_empty()).then_some(s)
        })
        .collect()
}

#[cfg(not(target_os = "macos"))]
fn input_microphones() -> Vec<String> {
    Vec::new()
}

fn open_voice_privacy(pane: &str) {
    #[cfg(target_os = "macos")]
    {
        let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = pane;
}

impl Desk {
    /// The Voice page, found among the settings by `query`.
    pub(super) fn voice_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Voice::default();
        let v = &self.settings.voice;

        let perms = PermissionChecklist::new(
            "voice-permissions",
            [
                Permission::new(
                    crate::tr("Microphone"),
                    crate::tr("To hear you while you dictate."),
                    microphone_granted(),
                ),
                Permission::new(
                    crate::tr("Speech Recognition"),
                    crate::tr("Apple's recognizer, on this Mac, turns what you say into text."),
                    speech_granted(),
                ),
            ],
        )
        .texts(PermissionTexts {
            granted: crate::tr("Granted"),
            open: crate::tr("Open settings"),
        })
        .on_open_settings(|ix, _, _| {
            open_voice_privacy(if ix == 0 {
                "Privacy_Microphone"
            } else {
                "Privacy_SpeechRecognition"
            });
        });

        let preview = self.voice_preview(faces, cx);

        let permissions_group = SGroup::of(
            crate::tr("Permissions"),
            vec![whole_row(
                "voice-perms-row",
                "permissions microphone speech recognition",
                perms,
            )],
        )
        .description(crate::tr("macOS asks once."));

        let preview_group = SGroup::of(
            crate::tr("Preview"),
            vec![whole_row(
                "voice-preview-row",
                "preview listening transcribing cleaned up denied",
                preview,
            )],
        )
        .description(crate::tr(
            "How dictation shows in the composer at each step.",
        ));

        let dictation = SGroup::new(
            crate::tr("Dictation"),
            vec![
                SRow::new("voice.recognizer", crate::tr("Recognizer"))
                    .description(crate::tr(
                        "The system's on-device recognizer. Its languages are the ones macOS has for dictation.",
                    ))
                    .control(
                        ui::text(faces, crate::tr("Apple · on this Mac"))
                            .text_size(px(crate::style::BODY))
                            .text_color(theme::text2()),
                    ),
                self.language_srow(cx),
                self.dictation_key_srow(cx),
                self.global_segmented_srow(
                    "voice.key",
                    "How the key works",
                    "Auto: hold to talk, or tap to start and tap again to stop. Esc cancels.",
                    [
                        ("Auto", VoiceKey::Auto),
                        ("Toggle", VoiceKey::Toggle),
                        ("Hold", VoiceKey::Hold),
                    ],
                    v.key,
                    defaults.key,
                    |s, k| s.voice.key = k,
                    false,
                    cx,
                ),
                self.microphone_srow(cx),
                self.test_microphone_srow(faces, cx),
                self.voice_switch(
                    "voice.live_words",
                    "Show words while you speak",
                    "Off, the composer says it is listening until you stop.",
                    |v| &mut v.live_words,
                    cx,
                ),
            ],
        )
        .description(crate::tr(
            "Apple's speech recognition on this Mac. Nothing is downloaded, and no audio is sent anywhere.",
        ));

        let cleanup = SGroup::new(
            crate::tr("Cleanup"),
            vec![
                self.voice_switch(
                    "voice.no_fillers",
                    "Remove filler words",
                    "Done on this Mac, by the list below.",
                    |v| &mut v.no_fillers,
                    cx,
                ),
                self.voice_text(
                    "voice.fillers",
                    "Fillers",
                    "Words taken out, commas between.",
                    &self.pages.fillers,
                    faces,
                ),
                self.voice_switch(
                    "voice.clean",
                    "Tidy with the Writer",
                    "The Writer fixes punctuation and names. Off puts in what was heard.",
                    |v| &mut v.clean,
                    cx,
                ),
                self.writer_srow(faces, cx),
                self.voice_text(
                    "voice.correction_cue",
                    "Correction cue",
                    "Say this to take back the sentence you just said.",
                    &self.pages.cue,
                    faces,
                ),
            ],
        )
        .description(crate::tr(
            "What happens to a transcript before it lands in the composer.",
        ));

        let dictionary = self.dictionary_section(query, faces, cx);
        carbon_page_with_tail(
            self.page_id("settings-voice"),
            super::Tab::Voice.title(),
            crate::tr(
                "Dictate prompts with Apple's speech recognition, on this Mac. Audio never leaves it; there is nothing to download.",
            ),
            self.carbon_settings_banner(super::Tab::Voice, cx),
            vec![permissions_group, preview_group, dictation, cleanup],
            dictionary,
            query,
            faces,
        )
    }

    fn voice_preview(&self, faces: &Faces, cx: &mut Context<Self>) -> AnyElement {
        let step = self.pages.voice_preview_tab.min(3);
        let desk = cx.entity();
        let pill = match step {
            0 => VoiceInputPill::new("voice-prev-pill", VoiceState::Recording).seconds(3),
            1 => VoiceInputPill::new("voice-prev-pill", VoiceState::Transcribing),
            2 => VoiceInputPill::new("voice-prev-pill", VoiceState::Cleaning),
            _ => VoiceInputPill::new("voice-prev-pill", VoiceState::Error)
                .error(crate::tr("Speech recognition is not allowed.")),
        }
        .texts(VoiceTexts {
            recording: crate::tr("Recording"),
            starting: crate::tr("Starting…"),
            downloading: std::rc::Rc::new(|n| {
                crate::tr_with("Downloading model %{n}%", &[("n", &n.to_string())])
            }),
            transcribing: crate::tr("Transcribing…"),
            cleaning: crate::tr("Cleaning up…"),
            failed: crate::tr("Voice input failed"),
            dismiss: crate::tr("Dismiss"),
            discard: crate::tr("Discard recording"),
            stop: crate::tr("Stop recording"),
        });

        let sample_text = match step {
            2 => crate::tr("Rename the theme tokens so g90 matches."),
            _ => crate::tr("Rename the theme tokens so g90 matches"),
        };

        div()
            .flex()
            .flex_col()
            .w_full()
            .gap(px(16.))
            .child(
                Tabs::new("voice-preview-tabs")
                    .variant(TabsVariant::Line)
                    .label(crate::tr("Dictation preview state"))
                    .value(step.to_string())
                    .trigger(TabsTrigger::new("0", crate::tr("Listening")))
                    .trigger(TabsTrigger::new("1", crate::tr("Transcribing")))
                    .trigger(TabsTrigger::new("2", crate::tr("Cleaned up by the Writer")))
                    .trigger(TabsTrigger::new("3", crate::tr("Speech not allowed")))
                    .on_value_change(move |v, _, cx| {
                        if let Ok(ix) = v.parse::<usize>() {
                            desk.update(cx, |this, cx| {
                                this.pages.voice_preview_tab = ix.min(3);
                                cx.notify();
                            });
                        }
                    }),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .p(px(16.))
                    .bg(theme::role(ColorRole::Field02))
                    .border_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .child(
                        ui::text(faces, sample_text)
                            .text_size(px(crate::style::BODY))
                            .line_height(px(22.))
                            .text_color(theme::role(ColorRole::TextPrimary)),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(12.))
                            .child(
                                ui::text(faces, "Claude · Opus")
                                    .text_size(px(crate::style::CAPTION))
                                    .text_color(theme::text2()),
                            )
                            .child(pill),
                    ),
            )
            .into_any_element()
    }

    /// A switch for one of dictation's settings.
    fn voice_switch(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        of: fn(&mut Voice) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> SRow {
        let now = *of(&mut self.settings.voice.clone());
        let default = *of(&mut Voice::default());
        let (set, reset) = (cx.entity(), cx.entity());
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default, move |_, cx| {
                reset.update(cx, |d, cx| {
                    *of(&mut d.settings.voice) = default;
                    d.save_settings();
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                set.update(cx, |d, cx| {
                    *of(&mut d.settings.voice) = on;
                    d.save_settings();
                    cx.notify();
                });
            })
    }

    /// A line for one of dictation's settings, kept as it is typed.
    fn voice_text(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        field: &gpui::Entity<u0ui::components::input::InputState>,
        faces: &Faces,
    ) -> SRow {
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .text_input(field, faces, false)
    }

    /// The language dictation listens for, among those macOS hears: as the
    /// system's (none), or one chosen.
    fn language_srow(&self, cx: &mut Context<Self>) -> SRow {
        let mut choices = vec![(crate::tr("As the system"), None)];
        choices.extend(voice::languages().iter().map(|l| {
            (
                SharedString::from(l.name().to_string()),
                Some(l.tag().to_string()),
            )
        }));
        let now = self.settings.voice.language.clone();
        let (pick, reset) = (cx.entity(), cx.entity());
        self.local_srow(
            "voice.language",
            crate::tr("Language"),
            crate::tr(
                "The languages macOS has for dictation; add one in System Settings › Keyboard.",
            ),
        )
        .modified(now.is_some(), move |_, cx| {
            reset.update(cx, |d, cx| {
                d.settings.voice.language = None;
                d.save_settings();
                cx.notify();
            });
        })
        .select(choices, &now, move |tag, _, cx| {
            pick.update(cx, |d, cx| {
                d.settings.voice.language = tag;
                d.save_settings();
                cx.notify();
            });
        })
    }

    /// Inline `KeyRecorder` for the `"dictate"` action.
    fn dictation_key_srow(&self, cx: &mut Context<Self>) -> SRow {
        let bound = crate::keys::bound(cx, &self.keys_yours)
            .into_iter()
            .find(|b| b.name == "dictate");
        let keys_now = bound.as_ref().map(|b| b.keys.clone()).unwrap_or_default();
        let custom = bound.is_some_and(|b| b.yours);
        let off = keys::every_key_of(cx, "dictate");
        let (desk_rec, desk_reset) = (cx.entity(), cx.entity());
        let row = self
            .local_srow(
                "voice.dictation_key",
                crate::tr("Dictation key"),
                crate::tr(
                    "Auto: hold to talk, or tap to start and tap again to stop. Esc cancels.",
                ),
            )
            .also_policy_key("voice")
            .unreadable(self.keys_refused.is_some())
            .modified(custom, move |_, cx| {
                desk_reset.update(cx, |d, cx| {
                    d.set_keys("dictate", Keys::Defaults);
                    cx.notify();
                });
            });
        let key_locked = row.is_locked() || self.keys_refused.is_some();
        let mut recorder = KeyRecorder::new("voice-dictate-key-recorder")
            .label(crate::tr("Dictation key"))
            .value(keys_now)
            .texts([
                crate::tr("Press a shortcut…"),
                crate::tr("Not set"),
                crate::tr("Esc to cancel"),
                crate::tr("Click, then press the keys"),
                crate::tr("Clear shortcut"),
            ]);
        if !key_locked {
            recorder = recorder.on_value_change(move |combo, _, cx| {
                let off = off.clone();
                desk_rec.update(cx, |d, cx| {
                    let k = if combo.is_empty() {
                        Keys::Off(off)
                    } else {
                        Keys::Yours {
                            key: keystroke(&combo),
                            when: None,
                        }
                    };
                    d.set_keys("dictate", k);
                    cx.notify();
                });
            });
        }
        row.control(
            div()
                .relative()
                .key_context("KeyRecorder")
                .when(key_locked, |d| d.opacity(0.5))
                .child(recorder)
                .when(key_locked, |d| {
                    d.child(
                        div()
                            .id("voice-dictate-key-disabled")
                            .absolute()
                            .inset_0()
                            .cursor_not_allowed()
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            }),
                    )
                }),
        )
    }

    fn microphone_srow(&self, cx: &mut Context<Self>) -> SRow {
        let mics = input_microphones();
        let mut choices: Vec<(SharedString, Option<String>)> =
            vec![(crate::tr("System default"), None)];
        for mic in &mics {
            choices.push((SharedString::from(mic.clone()), Some(mic.clone())));
        }
        let now = self.settings.voice.microphone.clone();
        if let Some(chosen) = &now
            && !choices.iter().any(|(_, v)| v.as_ref() == Some(chosen))
        {
            choices.push((SharedString::from(chosen.clone()), Some(chosen.clone())));
        }
        let (pick, reset) = (cx.entity(), cx.entity());
        self.local_srow(
            "voice.microphone",
            crate::tr("Microphone"),
            crate::tr("Falls back to the built-in microphone when this one is disconnected."),
        )
        .modified(now.is_some(), move |_, cx| {
            reset.update(cx, |d, cx| {
                d.settings.voice.microphone = None;
                d.save_settings();
                cx.notify();
            });
        })
        .select(choices, &now, move |picked, _, cx| {
            pick.update(cx, |d, cx| {
                d.settings.voice.microphone = picked;
                d.save_settings();
                cx.notify();
            });
        })
    }

    fn test_microphone_srow(&self, faces: &Faces, cx: &mut Context<Self>) -> SRow {
        let desk = cx.entity();
        let has_mic = !input_microphones().is_empty();
        let feedback = self.pages.voice_test.clone();
        let mic_name = self
            .settings
            .voice
            .microphone
            .clone()
            .unwrap_or_else(|| crate::tr("System default").to_string());
        let feedback_text = feedback.map_or_else(
            || crate::tr("Check that macOS can hear your chosen microphone."),
            SharedString::from,
        );
        self.local_srow(
            "voice.test_mic",
            crate::tr("Test microphone"),
            feedback_text,
        )
        .control(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .when(self.pages.voice_test.is_some(), |d| {
                    d.child(
                        ui::fine(
                            faces,
                            crate::tr(if has_mic { "Ready" } else { "Unavailable" }),
                        )
                        .text_color(theme::text2()),
                    )
                })
                .child(
                    super::srow::button("voice-mic-test", crate::tr("Test"), ui::Weight::Secondary)
                        .on_click(move |_, _, cx| {
                            let mic_name = mic_name.clone();
                            desk.update(cx, |d, cx| {
                                d.pages.voice_test = Some(if !microphone_granted() {
                                    crate::tr("Grant Microphone access above to test audio input.")
                                        .to_string()
                                } else if has_mic {
                                    crate::tr_with("Input ready on %{mic}.", &[("mic", &mic_name)])
                                        .to_string()
                                } else {
                                    crate::tr("No audio input device found.").to_string()
                                });
                                cx.notify();
                            });
                        }),
                ),
        )
    }

    /// The writer that tidies a transcript: chosen in one place, Writing.
    fn writer_srow(&self, faces: &Faces, cx: &mut Context<Self>) -> SRow {
        let desk = cx.entity();
        self.local_srow(
            "voice.writer",
            crate::tr("Writer"),
            crate::tr("Chosen in one place, Writing."),
        )
        .control(
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    crate::ui::text(faces, self.writer_shown_on(crate::hub::Host::HERE))
                        .text_size(px(crate::style::BODY)),
                )
                .child(
                    u0ui::components::Button::new("voice-writer", crate::tr("Change in Writing"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, window, cx| {
                            desk.update(cx, |d, cx| {
                                d.pick_settings_tab(super::Tab::Writing, window, cx);
                            });
                        }),
                ),
        )
    }

    /// Global and active-project dictionaries.
    fn dictionary_section(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let title = crate::tr("Dictionary");
        let about = crate::tr(
            "Names dictation should spell your way; “heard = written” writes what is heard otherwise. A project can add its own.",
        );
        let q = query.to_lowercase();
        if !q.is_empty() && !title.to_lowercase().contains(&q) && !about.to_lowercase().contains(&q)
        {
            return None;
        }
        let w = cx.entity().downgrade();
        let texts = DictionaryTexts {
            placeholder: crate::tr("Add a word or name dictation should know"),
            input: crate::tr("New word"),
            add: crate::tr("Add"),
            remove: std::rc::Rc::new(|w| crate::tr_with("Remove %{word}", &[("word", &w)])),
            count: std::rc::Rc::new(|n| crate::tr_with("%{n} words", &[("n", &n.to_string())])),
        };
        let global_locked = crate::policy::locked("voice.dictionary").is_some()
            || crate::policy::locked("voice").is_some()
            || crate::policy::current().is_err()
            || self.settings_readonly(Host::HERE);
        let mut global_editor = DictionaryEditor::new("voice-dictionary")
            .label(crate::tr("Your words"))
            .words(self.settings.voice.dictionary.iter().cloned())
            .texts(texts.clone());
        if !global_locked {
            global_editor = global_editor.on_change(move |words, _, cx| {
                let _ = w.update(cx, |d, cx| {
                    d.settings.voice.dictionary = words.iter().map(ToString::to_string).collect();
                    d.save_settings();
                    cx.notify();
                });
            });
        }
        let global_editor = div()
            .relative()
            .w_full()
            .when(global_locked, |d| d.opacity(0.5))
            .child(global_editor)
            .when(global_locked, |d| {
                d.child(
                    div()
                        .id("voice-dictionary-disabled")
                        .absolute()
                        .inset_0()
                        .cursor_not_allowed()
                        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                            cx.stop_propagation();
                        }),
                )
            });

        let project_place = (self.pages.on == Host::HERE)
            .then(|| self.pages.scope.clone())
            .flatten()
            .map(|f| Place::new(Host::HERE, f))
            .or_else(|| self.chosen_project())
            .or_else(|| self.projects().into_iter().find(|p| !self.is_scratch(p)))
            .filter(|p| {
                !p.folder.as_os_str().is_empty() && !self.is_scratch(p) && !self.prefs(p).archived
            });
        let project_section = project_place.map(|place| {
            let proj_locked = crate::policy::locked("prefs").is_some()
                || crate::policy::current().is_err()
                || self.settings_readonly(place.host);
            let name = self.project_name(&place);
            let words: Vec<String> = self.prefs(&place).dictionary;
            let wp = cx.entity().downgrade();
            let mut editor = DictionaryEditor::new("voice-project-dictionary")
                .label(crate::tr_with("%{name} project", &[("name", &name)]))
                .words(words)
                .texts(texts);
            if !proj_locked {
                let save_place = place;
                editor = editor.on_change(move |words, _, cx| {
                    let place = save_place.clone();
                    let _ = wp.update(cx, |d, cx| {
                        d.settings_on_mut(place.host)
                            .prefs
                            .entry(place.folder.clone())
                            .or_default()
                            .dictionary = words.iter().map(ToString::to_string).collect();
                        d.save_settings_on(place.host);
                        d.speech = None;
                        cx.notify();
                    });
                });
            }
            let editor = div()
                .relative()
                .w_full()
                .when(proj_locked, |d| d.opacity(0.5))
                .child(editor)
                .when(proj_locked, |d| {
                    d.child(
                        div()
                            .id("voice-project-dictionary-disabled")
                            .absolute()
                            .inset_0()
                            .cursor_not_allowed()
                            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| {
                                cx.stop_propagation();
                            }),
                    )
                });
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .px(px(20.))
                .py(px(16.))
                .border_t_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(
                    ui::text(faces, crate::tr_with("%{name} project", &[("name", &name)]))
                        .text_size(px(crate::style::BODY))
                        .weight(FontWeight::SEMIBOLD),
                )
                .child(editor)
        });

        Some(
            SettingsSection::new(title)
                .description(about)
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.))
                        .px(px(20.))
                        .py(px(16.))
                        .child(
                            ui::text(faces, crate::tr("Your words"))
                                .text_size(px(crate::style::BODY))
                                .weight(FontWeight::SEMIBOLD),
                        )
                        .child(global_editor),
                )
                .children(project_section)
                .into_any_element(),
        )
    }
}
