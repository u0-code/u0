//! `Settings › Appearance` (`SetAppearance.dc.html`): Carbon `Mode`,
//! `Fonts`, `Layout`, and `Motion and effects` sections, and the themes
//! under them (`theme_library`); a theme is customized in `theme_drawer`.

use gpui::{AnyElement, Context, ParentElement as _, SharedString, Styled as _, rems};
use u0ui::{
    components::button::{Button as CarbonButton, ButtonSize, ButtonVariant},
    density::{self, Density},
    u0::primitives::Stepper,
};

use super::{
    Tab,
    prefs::managed_banner,
    srow::{SGroup, SRow, carbon_page_with_tail},
};
use crate::{
    desk::Desk,
    fonts::Faces,
    settings::{
        CodeFont, ComposerContext, DiagramWidth, EffortDisplay, Look, Motion, PromptFont, SCALES,
        Settings, TerminalFont, ThreadDetails, UiFont, Width,
    },
    theme,
    themes::Themes,
};

impl Desk {
    /// Carbon `Appearance` page (`SetAppearance.dc.html`).
    pub(super) fn appearance_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let defaults = Settings::default();
        let any_managed = [
            "look",
            "theme_light",
            "theme_dark",
            "contrast",
            "ui_font",
            "text_size",
            "code_size",
            "scale",
            "separate_fonts",
            "prompt_font",
            "mono",
            "terminal_font",
            "diff_wrap",
            "density",
            "width",
            "diagram_width",
            "thread_details",
            "effort_display",
            "composer_context",
            "math",
            "motion",
            "panel_animations",
            "glass",
            "glass_opacity",
            "backdrop",
        ]
        .into_iter()
        .any(|k| crate::policy::locked(k).is_some());

        let banner = self
            .carbon_settings_banner(Tab::Appearance, cx)
            .or_else(|| any_managed.then(managed_banner));
        let groups = vec![
            self.mode_sgroup(&defaults, cx),
            self.fonts_sgroup(&defaults, cx),
            self.layout_sgroup(&defaults, cx),
            self.motion_sgroup(&defaults, cx),
        ];
        let tail = self.themes_library_section(query, faces, cx);

        carbon_page_with_tail(
            self.page_id("settings-appearance"),
            Tab::Appearance.title(),
            crate::tr("Mode, fonts, density and themes for this app."),
            banner,
            groups,
            tail,
            query,
            faces,
        )
    }

    fn mode_sgroup(&self, defaults: &Settings, cx: &mut Context<Self>) -> SGroup {
        let current_look = self.settings.look;
        let look_def = defaults.look;
        let desk_look = cx.entity();
        let desk_look_reset = cx.entity();
        let look_row = self
            .local_srow("look", crate::tr("Color scheme"), SharedString::default())
            .modified(current_look != look_def, move |window, cx| {
                desk_look_reset.update(cx, |this, cx| {
                    this.settings.look = look_def;
                    this.save_settings();
                    this.sync_appearance(window, cx);
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .segmented(
                [
                    (crate::tr("Light"), Look::Light),
                    (crate::tr("Dark"), Look::Dark),
                    (crate::tr("System"), Look::System),
                ],
                current_look,
                move |picked, window, cx| {
                    desk_look.update(cx, |this, cx| {
                        this.settings.look = picked;
                        this.save_settings();
                        this.sync_appearance(window, cx);
                        this.settings_took(cx);
                        cx.notify();
                    });
                },
            );

        SGroup::new(
            crate::tr("Mode"),
            vec![
                look_row,
                self.theme_select_srow(false, cx),
                self.theme_select_srow(true, cx),
                self.global_segmented_srow(
                    "contrast",
                    "Contrast",
                    "Stronger borders and text for low-vision use.",
                    [("Standard", false), ("More", true)],
                    self.settings.contrast,
                    defaults.contrast,
                    |s, v| s.contrast = v,
                    false,
                    cx,
                ),
            ],
        )
        .description(crate::tr(
            "Light, dark or follow the system, and the theme each one uses.",
        ))
    }

    fn theme_select_srow(&self, dark: bool, cx: &mut Context<Self>) -> SRow {
        let id = if dark { "theme_dark" } else { "theme_light" };
        let title = if dark {
            crate::tr("Dark theme")
        } else {
            crate::tr("Light theme")
        };
        let builtins = if dark {
            theme::DARK_CARBON
        } else {
            theme::LIGHT_CARBON
        };
        let raw_chosen = if dark {
            &self.settings.theme_dark
        } else {
            &self.settings.theme_light
        };
        let normalized: Option<String> =
            match (raw_chosen, theme::carbon_for(dark, raw_chosen.as_deref())) {
                (_, Some(c)) if c == builtins[0] => None,
                (_, Some(c)) => Some(c.id().to_owned()),
                (Some(custom), None) => Some(custom.clone()),
                (None, None) => None,
            };

        let mut choices: Vec<(SharedString, Option<String>)> = builtins
            .into_iter()
            .enumerate()
            .map(|(ix, c)| {
                let val = (ix > 0).then(|| c.id().to_owned());
                (crate::tr(theme::carbon_label(c)), val)
            })
            .collect();
        choices.extend(
            cx.try_global::<Themes>()
                .into_iter()
                .flat_map(|t| t.0.iter())
                .filter(|(t, _)| t.mode.is_dark() == dark)
                .map(|(t, _)| (t.name.clone(), Some(t.name.to_string()))),
        );
        if let Some(missing) = &normalized
            && !choices.iter().any(|(_, v)| v.as_ref() == Some(missing))
        {
            choices.push((SharedString::from(missing.clone()), Some(missing.clone())));
        }

        let desk_pick = cx.entity();
        let desk_reset = cx.entity();
        self.local_srow(id, title, SharedString::default())
            .modified(raw_chosen.is_some(), move |_, cx| {
                desk_reset.update(cx, |this, cx| this.choose_theme(dark, None, cx));
            })
            .select(choices, &normalized, move |picked, _, cx| {
                desk_pick.update(cx, |this, cx| this.choose_theme(dark, picked, cx));
            })
    }

    fn fonts_sgroup(&self, defaults: &Settings, cx: &mut Context<Self>) -> SGroup {
        let (desk_text, desk_text_reset) = (cx.entity(), cx.entity());
        let text_now = self.settings.text_size;
        let text_def = defaults.text_size;
        let text_size_row = self
            .local_srow(
                "text_size",
                crate::tr("Text size"),
                crate::tr("Interface and chat."),
            )
            .modified(text_now != text_def, move |_, cx| {
                desk_text_reset.update(cx, |this, cx| {
                    this.settings.text_size = text_def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .control(
                Stepper::new("appearance-text-size")
                    .value(f64::from(text_now))
                    .min(12.)
                    .max(20.)
                    .step(1.)
                    .unit("px")
                    .width(rems(8.))
                    .disabled(self.settings_refused.is_some())
                    .on_value_change(move |v, _, cx| {
                        let px_val = v.round().clamp(12., 20.) as u16;
                        desk_text.update(cx, |this, cx| {
                            this.settings.text_size = px_val;
                            this.save_settings();
                            this.settings_took(cx);
                            cx.notify();
                        });
                    }),
            );

        let (desk_code, desk_code_reset) = (cx.entity(), cx.entity());
        let code_now = self.settings.code_size;
        let code_def = defaults.code_size;
        let code_size_row = self
            .local_srow(
                "code_size",
                crate::tr("Code size"),
                crate::tr("Code blocks, diffs and terminals."),
            )
            .modified(code_now != code_def, move |_, cx| {
                desk_code_reset.update(cx, |this, cx| {
                    this.settings.code_size = code_def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .control(
                Stepper::new("appearance-code-size")
                    .value(f64::from(code_now))
                    .min(10.)
                    .max(18.)
                    .step(1.)
                    .unit("px")
                    .width(rems(8.))
                    .disabled(self.settings_refused.is_some())
                    .on_value_change(move |v, _, cx| {
                        let px_val = v.round().clamp(10., 18.) as u16;
                        desk_code.update(cx, |this, cx| {
                            this.settings.code_size = px_val;
                            this.save_settings();
                            this.settings_took(cx);
                            cx.notify();
                        });
                    }),
            );

        let current_scale = self.settings.scale;
        let scale_def = defaults.scale;
        let scale_choices: Vec<(SharedString, u16)> = SCALES
            .into_iter()
            .map(|s| (SharedString::from(format!("{s}%")), s))
            .collect();
        let desk_scale = cx.entity();
        let desk_scale_reset = cx.entity();
        let scale_row = self
            .local_srow(
                "scale",
                crate::tr("Window zoom"),
                crate::tr("Everything in the window, larger or smaller: ⌘+, ⌘− and ⌘0."),
            )
            .modified(current_scale != scale_def, move |_, cx| {
                desk_scale_reset.update(cx, |this, cx| {
                    this.settings.scale = scale_def;
                    this.save_settings();
                    cx.notify();
                });
            })
            .select(scale_choices, &current_scale, move |picked, _, cx| {
                desk_scale.update(cx, |this, cx| {
                    this.settings.scale = picked;
                    this.save_settings();
                    cx.notify();
                });
            });

        let separate = self.settings.separate_fonts;
        SGroup::new(
            crate::tr("Fonts"),
            vec![
                self.global_select_srow(
                    "ui_font",
                    "Interface font",
                    "What menus, labels and thread text are set in.",
                    [
                        ("IBM Plex Sans", UiFont::PlexSans),
                        ("System", UiFont::System),
                        ("Inter", UiFont::Inter),
                    ],
                    self.settings.ui_font,
                    defaults.ui_font,
                    |s, v| s.ui_font = v,
                    false,
                    cx,
                ),
                text_size_row,
                code_size_row,
                scale_row,
                self.global_switch_srow(
                    "separate_fonts",
                    "Separate fonts",
                    "Use a different font for prompts, code and the terminal.",
                    self.settings.separate_fonts,
                    defaults.separate_fonts,
                    |s, v| s.separate_fonts = v,
                    cx,
                ),
                self.global_select_srow(
                    "prompt_font",
                    "Prompt font",
                    "What the composer is set in.",
                    [
                        ("Interface font", PromptFont::Interface),
                        ("IBM Plex Serif", PromptFont::PlexSerif),
                        ("IBM Plex Mono", PromptFont::PlexMono),
                    ],
                    self.settings.prompt_font,
                    defaults.prompt_font,
                    |s, v| s.prompt_font = v,
                    !separate,
                    cx,
                ),
                self.global_select_srow(
                    "mono",
                    "Code font",
                    "What code, commands and numbers are set in.",
                    [
                        ("IBM Plex Mono", CodeFont::PlexMono),
                        ("JetBrains Mono", CodeFont::JetBrains),
                        ("SF Mono", CodeFont::SfMono),
                        ("Menlo", CodeFont::Menlo),
                    ],
                    self.settings.mono,
                    defaults.mono,
                    |s, v| s.mono = v,
                    !separate,
                    cx,
                ),
                self.global_select_srow(
                    "terminal_font",
                    "Terminal font",
                    "What your terminals are set in.",
                    [
                        ("Code font", TerminalFont::CodeFont),
                        ("Menlo", TerminalFont::Menlo),
                        ("Fira Code", TerminalFont::FiraCode),
                    ],
                    self.settings.terminal_font,
                    defaults.terminal_font,
                    |s, v| s.terminal_font = v,
                    !separate,
                    cx,
                ),
                self.global_switch_srow(
                    "diff_wrap",
                    "Word wrap",
                    "Wrap long lines in code blocks and diffs.",
                    self.settings.diff_wrap,
                    defaults.diff_wrap,
                    |s, v| s.diff_wrap = v,
                    cx,
                ),
            ],
        )
        .description(crate::tr(
            "Typefaces and sizes for the interface, chat and code.",
        ))
    }

    fn layout_sgroup(&self, defaults: &Settings, cx: &mut Context<Self>) -> SGroup {
        let current_density = self.settings.density;
        let def_density = defaults.density;
        let to_kit = |d: crate::settings::Density| match d {
            crate::settings::Density::Comfortable => Density::Comfortable,
            crate::settings::Density::Compact => Density::Compact,
        };
        let desk_density_reset = cx.entity();
        let desk_density_pick = cx.entity();
        let density_row = self
            .local_srow(
                "density",
                crate::tr("Density"),
                crate::tr("Row height and spacing in lists, panels and settings."),
            )
            .modified(current_density != def_density, move |_, cx| {
                density::set_density(cx, to_kit(def_density));
                desk_density_reset.update(cx, |this, cx| {
                    this.settings.density = def_density;
                    this.save_settings();
                    cx.notify();
                });
            })
            .segmented(
                [
                    (
                        crate::tr("Comfortable"),
                        crate::settings::Density::Comfortable,
                    ),
                    (crate::tr("Compact"), crate::settings::Density::Compact),
                ],
                current_density,
                move |picked, _, cx| {
                    density::set_density(cx, to_kit(picked));
                    desk_density_pick.update(cx, |this, cx| {
                        this.settings.density = picked;
                        this.save_settings();
                        cx.notify();
                    });
                },
            );

        SGroup::new(
            crate::tr("Layout"),
            vec![
                density_row,
                self.global_select_srow(
                    "width",
                    "Chat width",
                    "Comfortable is 720px, Wide 880px; Full fills the thread column.",
                    [
                        ("Comfortable", Width::Comfortable),
                        ("Wide", Width::Wide),
                        ("Full", Width::Full),
                    ],
                    self.settings.width,
                    defaults.width,
                    |s, v| s.width = v,
                    false,
                    cx,
                ),
                self.global_select_srow(
                    "diagram_width",
                    "Diagram and table width",
                    "Width of Mermaid diagrams and wide Markdown tables drawn in replies.",
                    [
                        ("Chat width", DiagramWidth::ChatWidth),
                        ("Wide", DiagramWidth::Wide),
                        ("Full", DiagramWidth::Full),
                    ],
                    self.settings.diagram_width,
                    defaults.diagram_width,
                    |s, v| s.diagram_width = v,
                    false,
                    cx,
                ),
                self.global_select_srow(
                    "thread_details",
                    "Thread details",
                    "Where a thread's details and metadata show.",
                    [
                        ("In the right panel", ThreadDetails::RightPanel),
                        ("On hover", ThreadDetails::OnHover),
                        ("Hidden", ThreadDetails::Hidden),
                    ],
                    self.settings.thread_details,
                    defaults.thread_details,
                    |s, v| s.thread_details = v,
                    false,
                    cx,
                ),
                self.global_select_srow(
                    "effort_display",
                    "Effort display",
                    "How reasoning effort appears in the composer.",
                    [
                        ("Bars", EffortDisplay::Bars),
                        ("Word", EffortDisplay::Word),
                        ("Bars and word", EffortDisplay::BarsAndWord),
                        ("Hidden", EffortDisplay::Hidden),
                    ],
                    self.settings.effort_display,
                    defaults.effort_display,
                    |s, v| s.effort_display = v,
                    false,
                    cx,
                ),
                self.global_segmented_srow(
                    "composer_context",
                    "Composer context",
                    "How files and PRs you mention appear in the composer.",
                    [
                        ("Chips", ComposerContext::Chips),
                        ("Plain text", ComposerContext::PlainText),
                    ],
                    self.settings.composer_context,
                    defaults.composer_context,
                    |s, v| s.composer_context = v,
                    false,
                    cx,
                ),
                self.global_switch_srow(
                    "math",
                    "Render math",
                    "Show LaTeX in replies as formulas.",
                    self.settings.math,
                    defaults.math,
                    |s, v| s.math = v,
                    cx,
                ),
            ],
        )
        .description(crate::tr("Density and where panels sit."))
    }

    fn motion_sgroup(&self, defaults: &Settings, cx: &mut Context<Self>) -> SGroup {
        let reduce_row = self.global_segmented_srow(
            "motion",
            "Reduce motion",
            "On turns off panel and thread animations.",
            [
                ("System", Motion::System),
                ("On", Motion::Reduce),
                ("Off", Motion::Full),
            ],
            self.settings.motion,
            defaults.motion,
            |s, v| s.motion = v,
            false,
            cx,
        );

        let (desk_pa, desk_pa_reset) = (cx.entity(), cx.entity());
        let pa_now = self.settings.panel_animations;
        let pa_def = defaults.panel_animations;
        let panel_anim_row = self
            .local_srow(
                "panel_animations",
                crate::tr("Panel animations"),
                crate::tr("Turned off while Reduce motion is on."),
            )
            .disabled(self.settings.motion == Motion::Reduce)
            .modified(pa_now != pa_def, move |_, cx| {
                desk_pa_reset.update(cx, |this, cx| {
                    this.settings.panel_animations = pa_def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(pa_now, move |on, _, cx| {
                desk_pa.update(cx, |this, cx| {
                    this.settings.panel_animations = on;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            });

        let current_glass = self.settings.glass;
        let glass_def = defaults.glass;
        let desk_glass = cx.entity();
        let desk_glass_reset = cx.entity();
        let glass_row = self
            .local_srow(
                "glass",
                crate::tr("Glass"),
                crate::tr("The window's grounds let the desktop show through, blurred."),
            )
            .modified(current_glass != glass_def, move |_, cx| {
                desk_glass_reset.update(cx, |this, cx| {
                    this.settings.glass = glass_def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .switch(current_glass, move |on, _, cx| {
                desk_glass.update(cx, |this, cx| {
                    this.settings.glass = on;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            });

        let opacity_now = self.settings.glass_opacity;
        let opacity_def = defaults.glass_opacity;
        let (desk_op, desk_op_reset) = (cx.entity(), cx.entity());
        let glass_opacity_row = self
            .local_srow(
                "glass_opacity",
                crate::tr("Glass opacity"),
                crate::tr("How see-through the sidebar material is."),
            )
            .disabled(!current_glass)
            .modified(opacity_now != opacity_def, move |_, cx| {
                desk_op_reset.update(cx, |this, cx| {
                    this.settings.glass_opacity = opacity_def;
                    this.save_settings();
                    this.settings_took(cx);
                    cx.notify();
                });
            })
            .control(
                Stepper::new("appearance-glass-opacity")
                    .value(f64::from(opacity_now))
                    .min(20.)
                    .max(100.)
                    .step(5.)
                    .unit("%")
                    .width(rems(8.))
                    .disabled(!current_glass || self.settings_refused.is_some())
                    .on_value_change(move |v, _, cx| {
                        let pct = v.round().clamp(20., 100.) as u8;
                        desk_op.update(cx, |this, cx| {
                            this.settings.glass_opacity = pct;
                            this.save_settings();
                            this.settings_took(cx);
                            cx.notify();
                        });
                    }),
            );

        let backdrop_desc = match &self.settings.backdrop {
            None => crate::tr("None. Shown behind the thread at low opacity."),
            Some(path) => crate::tr_with(
                "Shown behind the thread: %{backdrop}.",
                &[("backdrop", &Desk::shown(path))],
            ),
        };
        let backdrop_row =
            self.local_srow("backdrop", crate::tr("Background image"), backdrop_desc);
        let backdrop_row = if self.settings.backdrop.is_none() {
            let desk_choose = cx.entity();
            backdrop_row.button(
                crate::tr("Choose image…"),
                ButtonVariant::Tertiary,
                move |window, cx| {
                    desk_choose.update(cx, |_, cx| Desk::choose_backdrop(window, cx));
                },
            )
        } else {
            let desk_clear = cx.entity();
            let desk_choose = cx.entity();
            backdrop_row.control(
                gpui::div()
                    .flex()
                    .items_center()
                    .gap(gpui::px(8.))
                    .child(
                        CarbonButton::new("backdrop-none", crate::tr("None"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                desk_clear.update(cx, |this, cx| {
                                    this.settings.backdrop = None;
                                    this.save_settings();
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        CarbonButton::new("backdrop-choose", crate::tr("Choose image…"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                desk_choose.update(cx, |_, cx| Desk::choose_backdrop(window, cx));
                            }),
                    ),
            )
        };

        SGroup::new(
            crate::tr("Motion and effects"),
            vec![
                reduce_row,
                panel_anim_row,
                glass_row,
                glass_opacity_row,
                backdrop_row,
            ],
        )
        .description(crate::tr("Animation, glass and the thread background."))
    }
}
