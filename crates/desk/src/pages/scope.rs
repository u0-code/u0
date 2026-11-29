//! Settings a project holds otherwise than everywhere else, as t3code's
//! project overrides: the `ScopeHeader` bar atop `Threads` and `Worktrees`
//! that says which project its choices are set for, and an `SRow` set there
//! (`Settings::hold`) or everywhere, with `Overridden` + `Set by … · Global
//! value: … · Reset`.

use std::path::PathBuf;

use gpui::{Context, SharedString, div, prelude::*, px};
use u0ui::u0::settings::{ScopeHeader, ScopeHeaderTexts};

use super::{Tab, srow::SRow};
use crate::{
    desk::{Desk, Place},
    fonts::Faces,
    settings::Settings,
};

impl Desk {
    /// Overrides summary on `Threads` and `Worktrees` for `ScopeHeader::aside`.
    fn scope_override_aside(&self) -> (SharedString, Option<PathBuf>) {
        let keys: &[&str] = match self.pages.tab {
            Tab::Threads => &[
                "ask_before_push",
                "streaming",
                "settle_days",
                "resume_at_reset",
            ],
            Tab::Worktrees => &[
                "submodules",
                "branch_prefix",
                "branch_kind",
                "branch_template",
                "worktree_from",
                "copy_untracked",
                "worktree_cleanup",
                "keep_dirty_worktrees",
                "tidy_after",
            ],
            _ => &[],
        };
        let mut overriding: Vec<(PathBuf, String, usize)> = Vec::new();
        for folder in &self.edited().folders {
            let place = Place::new(self.pages.on, folder.clone());
            if self.is_scratch(&place) || self.prefs(&place).archived {
                continue;
            }
            let Some(prefs) = self.edited().prefs.get(folder) else {
                continue;
            };
            let count = prefs
                .over
                .keys()
                .filter(|k| keys.contains(&k.as_str()))
                .count();
            if count > 0 {
                let name = self.project_name(&place);
                overriding.push((folder.clone(), name, count));
            }
        }
        match overriding.as_slice() {
            [] => (crate::tr("No project overrides these"), None),
            [(folder, name, 1)] => (
                crate::tr_with("%{project} overrides 1 setting", &[("project", name)]),
                Some(folder.clone()),
            ),
            [(folder, name, count)] => (
                crate::tr_with(
                    "%{project} overrides %{count} settings",
                    &[("project", name), ("count", &count.to_string())],
                ),
                Some(folder.clone()),
            ),
            [(first, _, _), ..] => (
                crate::tr_with(
                    "%{count} projects override these",
                    &[("count", &overriding.len().to_string())],
                ),
                Some(first.clone()),
            ),
        }
    }

    /// Carbon `ScopeHeader` bar atop pages with project-overridable settings
    /// (`Threads`, `Worktrees`).
    pub(super) fn scope_banner(&self, _faces: &Faces, cx: &mut Context<Self>) -> gpui::Div {
        let projects: Vec<(PathBuf, SharedString)> = self
            .edited()
            .folders
            .iter()
            .filter_map(|f| {
                let p = Place::new(self.pages.on, f.clone());
                (!self.is_scratch(&p) && !self.prefs(&p).archived)
                    .then(|| (f.clone(), SharedString::from(self.project_name(&p))))
            })
            .collect();
        let selected = self.pages.scope.as_ref().and_then(|path| {
            projects
                .iter()
                .find(|(f, _)| f == path)
                .map(|(_, name)| name.clone())
        });
        let names: Vec<SharedString> = projects.iter().map(|(_, n)| n.clone()).collect();
        let (aside, jump_folder) = self.scope_override_aside();
        let desk_pick = cx.entity();
        let desk_jump = cx.entity();
        let mut header = ScopeHeader::new("settings-scope")
            .page(true)
            .scope(selected)
            .projects(names)
            .aside(aside)
            .texts(ScopeHeaderTexts {
                applying_to: crate::tr("Project"),
                global: crate::tr("All projects (global)"),
                note: std::rc::Rc::new(|s| {
                    crate::tr_with(
                        "Values you change here override the global setting for %{project} only.",
                        &[("project", &s)],
                    )
                }),
            })
            .on_scope_change(move |picked, window, cx| {
                let target = picked.and_then(|label| {
                    projects
                        .iter()
                        .find(|(_, name)| *name == label)
                        .map(|(path, _)| path.clone())
                });
                desk_pick.update(cx, |this, cx| {
                    this.pages.scope = target;
                    this.sync_worktree_inputs(window, cx);
                    cx.notify();
                });
            });
        if let Some(folder) = jump_folder {
            header = header.on_aside(move |window, cx| {
                let folder = folder.clone();
                desk_jump.update(cx, |this, cx| {
                    this.pages.scope = Some(folder);
                    this.sync_worktree_inputs(window, cx);
                    cx.notify();
                });
            });
        }
        div().child(header)
    }

    /// Banners atop a page with project-overridable settings (`Threads`, `Worktrees`).
    pub(super) fn scoped_banners(
        &self,
        tab: Tab,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(self.carbon_settings_banner(tab, cx))
            .child(self.scope_banner(faces, cx))
    }

    /// Project-overridable Carbon `SRow`: reads `Settings::of(project)`, writes
    /// with `Settings::hold` when a project scope is active, and displays the
    /// `Overridden` pill + `Set by <project> · Global value: <val> · Reset`
    /// line when the project overrides the global value.
    #[allow(
        clippy::too_many_arguments,
        reason = "a project-scoped setting names its id, copy, choices, getter and setter"
    )]
    pub(super) fn own_srow<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        choices: [(&'static str, T); N],
        get: fn(&Settings) -> T,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> SRow {
        let scope = self.pages.scope.clone();
        let shown =
            (scope.as_ref()).map_or_else(|| self.edited().clone(), |p| self.edited().of_at(p));
        let now = get(&shown);
        let everywhere = get(self.edited());
        let default_val = get(&Settings::default());
        let held = scope.is_some() && now != everywhere;
        let over_by = scope
            .as_ref()
            .map(|p| SharedString::from(self.project_name(&Place::new(self.pages.on, p.clone()))));
        let inherited = choices
            .iter()
            .find(|(_, v)| *v == everywhere)
            .map(|(l, _)| crate::tr(l))
            .unwrap_or_default();

        let translated: Vec<(SharedString, T)> = choices
            .into_iter()
            .map(|(l, v)| (crate::tr(l), v))
            .collect();

        let desk_reset = cx.entity();
        let desk_mod = cx.entity();
        let desk_pick = cx.entity();
        let scope_pick = scope.clone();

        let mut row = self.srow(id, crate::tr(title), crate::tr(about));
        if scope.is_some() {
            row = row.also_policy_key("prefs");
        }
        let row = row
            .project_override(held, over_by, inherited, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    if this.edited_locked(&[id, "prefs"]) {
                        return;
                    }
                    if let Some(p) = this.pages.scope.clone() {
                        this.edited_mut().hold(&p, |s| set(s, everywhere));
                        this.save_edited();
                        this.settings_took(cx);
                    }
                    cx.notify();
                });
            })
            .modified(scope.is_none() && now != default_val, move |_, cx| {
                desk_mod.update(cx, |this, cx| {
                    if this.edited_locked(&[id]) {
                        return;
                    }
                    set(this.edited_mut(), default_val);
                    this.save_edited();
                    this.settings_took(cx);
                    cx.notify();
                });
            });

        let apply = move |picked: T, _: &mut gpui::Window, cx: &mut gpui::App| {
            desk_pick.update(cx, |this, cx| {
                match &scope_pick {
                    Some(p) => this.edited_mut().hold(p, |s| set(s, picked)),
                    None => set(this.edited_mut(), picked),
                }
                this.save_edited();
                this.settings_took(cx);
                cx.notify();
            });
        };

        row.select(translated, &now, apply)
    }

    /// Project-overridable boolean switch row (`Settings::PROJECT`).
    pub(super) fn own_switch(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> SRow {
        let scope = self.pages.scope.clone();
        let shown =
            (scope.as_ref()).map_or_else(|| self.edited().clone(), |p| self.edited().of_at(p));
        let now = get(&shown);
        let everywhere = get(self.edited());
        let default_val = get(&Settings::default());
        let over_by = scope
            .as_ref()
            .map(|p| SharedString::from(self.project_name(&Place::new(self.pages.on, p.clone()))));
        let (d_over, d_mod, d_set) = (cx.entity(), cx.entity(), cx.entity());
        let sc = scope.clone();

        let mut row = self.srow(id, crate::tr(title), crate::tr(about));
        if scope.is_some() {
            row = row.also_policy_key("prefs");
        }
        row.project_override(
            scope.is_some() && now != everywhere,
            over_by,
            crate::tr(if everywhere { "On" } else { "Off" }),
            move |_, cx| {
                d_over.update(cx, |this, cx| {
                    if this.edited_locked(&[id, "prefs"]) {
                        return;
                    }
                    if let Some(p) = this.pages.scope.clone() {
                        this.edited_mut().hold(&p, |s| set(s, everywhere));
                        this.save_edited();
                        this.settings_took(cx);
                    }
                    cx.notify();
                });
            },
        )
        .modified(scope.is_none() && now != default_val, move |_, cx| {
            d_mod.update(cx, |this, cx| {
                if this.edited_locked(&[id]) {
                    return;
                }
                set(this.edited_mut(), default_val);
                this.save_edited();
                this.settings_took(cx);
                cx.notify();
            });
        })
        .switch(now, move |on, _, cx| {
            d_set.update(cx, |this, cx| {
                match &sc {
                    Some(p) => this.edited_mut().hold(p, |s| set(s, on)),
                    None => set(this.edited_mut(), on),
                }
                this.save_edited();
                this.settings_took(cx);
                cx.notify();
            });
        })
    }

    /// A setting of the server the page is of, set for the whole machine:
    /// never for a project, whatever another page chose.
    #[allow(
        clippy::too_many_arguments,
        reason = "a setting row binds its key, copy, choices, getter and setter"
    )]
    pub(super) fn machine_srow<T: Copy + PartialEq + 'static, const N: usize>(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        choices: [(&'static str, T); N],
        get: fn(&Settings) -> T,
        set: fn(&mut Settings, T),
        cx: &mut Context<Self>,
    ) -> SRow {
        let now = get(self.edited());
        let default = get(&Settings::default());
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        let choices = choices.map(|(l, v)| (crate::tr(l), v));
        let row = self.srow(id, crate::tr(title), crate::tr(about)).modified(
            now != default,
            move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(this.edited_mut(), default);
                    this.save_edited();
                    cx.notify();
                });
            },
        );
        let picked = move |v: T, _: &mut gpui::Window, cx: &mut gpui::App| {
            desk_set.update(cx, |this, cx| {
                set(this.edited_mut(), v);
                this.save_edited();
                cx.notify();
            });
        };
        if N > 3 {
            row.select(choices, &now, picked)
        } else {
            row.segmented(choices, now, picked)
        }
    }

    /// As `machine_srow`, a setting that is on or off.
    pub(super) fn machine_switch(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
        cx: &mut Context<Self>,
    ) -> SRow {
        let now = get(self.edited());
        let default = get(&Settings::default());
        let desk_set = cx.entity();
        let desk_reset = cx.entity();
        self.srow(id, crate::tr(title), crate::tr(about))
            .modified(now != default, move |_, cx| {
                desk_reset.update(cx, |this, cx| {
                    set(this.edited_mut(), default);
                    this.save_edited();
                    cx.notify();
                });
            })
            .switch(now, move |on, _, cx| {
                desk_set.update(cx, |this, cx| {
                    set(this.edited_mut(), on);
                    this.save_edited();
                    cx.notify();
                });
            })
    }
}
