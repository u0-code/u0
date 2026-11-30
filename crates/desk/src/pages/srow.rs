//! Carbon settings row (`SRow` board), section (`SGroup`) and page container
//! (`carbon_page`), built on `u0ui::components` (`Switch`, `ToggleGroup`,
//! `Select`, `Button`, `Badge`), `u0ui::t3::shell::WorkspacePageHeader` and
//! `u0ui::t3::workspace::settings::SettingsSection`.

use std::rc::Rc;

use gpui::component::scroll::ScrollableElement as _;
use gpui::{
    AnyElement, App, BoxShadow, ElementId, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, RenderOnce, SharedString, StatefulInteractiveElement as _, Styled as _,
    Window, div, point, prelude::FluentBuilder as _, px,
};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button, ButtonSize, ButtonVariant},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        form::FieldSize,
        input::{Input as CarbonInput, InputState},
        list_box::ListItem,
        select::Select,
        switch::{Switch, SwitchSize},
        toggle::ToggleSize,
        toggle_group::{ToggleGroup, ToggleGroupItem},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{shell::WorkspacePageHeader, workspace::settings::SettingsSection},
    theme::LayerLevel,
    tokens::ColorRole,
};

use crate::{fonts::Faces, theme, ui};

type ResetHandler = Rc<dyn Fn(&mut Window, &mut App)>;
type ControlBuilder = Box<dyn FnOnce(bool) -> AnyElement>;

/// One Carbon setting row (`SRow.dc.html`): 64px min-height, `16px 20px`
/// padding, `32px` gap, `14/20` title + `12/16` description on the left, and a
/// `240px` `field-02` control rail on the right. States (`overridden`,
/// `modified`, `managed` / `policy`, `error`, `unreadable`) are always spoken
/// in words with their icon, never by colour or a bare dot alone.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each flag is an independent SRow layout/state flag: overridden, modified, managed, unreadable, disabled"
)]
#[derive(IntoElement)]
pub struct SRow {
    id: ElementId,
    title: SharedString,
    badge: Option<SharedString>,
    desc: SharedString,
    keywords: Vec<SharedString>,
    control: Option<ControlBuilder>,
    switch_checked: Option<bool>,
    overridden: bool,
    overridden_by: Option<SharedString>,
    inherited: Option<SharedString>,
    modified: bool,
    local_policy: bool,
    managed: bool,
    policy: Option<SharedString>,
    error: Option<SharedString>,
    unreadable: bool,
    disabled: bool,
    on_reset: Option<ResetHandler>,
}

impl SRow {
    /// A row identified by `id` with translated `title`.
    pub fn new(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            badge: None,
            desc: SharedString::default(),
            keywords: Vec::new(),
            control: None,
            switch_checked: None,
            overridden: false,
            overridden_by: None,
            inherited: None,
            modified: false,
            local_policy: true,
            managed: false,
            policy: None,
            error: None,
            unreadable: false,
            disabled: false,
            on_reset: None,
        }
    }

    /// Optional secondary description (`12/16`, `text-secondary`).
    pub fn description(mut self, desc: impl Into<SharedString>) -> Self {
        self.desc = desc.into();
        self
    }

    /// Optional badge placed right after the title (e.g. `"Preview"`).
    pub fn badge(mut self, badge: impl Into<SharedString>) -> Self {
        self.badge = Some(badge.into());
        self
    }

    /// Extra words the settings search finds this row by.
    pub fn keywords(mut self, words: impl IntoIterator<Item = impl Into<SharedString>>) -> Self {
        self.keywords.extend(words.into_iter().map(Into::into));
        self
    }

    /// Scope organization policy checks to `Host::HERE` (`crate::policy` reads
    /// this Mac's MDM / `/etc/u0/policy.json`, never a paired remote server's).
    pub fn on_host(mut self, host: crate::hub::Host) -> Self {
        self.local_policy = host == crate::hub::Host::HERE;
        self
    }

    /// Check organization policy for `key` (`settings.json` top-level key, or
    /// prefix before `-`/`.`): when locked, marks the row `managed` and records
    /// who locked it; when defaulted, shows who set the policy default.
    pub fn policy_key(mut self, key: &str) -> Self {
        self.managed = false;
        self.policy = None;
        self.add_policy_key(key)
    }

    /// Also check organization policy for an additional `key` controlled by the
    /// same row (such as `diff_theme_colors` alongside `blue_orange`).
    pub fn also_policy_key(self, key: &str) -> Self {
        if self.managed {
            return self;
        }
        self.add_policy_key(key)
    }

    fn add_policy_key(mut self, key: &str) -> Self {
        if !self.local_policy {
            return self;
        }
        if crate::policy::current().is_err() {
            self.disabled = true;
            return self;
        }
        let dotted = key.replace('-', ".");
        let outer = dotted.split_once('.').map_or(key, |(k, _)| k);
        if let Some(by) = crate::policy::locked(key)
            .or_else(|| crate::policy::locked(&dotted))
            .or_else(|| crate::policy::locked(outer))
        {
            self.managed = true;
            self.policy = Some(crate::tr_with("Managed by %{by}", &[("by", &by)]));
        } else if self.policy.is_none()
            && let Some((by, _)) = crate::policy::default_of(key)
                .or_else(|| crate::policy::default_of(&dotted))
                .or_else(|| crate::policy::default_of(outer))
        {
            self.policy = Some(crate::tr_with(
                "Default from %{by}’s policy",
                &[("by", &by)],
            ));
        }
        self
    }

    /// Turn this `SRow` into a searchable `(words, element)` pair for `SGroup::of`.
    pub fn into_search_row(self) -> (SharedString, AnyElement) {
        let words = format!("{} {} {}", self.title, self.desc, self.keywords.join(" ")).into();
        (words, self.into_any_element())
    }

    /// `settings.json` did not read: locks the control and shows the alert line
    /// so nothing is saved over a file u0 could not parse.
    pub fn unreadable(mut self, unreadable: bool) -> Self {
        self.unreadable |= unreadable;
        self
    }

    /// Validation or filesystem error spoken under the row with an
    /// `ErrorFilled` glyph and a 1px inset `support-error` border; the control
    /// stays active unless `unreadable` or `managed` so the user can fix it.
    pub fn error(mut self, error: Option<SharedString>) -> Self {
        self.error = error;
        self
    }

    /// Disable interaction (for global-only rows while a project scope is
    /// selected atop the page). Additive so a subsequent `.disabled(scoped)`
    /// never clears an earlier offline or policy lock.
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled |= disabled;
        self
    }

    /// Mark the row changed from its default value (`Changed from default ·
    /// Reset`).
    pub fn modified(
        mut self,
        modified: bool,
        on_reset: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.modified = modified;
        if modified && self.on_reset.is_none() {
            self.on_reset = Some(Rc::new(on_reset));
        }
        self
    }

    /// Mark the row overridden for a project (`Overridden` badge + `Set by … ·
    /// Global value: … · Reset`).
    pub fn project_override(
        mut self,
        overridden: bool,
        overridden_by: Option<SharedString>,
        inherited: SharedString,
        on_reset: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.overridden = overridden;
        self.overridden_by = overridden_by;
        self.inherited = Some(inherited);
        if overridden {
            self.on_reset = Some(Rc::new(on_reset));
        }
        self
    }

    /// Whether the control is locked (`managed`, `unreadable`, or `disabled`).
    pub fn is_locked(&self) -> bool {
        self.managed || self.unreadable || self.disabled
    }

    /// Attach an arbitrary right-rail control element.
    pub fn control(mut self, control: impl IntoElement) -> Self {
        let el = control.into_any_element();
        self.control = Some(Box::new(move |_| el));
        self
    }

    /// Carbon `Switch` (`sm` 32×16): when `managed`, speaks `"On"` / `"Off"`
    /// beside the disabled track per `SRow.dc.html`.
    pub fn switch(
        mut self,
        checked: bool,
        on_change: impl Fn(bool, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.switch_checked = Some(checked);
        let id = (self.id.clone(), "sw");
        let title = self.title.clone();
        self.control = Some(Box::new(move |locked| {
            switch(id, title, checked)
                .disabled(locked)
                .on_checked_change(on_change)
                .into_any_element()
        }));
        self
    }

    /// Carbon `ContentSwitcher` (`ToggleGroup`, `sm` 32px) for 2–3 choices,
    /// each as wide as its label is in the language shown.
    pub fn segmented<T: Copy + PartialEq + 'static>(
        mut self,
        choices: impl IntoIterator<Item = (SharedString, T)>,
        current: T,
        on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self {
        let id = (self.id.clone(), "seg");
        let list: Vec<(SharedString, T)> = choices.into_iter().collect();
        self.control = Some(Box::new(move |locked| {
            segmented(id, list, current, locked, on_pick)
        }));
        self
    }

    /// Carbon `Select` (`sm` 32px on `field-02`, `240px..320px`).
    pub fn select<T: Clone + PartialEq + 'static>(
        mut self,
        choices: impl IntoIterator<Item = (SharedString, T)>,
        current: &T,
        on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
    ) -> Self {
        let id = (self.id.clone(), "sel");
        let list: Vec<(SharedString, T)> = choices.into_iter().collect();
        let cur = current.clone();
        self.control = Some(Box::new(move |locked| {
            select(id, list, &cur, locked, on_pick)
        }));
        self
    }

    /// `300px` `field-02` text input (`mono: true` for paths, prefixes and
    /// commands).
    pub fn text_input(
        mut self,
        state: &Entity<InputState>,
        placeholder: impl Into<SharedString>,
        faces: &Faces,
        mono: bool,
    ) -> Self {
        let id = (self.id.clone(), "input");
        let state = state.clone();
        let placeholder = placeholder.into();
        let mono_family = faces.mono.clone();
        self.control = Some(Box::new(move |locked| {
            div()
                .w(px(300.))
                .when(mono, |d| d.font_family(mono_family))
                .child(
                    CarbonInput::new(id, &state)
                        .placeholder(placeholder)
                        .layer(LayerLevel::Two)
                        .size(FieldSize::Sm)
                        .disabled(locked),
                )
                .into_any_element()
        }));
        self
    }

    /// Carbon `sm` action button (`ButtonVariant::Tertiary` by default).
    pub fn button(
        mut self,
        label: impl Into<SharedString>,
        variant: ButtonVariant,
        on_click: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        let id = (self.id.clone(), "btn");
        let label = label.into();
        self.control = Some(Box::new(move |locked| {
            Button::new(id, label)
                .variant(variant)
                .size(ButtonSize::Sm)
                .disabled(locked)
                .on_click(move |_, w, cx| on_click(w, cx))
                .into_any_element()
        }));
        self
    }

    #[cfg(test)]
    fn build_control(self) -> (bool, Option<AnyElement>) {
        let locked = self.is_locked();
        (locked, self.control.map(|build| build(locked)))
    }
}

impl RenderOnce for SRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let faces = crate::fonts::faces(cx);
        let id = self.id.clone();
        let locked = self.is_locked();

        let mut title_row = div().flex().flex_wrap().items_center().gap(px(8.)).child(
            ui::text(faces, self.title.clone())
                .text_size(px(crate::style::BODY))
                .line_height(px(20.))
                .text_color(theme::text()),
        );
        if let Some(badge) = self.badge {
            title_row = title_row.child(
                Badge::new(badge)
                    .variant(BadgeVariant::Purple)
                    .size(BadgeSize::Sm),
            );
        }
        if self.overridden {
            title_row = title_row.child(
                Badge::new(crate::tr("Overridden"))
                    .variant(BadgeVariant::Blue)
                    .size(BadgeSize::Sm),
            );
        }
        if self.managed {
            title_row = title_row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::Locked)
                            .size_length(px(14.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    )
                    .child(
                        ui::text(faces, crate::tr("Managed"))
                            .text_size(px(crate::style::CAPTION))
                            .line_height(px(16.))
                            .text_color(theme::text2()),
                    ),
            );
        }

        let reset_link = |suffix: &'static str, f: ResetHandler| {
            div()
                .id((id.clone(), suffix))
                .cursor_pointer()
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .text_color(theme::link())
                .hover(gpui::Styled::underline)
                .on_click(move |_, w, cx| f(w, cx))
                .child(crate::tr("Reset"))
        };

        let overridden_note = self.overridden.then(|| {
            let mut note = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .text_color(theme::text2());
            if let Some(by) = self.overridden_by.clone() {
                note = note.child(format!(
                    "{} ·",
                    crate::tr_with("Set by %{by}", &[("by", &by)])
                ));
            }
            if let Some(inherited) = self.inherited.clone() {
                note = note.child(format!(
                    "{} ·",
                    crate::tr_with("Global value: %{value}", &[("value", &inherited)])
                ));
            }
            if !locked && let Some(f) = self.on_reset.clone() {
                note = note.child(reset_link("reset-over", f));
            }
            note
        });

        let modified_note = (self.modified && !self.overridden && !locked).then(|| {
            let mut note = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(4.))
                .text_size(px(crate::style::CAPTION))
                .line_height(px(16.))
                .text_color(theme::text2())
                .child(format!("{} ·", crate::tr("Changed from default")));
            if let Some(f) = self.on_reset.clone() {
                note = note.child(reset_link("reset-mod", f));
            }
            note
        });

        let policy_line = self.policy.clone().map(|p| {
            div()
                .flex()
                .items_start()
                .gap(px(4.))
                .when(self.managed, |d| {
                    d.child(
                        CarbonGlyph::carbon(CarbonIcon::Locked)
                            .size_length(px(14.))
                            .color(theme::role(ColorRole::IconSecondary))
                            .flex_none(),
                    )
                })
                .child(
                    ui::text(faces, p)
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(16.))
                        .text_color(theme::text2()),
                )
        });

        let err_msg = if self.unreadable {
            Some(self.error.clone().unwrap_or_else(|| {
                crate::tr(
                    "settings.json does not read; not saved. Fix or move it, then reopen Settings.",
                )
            }))
        } else {
            self.error.clone()
        };
        let has_error = err_msg.is_some();
        let error_line = err_msg.map(|msg| {
            div()
                .flex()
                .items_start()
                .gap(px(4.))
                .child(
                    CarbonGlyph::carbon(CarbonIcon::ErrorFilled)
                        .size_length(px(14.))
                        .color(theme::role(ColorRole::SupportError))
                        .flex_none(),
                )
                .child(
                    ui::fine_said(faces, (id.clone(), "error"), msg)
                        .text_color(theme::role(ColorRole::SupportError)),
                )
        });

        let text_col = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .gap(px(4.))
            .child(title_row)
            .when(!self.desc.is_empty(), |d| {
                d.child(
                    ui::text(faces, self.desc)
                        .text_size(px(crate::style::CAPTION))
                        .line_height(px(16.))
                        .text_color(theme::text2()),
                )
            })
            .children(overridden_note)
            .children(policy_line)
            .children(error_line)
            .children(modified_note);

        let managed_state = self
            .managed
            .then_some(self.switch_checked)
            .flatten()
            .map(|checked| crate::tr(if checked { "On" } else { "Off" }));
        let control = self.control.map(|build| build(locked));
        let right_ctl = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(12.))
            .children(managed_state.map(|state| {
                ui::text(faces, state)
                    .text_size(px(crate::style::BODY))
                    .line_height(px(20.))
                    .text_color(theme::text2())
            }))
            .children(control)
            .when(locked, |d| {
                d.when(self.disabled && !self.managed, |d| d.opacity(0.55))
                    .child(div().absolute().inset_0().occlude())
            });

        div()
            .id(id)
            .flex()
            .items_center()
            .gap(px(32.))
            .min_h(px(64.))
            .w_full()
            .py(px(16.))
            .px(px(20.))
            .when(has_error, |d| {
                d.shadow(vec![BoxShadow {
                    color: theme::role(ColorRole::SupportError),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.),
                    inset: true,
                }])
            })
            .child(text_col)
            .child(right_ctl)
    }
}

/// Carbon's `Switch` (`sm` 32×16), named `label` for a screen reader.
fn switch(id: impl Into<ElementId>, label: impl Into<SharedString>, checked: bool) -> Switch {
    Switch::new(id)
        .label(label)
        .hide_label(true)
        .size(SwitchSize::Sm)
        .checked(checked)
}

/// Carbon's `sm` button on a settings page: `Secondary` is its tertiary,
/// `Quiet` its ghost.
pub fn button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    weight: ui::Weight,
) -> Button {
    Button::new(id, label)
        .size(ButtonSize::Sm)
        .variant(match weight {
            ui::Weight::Primary => ButtonVariant::Primary,
            ui::Weight::Secondary => ButtonVariant::Tertiary,
            ui::Weight::Quiet => ButtonVariant::Ghost,
        })
}

/// Carbon's `ContentSwitcher` (`ToggleGroup`, `sm` 32px) for a few
/// choices, each as wide as its label is in the language shown.
pub fn segmented<T: Copy + PartialEq + 'static>(
    id: impl Into<ElementId>,
    choices: impl IntoIterator<Item = (SharedString, T)>,
    current: T,
    locked: bool,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let list: Vec<(SharedString, T)> = choices.into_iter().collect();
    let active_ix = list.iter().position(|(_, v)| *v == current).unwrap_or(0);
    let values: Vec<T> = list.iter().map(|(_, v)| *v).collect();
    let mut group = ToggleGroup::new(id)
        .fit_content(true)
        .size(ToggleSize::Sm)
        .value([active_ix.to_string()]);
    for (ix, (label, _)) in list.into_iter().enumerate() {
        group = group.item(
            ToggleGroupItem::new(ix.to_string())
                .disabled(locked)
                .child(label),
        );
    }
    group
        .on_value_change(move |vals, window, cx| {
            if let Some(ix) = vals.first().and_then(|s| s.parse::<usize>().ok())
                && let Some(&picked) = values.get(ix)
            {
                on_pick(picked, window, cx);
            }
        })
        .into_any_element()
}

/// Carbon's `Select` (`sm` 32px on `field-02`, `240px..320px`).
pub fn select<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    choices: impl IntoIterator<Item = (SharedString, T)>,
    current: &T,
    locked: bool,
    on_pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let list: Vec<(SharedString, T)> = choices.into_iter().collect();
    let active_ix = list.iter().position(|(_, v)| v == current);
    let items: Vec<ListItem> = list
        .iter()
        .enumerate()
        .map(|(ix, (label, _))| ListItem::labeled(ix.to_string(), label.clone()))
        .collect();
    let values: Vec<T> = list.into_iter().map(|(_, v)| v).collect();
    let sel = Select::new(id)
        .size(FieldSize::Sm)
        .layer(LayerLevel::Two)
        .disabled(locked)
        .items(items)
        .value(active_ix.map(|ix| ix.to_string()))
        .on_value_change(move |val, window, cx| {
            if let Some(ix) = val.and_then(|s| s.parse::<usize>().ok())
                && let Some(picked) = values.get(ix).cloned()
            {
                on_pick(picked, window, cx);
            }
        });
    div()
        .min_w(px(240.))
        .max_w(px(320.))
        .child(sel)
        .into_any_element()
}

/// A custom full-width row inside an [`SGroup::of`], indexed by `words`
/// for settings search.
pub fn whole_row(
    id: impl Into<ElementId>,
    words: impl Into<SharedString>,
    content: impl IntoElement,
) -> (SharedString, AnyElement) {
    (
        words.into(),
        div()
            .id(id)
            .w_full()
            .px(px(20.))
            .py(px(12.))
            .child(content)
            .into_any_element(),
    )
}

/// A titled Carbon settings section holding rows on `layer-01`: `SRow`s, or
/// what a page draws whole, each with the words a search finds it by.
pub struct SGroup {
    title: SharedString,
    desc: Option<SharedString>,
    bare: bool,
    rows: Vec<(SharedString, AnyElement)>,
}

impl SGroup {
    pub fn new(title: impl Into<SharedString>, rows: Vec<SRow>) -> Self {
        Self::of(title, rows.into_iter().map(SRow::into_search_row).collect())
    }

    /// A section of rows already drawn, each with the words it is found by.
    pub fn of(title: impl Into<SharedString>, rows: Vec<(SharedString, AnyElement)>) -> Self {
        Self {
            title: title.into(),
            desc: None,
            bare: false,
            rows,
        }
    }

    /// Unboxed elements placed directly on `Background`, each indexed by search words.
    pub fn bare(rows: Vec<(SharedString, AnyElement)>) -> Self {
        Self {
            title: SharedString::default(),
            desc: None,
            bare: true,
            rows,
        }
    }

    pub fn description(mut self, desc: impl Into<SharedString>) -> Self {
        self.desc = Some(desc.into());
        self
    }

    /// What the section shows above its rows (a preview), which a search
    /// leaves out.
    pub fn lead(mut self, shown: AnyElement) -> Self {
        self.rows.insert(0, (SharedString::default(), shown));
        self
    }

    pub(super) fn into_section(self, query: &str) -> Option<AnyElement> {
        let q = query.to_lowercase();
        let group_hit = !q.is_empty()
            && (self.title.to_lowercase().contains(&q)
                || self
                    .desc
                    .as_ref()
                    .is_some_and(|d| d.to_lowercase().contains(&q)));
        let rows: Vec<AnyElement> = self
            .rows
            .into_iter()
            .filter(|(words, _)| group_hit || q.is_empty() || words.to_lowercase().contains(&q))
            .map(|(_, row)| row)
            .collect();
        if rows.is_empty() {
            return None;
        }
        if self.bare {
            return Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(16.))
                    .w_full()
                    .children(rows)
                    .into_any_element(),
            );
        }
        if self.title.is_empty() {
            // A section with no heading is its rows alone, on the same layer.
            return Some(
                div()
                    .flex()
                    .flex_col()
                    .w_full()
                    .bg(theme::role(ColorRole::Layer01))
                    .children(rows)
                    .into_any_element(),
            );
        }
        let mut sec = SettingsSection::new(self.title).divided(false);
        if let Some(d) = self.desc {
            sec = sec.description(d);
        }
        sec.extend(rows);
        Some(sec.into_any_element())
    }
}

/// Scrollable 720px-centered Carbon settings page (`SetGeneral` / `SetAppearance`
/// layout): `WorkspacePageHeader`, optional top banner, and `SettingsSection`s
/// 40px apart.
pub fn carbon_page(
    id: impl Into<SharedString>,
    title: SharedString,
    lede: SharedString,
    banner: Option<AnyElement>,
    groups: Vec<SGroup>,
    query: &str,
    faces: &Faces,
) -> AnyElement {
    carbon_page_with_tail(id, title, lede, banner, groups, None, query, faces)
}

/// Like [`carbon_page`], with an optional custom `tail` section rendered after
/// the `SettingsSection`s inside the same 720px column (`SetAppearance` `Themes`).
#[allow(
    clippy::too_many_arguments,
    reason = "a Carbon settings page takes its id, header copy, optional banner, groups, optional tail, query and faces"
)]
pub fn carbon_page_with_tail(
    id: impl Into<SharedString>,
    title: SharedString,
    lede: SharedString,
    banner: Option<AnyElement>,
    groups: Vec<SGroup>,
    tail: Option<AnyElement>,
    query: &str,
    _faces: &Faces,
) -> AnyElement {
    let sections: Vec<AnyElement> = groups
        .into_iter()
        .filter_map(|g| g.into_section(query))
        .collect();
    let empty = sections.is_empty() && tail.is_none() && !query.is_empty();
    let id: SharedString = id.into();
    let scroll_id = SharedString::from(format!("settings-page-scroll-{id}"));
    div()
        .id(id.clone())
        .flex_1()
        .min_h(px(0.))
        .pt(px(24.))
        .px(px(32.))
        .pb(px(48.))
        .child(
            div()
                .w_full()
                .max_w(px(720.))
                .mx_auto()
                .flex()
                .flex_col()
                .gap(px(40.))
                .child(
                    WorkspacePageHeader::new((ElementId::from(id), "head"), title)
                        .settings(true)
                        .description(lede),
                )
                .children(banner)
                .children(sections)
                .children(tail)
                .when(empty, |d| {
                    let media = EmptyMedia::new();
                    let icon_color = media.icon_color();
                    d.child(
                        Empty::new().child(
                            EmptyHeader::new()
                                .child(
                                    media.child(
                                        CarbonGlyph::carbon(CarbonIcon::Search)
                                            .size_length(px(32.))
                                            .color(icon_color),
                                    ),
                                )
                                .child(EmptyTitle::new(crate::tr("No matching settings")))
                                .child(EmptyDescription::new(crate::tr(
                                    "Try another word, or clear the search.",
                                ))),
                        ),
                    )
                }),
        )
        // gpui-kit's scroll area, as the settings' page list (see there).
        .overflow_y_scrollbar()
        .id(scroll_id)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn disabled_and_unreadable_propagate_to_controls_regardless_of_builder_order() {
        let seen_switch = Rc::new(Cell::new(None));
        let seen_clone = seen_switch.clone();
        let mut row = SRow::new("sw-row", "Switch row");
        row.control = Some(Box::new(move |locked| {
            seen_clone.set(Some(locked));
            div().into_any_element()
        }));
        let (locked, built) = row.disabled(true).build_control();
        assert!(locked);
        assert!(built.is_some());
        assert_eq!(seen_switch.get(), Some(true));

        let (locked, _) = SRow::new("post-switch", "Post switch")
            .switch(true, |_, _, _| {})
            .disabled(true)
            .build_control();
        assert!(locked);

        let (locked, _) = SRow::new("post-segmented", "Post segmented")
            .segmented([("A".into(), 0u8), ("B".into(), 1u8)], 0u8, |_, _, _| {})
            .unreadable(true)
            .build_control();
        assert!(locked);

        let (locked, _) = SRow::new("post-select", "Post select")
            .select([("A".into(), 0u8), ("B".into(), 1u8)], &0u8, |_, _, _| {})
            .disabled(true)
            .build_control();
        assert!(locked);

        let (locked, _) = SRow::new("post-button", "Post button")
            .button("Run", ButtonVariant::Tertiary, |_, _| {})
            .disabled(true)
            .build_control();
        assert!(locked);

        // Additive `.disabled(false)` after `.disabled(true)` never unlocks an
        // offline or policy-locked row.
        let still_locked = SRow::new("additive", "Additive")
            .disabled(true)
            .switch(false, |_, _, _| {})
            .disabled(false);
        assert!(still_locked.is_locked());
    }
}
