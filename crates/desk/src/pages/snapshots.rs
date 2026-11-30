//! Settings › Snapshots (`SetSnapShot.dc.html`): macOS Screen recording
//! and Accessibility permissions, the global capture shortcut, app exclusions,
//! and capture feedback.

use gpui::{AnyElement, Context, MouseButton, div, prelude::*};
use u0ui::{
    components::{ButtonVariant, form::FieldSize, input::Input as CarbonInput},
    t3::workspace::{Permission, PermissionChecklist, PermissionTexts},
    theme::LayerLevel,
    u0::primitives::KeyRecorder,
};

use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{desk::Desk, fonts::Faces, settings::Snapshots};

#[cfg(target_os = "macos")]
fn screen_recording_granted() -> bool {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
    }
    // SAFETY: CoreGraphics C preflight function with no side effects.
    unsafe { CGPreflightScreenCaptureAccess() }
}

#[cfg(not(target_os = "macos"))]
fn screen_recording_granted() -> bool {
    true
}

#[cfg(target_os = "macos")]
fn accessibility_granted() -> bool {
    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> bool;
    }
    // SAFETY: ApplicationServices C check with no side effects.
    unsafe { AXIsProcessTrusted() }
}

#[cfg(not(target_os = "macos"))]
fn accessibility_granted() -> bool {
    true
}

fn open_privacy_pane(pane: &str) {
    #[cfg(target_os = "macos")]
    {
        let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(not(target_os = "macos"))]
    let _ = pane;
}

impl Desk {
    /// Carbon `Snapshots` page (`SetSnapShot.dc.html`).
    pub(super) fn snapshots_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let s = &self.settings.snapshots;
        let def = Snapshots::default();

        let perms = PermissionChecklist::new(
            "snapshots-permissions",
            [
                Permission::new(
                    crate::tr("Screen recording"),
                    crate::tr("To capture the window you pick."),
                    screen_recording_granted(),
                ),
                Permission::new(
                    crate::tr("Accessibility"),
                    crate::tr("Needed only once Include app text is on."),
                    accessibility_granted(),
                ),
            ],
        )
        .texts(PermissionTexts {
            granted: crate::tr("Granted"),
            open: crate::tr("Open settings"),
        })
        .on_open_settings(|ix, _, _| {
            open_privacy_pane(if ix == 0 {
                "Privacy_ScreenCapture"
            } else {
                "Privacy_Accessibility"
            });
        });

        let (desk_key, desk_key_reset) = (cx.entity(), cx.entity());
        let key_now = s.keys.clone();
        let key_def = def.keys.clone();
        let mut keys_row = self
            .local_srow(
                "snapshots.keys",
                crate::tr("Take a snapshot"),
                crate::tr("Off u0's own keys and macOS Screenshot's (⇧⌘3–⇧⌘5). The composer's + › Add a window does the same without a shortcut."),
            )
            .modified(key_now != key_def, move |_, cx| {
                desk_key_reset.update(cx, |this, cx| {
                    this.settings.snapshots.keys.clone_from(&key_def);
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            });
        let keys_locked = keys_row.is_locked() || crate::policy::locked("snapshots").is_some();
        let mut key_recorder = KeyRecorder::new("snapshots-key-recorder")
            .label(crate::tr("Take a snapshot"))
            .value(key_now)
            .texts([
                crate::tr("Press a shortcut…"),
                crate::tr("Not set"),
                crate::tr("Esc to cancel"),
                crate::tr("Click, then press the keys"),
                crate::tr("Clear shortcut"),
            ]);
        if !keys_locked {
            key_recorder = key_recorder.on_value_change(move |combo, _, cx| {
                desk_key.update(cx, |this, cx| {
                    this.settings.snapshots.keys = combo.to_string();
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            });
        }
        keys_row = keys_row.control(
            div()
                .relative()
                .key_context("KeyRecorder")
                .when(keys_locked, |d| d.opacity(0.5))
                .child(key_recorder)
                .when(keys_locked, |d| {
                    d.child(
                        div()
                            .id("snapshots-keys-disabled")
                            .absolute()
                            .inset_0()
                            .cursor_not_allowed()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()),
                    )
                }),
        );

        let desk_never = cx.entity();
        let never_desc = if s.never_capture.is_empty() {
            crate::tr(
                "These apps are never captured, as image or text. Password managers and Keychain Access are always on the list.",
            )
        } else {
            crate::tr_with(
                "Never captured: %{apps}. Password managers and Keychain Access are always on the list.",
                &[("apps", &s.never_capture.join(", "))],
            )
        };
        let mut never_row = self
            .local_srow(
                "snapshots.never_capture",
                crate::tr("Never capture"),
                never_desc,
            )
            .also_policy_key("snapshots");
        let never_locked = never_row.is_locked();
        never_row = never_row.button(
            crate::tr(if self.pages.snap_never_editing && !never_locked {
                "Done"
            } else {
                "Edit apps"
            }),
            ButtonVariant::Tertiary,
            move |_, cx| {
                desk_never.update(cx, |this, cx| {
                    this.pages.snap_never_editing = !this.pages.snap_never_editing;
                    cx.notify();
                });
            },
        );

        let mut capture_rows = vec![
            self.snapshot_switch(
                "snapshots.shortcut",
                "Snapshot shortcut",
                "Listen for the shortcut below from any app.",
                |s| &mut s.shortcut,
                cx,
            )
            .into_search_row(),
            keys_row.into_search_row(),
            self.snapshot_switch(
                "snapshots.include_text",
                "Include app text",
                "Attach the window's text with the image. Asks for the Accessibility permission when you turn it on.",
                |s| &mut s.include_text,
                cx,
            )
            .into_search_row(),
            never_row.into_search_row(),
        ];
        if self.pages.snap_never_editing && !never_locked {
            capture_rows.push(whole_row(
                "snapshots-never-editor",
                "never capture exclude apps",
                div().w_full().child(
                    CarbonInput::new("snapshots-never-input", &self.pages.snap_never_input)
                        .label(crate::tr("App names, commas between"))
                        .placeholder(crate::tr("1Password, Keychain Access"))
                        .layer(LayerLevel::Two)
                        .size(FieldSize::Sm)
                        .disabled(never_locked),
                ),
            ));
        }

        let groups = vec![
            SGroup::of(
                crate::tr("Permissions"),
                vec![whole_row(
                    "snapshots-perms-row",
                    "permissions screen recording accessibility",
                    perms,
                )],
            )
            .description(crate::tr("macOS asks once for each.")),
            SGroup::of(crate::tr("Capture"), capture_rows)
                .description(crate::tr("What a snapshot grabs and how you start one.")),
            SGroup::new(
                crate::tr("Feedback"),
                vec![
                    self.snapshot_switch(
                        "snapshots.sound",
                        "Capture sound",
                        "A shutter sound when the window is grabbed.",
                        |s| &mut s.sound,
                        cx,
                    ),
                    self.snapshot_switch(
                        "snapshots.flash",
                        "Capture flash",
                        "The window flashes white once.",
                        |s| &mut s.flash,
                        cx,
                    ),
                    self.snapshot_switch(
                        "snapshots.animations",
                        "Capture animations",
                        "The thumbnail flies into the composer.",
                        |s| &mut s.animations,
                        cx,
                    ),
                ],
            )
            .description(crate::tr("What happens after a snapshot is taken.")),
        ];

        carbon_page(
            self.page_id("settings-snapshots"),
            super::Tab::Snapshots.title(),
            crate::tr(
                "Capture any window on your desktop and attach it to a draft, with the text it shows so the agent can read it.",
            ),
            self.carbon_settings_banner(super::Tab::Snapshots, cx),
            groups,
            query,
            faces,
        )
    }

    fn snapshot_switch(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        of: fn(&mut Snapshots) -> &mut bool,
        cx: &mut Context<Self>,
    ) -> SRow {
        let now = *of(&mut self.settings.snapshots.clone());
        let def = *of(&mut Snapshots::default());
        let (set, reset) = (cx.entity(), cx.entity());
        self.local_srow(id, crate::tr(title), crate::tr(about))
            .modified(now != def, move |_, cx| {
                reset.update(cx, |this, cx| {
                    *of(&mut this.settings.snapshots) = def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                set.update(cx, |this, cx| {
                    *of(&mut this.settings.snapshots) = on;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
    }
}
