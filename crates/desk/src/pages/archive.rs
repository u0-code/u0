//! `Settings › Archive` (`SetArchive.dc.html`): archived threads and
//! projects aggregated across every machine in the window, with `Threads | Projects`
//! `Tabs`, filter switcher, 6-column `DataTable`, row `⋮` overflow actions, and
//! `Empty` states.

use std::time::SystemTime;

use gpui::{
    AnyElement, Context, IntoElement as _, ParentElement as _, SharedString, Styled as _, div,
    prelude::FluentBuilder as _, px,
};
use u0ui::{
    components::{
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        data_table::{DataTable, DataTableColumn, DataTableRow, TableSize},
        dropdown_menu::{DropdownMenu, DropdownMenuKind, DropdownMenuSize},
        empty::{Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle},
        menu::MenuItem,
        tabs::{Tabs, TabsTrigger, TabsVariant},
        toggle::ToggleSize,
        toggle_group::{ToggleGroup, ToggleGroupItem},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    theme::LayerLevel,
};

use super::{
    Tab,
    srow::{SGroup, carbon_page, whole_row},
};
use crate::{
    desk::{Desk, Place, projects::project_icon},
    fonts::Faces,
    hub::Host,
    theme, ui, when,
};

impl Desk {
    /// Carbon `Archive` page (`SetArchive.dc.html`), aggregated across all machines.
    pub(super) fn archive_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = SystemTime::now();

        let all_archived: Vec<&crate::session::Session> = (self.sessions.all.iter())
            .filter(|s| {
                s.parent.is_none()
                    && s.beside.is_none()
                    && !s.is_draft()
                    && !self.deleting(s.key)
                    && s.meta.flags.archived
            })
            .collect();
        let by_you_count = all_archived
            .iter()
            .filter(|s| s.meta.flags.found.is_none())
            .count();
        let not_brought_count = all_archived
            .iter()
            .filter(|s| s.meta.flags.found.is_some())
            .count();

        let mut archived_projects: Vec<(Host, Place, crate::settings::Prefs)> = Vec::new();
        for m in &self.machines {
            for (folder, prefs) in &self.settings_on(m.host).prefs {
                let place = Place::new(m.host, folder.clone());
                if prefs.archived && !self.is_scratch(&place) {
                    archived_projects.push((m.host, place, prefs.clone()));
                }
            }
        }

        let threads_tab_label = format!("{} ({})", crate::tr("Threads"), all_archived.len());
        let projects_tab_label = format!("{} ({})", crate::tr("Projects"), archived_projects.len());
        let subtab_val = if self.pages.archive_subtab == 1 {
            "projects"
        } else {
            "threads"
        };
        let desk_tab = cx.entity();
        let tabs_bar = Tabs::new("archive-subtabs")
            .variant(TabsVariant::Line)
            .value(SharedString::from(subtab_val))
            .trigger(TabsTrigger::new("threads", threads_tab_label))
            .trigger(TabsTrigger::new("projects", projects_tab_label))
            .on_value_change(move |val, _, cx| {
                let next = u8::from(val.as_ref() == "projects");
                desk_tab.update(cx, |this, cx| {
                    this.pages.archive_subtab = next;
                    cx.notify();
                });
            });

        let body: Vec<(SharedString, AnyElement)> = if self.pages.archive_subtab == 1 {
            self.archive_projects_body(archived_projects, faces, cx)
        } else {
            let filtered: Vec<&crate::session::Session> = all_archived
                .iter()
                .copied()
                .filter(|s| match self.pages.archive_filter {
                    1 => s.meta.flags.found.is_none(),
                    2 => s.meta.flags.found.is_some(),
                    _ => true,
                })
                .collect();

            let desk_filter = cx.entity();
            let filter_bar = div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.))
                .w_full()
                .child(
                    ToggleGroup::new("archive-filter")
                        .fit_content(true)
                        .size(ToggleSize::Sm)
                        .value([self.pages.archive_filter.to_string()])
                        .item(ToggleGroupItem::new("0").child(crate::tr("All")))
                        .item(ToggleGroupItem::new("1").child(crate::tr("Archived by you")))
                        .item(ToggleGroupItem::new("2").child(crate::tr("Not brought in")))
                        .on_value_change(move |vals, _, cx| {
                            if let Some(v) = vals.first().and_then(|s| s.parse::<u8>().ok()) {
                                desk_filter.update(cx, |this, cx| {
                                    this.pages.archive_filter = v;
                                    cx.notify();
                                });
                            }
                        }),
                )
                .child(ui::fine(
                    faces,
                    crate::tr_with(
                        "%{archived} archived · %{pending} not brought in",
                        &[("archived", &by_you_count), ("pending", &not_brought_count)],
                    ),
                ));

            let table_el: AnyElement = if filtered.is_empty() {
                let media = EmptyMedia::new();
                let icon_color = media.icon_color();
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(
                                media.child(
                                    CarbonGlyph::carbon(CarbonIcon::Archive)
                                        .size_length(px(32.))
                                        .color(icon_color),
                                ),
                            )
                            .child(EmptyTitle::new(crate::tr("Nothing archived")))
                            .child(EmptyDescription::new(crate::tr(
                                "Threads you archive from their menu appear here, read only.",
                            ))),
                    )
                    .into_any_element()
            } else {
                let rows: Vec<DataTableRow> = filtered
                    .iter()
                    .map(|s| {
                        let place = Place::project_of(s);
                        let proj_label =
                            if s.meta.project.as_os_str().is_empty() || self.is_scratch(&place) {
                                crate::tr("No project").to_string()
                            } else {
                                self.project_name(&place)
                            };
                        let machine_label = self
                            .machine(s.host)
                            .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
                        let pr_label = s.git.pr.as_ref().map_or_else(
                            || "—".to_owned(),
                            |p| format!("#{} {}", p.number, p.state),
                        );
                        let archived_label = if s.meta.flags.found.is_some() {
                            crate::tr("Not brought in").to_string()
                        } else {
                            when::ago(s.meta.updated, now)
                        };
                        DataTableRow::new(s.key.to_string())
                            .cell("thread", s.meta.title.clone())
                            .cell("project", proj_label)
                            .cell("machine", machine_label)
                            .cell("pr", pr_label)
                            .cell("archived", archived_label)
                            .cell("actions", s.key.to_string())
                    })
                    .collect();

                let readonly_keys: std::collections::HashSet<u64> = filtered
                    .iter()
                    .filter(|s| self.is_read_only_host(s.host))
                    .map(|s| s.key)
                    .collect();
                let locked_keys: std::collections::HashSet<u64> = filtered
                    .iter()
                    .filter(|s| {
                        (s.host != Host::HERE
                            && self
                                .machine(s.host)
                                .is_some_and(|m| m.up != crate::hub::Up::On))
                            || self.store_refused(s.host).is_some()
                    })
                    .map(|s| s.key)
                    .collect();
                let (d_act1, d_act2, d_act3) = (cx.entity(), cx.entity(), cx.entity());
                let cols = vec![
                    DataTableColumn::new("thread", crate::tr("Thread")),
                    DataTableColumn::new("project", crate::tr("Project")).render(|val, _| {
                        let is_none = val.as_ref() == crate::tr("No project").as_ref();
                        div()
                            .truncate()
                            .when(is_none, |d| d.text_color(theme::text2()))
                            .child(val.clone())
                            .into_any_element()
                    }),
                    DataTableColumn::new("machine", crate::tr("Machine")),
                    DataTableColumn::new("pr", crate::tr("Pull request")).render(|val, _| {
                        let empty = val.as_ref() == "—";
                        div()
                            .truncate()
                            .when(empty, |d| d.text_color(theme::text2()))
                            .child(val.clone())
                            .into_any_element()
                    }),
                    DataTableColumn::new("archived", crate::tr("Archived")),
                    DataTableColumn::new("actions", "")
                        .align_end()
                        .render(move |val, _| {
                            let Ok(key) = val.parse::<u64>() else {
                                return div().into_any_element();
                            };
                            let readonly = readonly_keys.contains(&key);
                            let locked = locked_keys.contains(&key);
                            let (dr, do_, dd) = (d_act1.clone(), d_act2.clone(), d_act3.clone());
                            let mut more =
                                DropdownMenu::new(SharedString::from(format!("arch-more-{key}")))
                                    .kind(DropdownMenuKind::Ghost)
                                    .size(DropdownMenuSize::Sm)
                                    .overflow_icon(CarbonIcon::OverflowMenuVertical)
                                    .overflow_label(crate::tr("More actions"))
                                    .item(MenuItem::item(crate::tr("Open read-only")).on_select(
                                        move |window, cx| {
                                            do_.update(cx, |this, cx| {
                                                this.show(key, window, cx);
                                            });
                                        },
                                    ));
                            if !readonly && !locked {
                                more = more.item(MenuItem::divider()).item(
                                    MenuItem::item(crate::tr("Delete forever…"))
                                        .danger(true)
                                        .on_select(move |window, cx| {
                                            dd.update(cx, |this, cx| {
                                                this.ask_delete(vec![key], window, cx);
                                            });
                                        }),
                                );
                            }
                            div()
                                .flex()
                                .items_center()
                                .justify_end()
                                .gap(px(4.))
                                .when(!readonly, |d| {
                                    d.child(
                                        CarbonButton::new(
                                            SharedString::from(format!("arch-restore-{key}")),
                                            crate::tr("Restore"),
                                        )
                                        .variant(ButtonVariant::Ghost)
                                        .size(ButtonSize::Sm)
                                        .disabled(locked)
                                        .on_click(
                                            move |_, _, cx| {
                                                dr.update(cx, |this, cx| this.restore(key, cx));
                                            },
                                        ),
                                    )
                                })
                                .child(more)
                                .into_any_element()
                        }),
                ];

                DataTable::new("archive-threads-table")
                    .columns(cols)
                    .rows(rows)
                    .size(TableSize::Md)
                    .layer(LayerLevel::One)
                    .search(false)
                    .page_size(12)
                    .into_any_element()
            };

            vec![
                whole_row("archive-filter-row", "archived threads filter", filter_bar),
                whole_row(
                    "archive-threads-table-row",
                    "archived threads table restore delete",
                    table_el,
                ),
            ]
        };

        let groups = vec![SGroup::of(
            "",
            std::iter::once(whole_row("archive-tabs-row", "threads projects", tabs_bar))
                .chain(body)
                .collect(),
        )];

        carbon_page(
            self.page_id("settings-archive"),
            Tab::Archive.title(),
            crate::tr(
                "Threads and projects put away across all machines. Restore one to return it to the sidebar.",
            ),
            self.carbon_settings_banner(Tab::Archive, cx),
            groups,
            query,
            faces,
        )
    }

    fn archive_projects_body(
        &self,
        projects: Vec<(Host, Place, crate::settings::Prefs)>,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Vec<(SharedString, AnyElement)> {
        if projects.is_empty() {
            let media = EmptyMedia::new();
            let icon_color = media.icon_color();
            return vec![whole_row(
                "archive-projects-empty",
                "archived projects",
                Empty::new().child(
                    EmptyHeader::new()
                        .child(
                            media.child(
                                CarbonGlyph::carbon(CarbonIcon::Folder)
                                    .size_length(px(32.))
                                    .color(icon_color),
                            ),
                        )
                        .child(EmptyTitle::new(crate::tr("No archived projects")))
                        .child(EmptyDescription::new(crate::tr(
                            "Projects you archive appear here, with their threads and files intact.",
                        ))),
                ),
            )];
        }
        projects
            .into_iter()
            .enumerate()
            .map(|(n, (host, place, prefs))| {
                let machine_name = self
                    .machine(host)
                    .map_or_else(|| crate::tr("This Mac").to_string(), |m| m.name.clone());
                let name = self.project_name(&place);
                let icon = prefs.icon.or_else(|| self.icon_of(&place));
                let readonly = self.is_read_only_host(host);
                let restore_locked = self.settings_readonly(host)
                    || crate::policy::current().is_err()
                    || crate::policy::locked("prefs").is_some();
                let restore_place = place.clone();
                let desk_restore = cx.entity();
                whole_row(
                    SharedString::from(format!("arch-proj-{n}")),
                    format!("{name} {machine_name}"),
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .w_full()
                        .child(project_icon(icon, 20.))
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w(px(0.))
                                .child(
                                    ui::text(faces, name)
                                        .text_size(px(crate::style::BODY))
                                        .text_color(theme::text()),
                                )
                                .child(ui::fine(
                                    faces,
                                    format!("{machine_name} · {}", Desk::shown(&place.folder)),
                                )),
                        )
                        .when(!readonly, |d| {
                            d.child(
                                CarbonButton::new(
                                    SharedString::from(format!("arch-proj-restore-{n}")),
                                    crate::tr("Restore"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .disabled(restore_locked)
                                .on_click(move |_, _, cx| {
                                    let p = restore_place.clone();
                                    desk_restore
                                        .update(cx, |this, cx| this.restore_project(&p, cx));
                                }),
                            )
                        }),
                )
            })
            .collect()
    }
}
