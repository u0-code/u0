//! Settings › Agents (`SetProviders` board): 2-column `Instances` grid
//! (`ProviderInstanceCard` + dashed card to add another account or custom ACP
//! command), paginated ACP registry (`AgentRow`), `Models` `DataTable`,
//! `Health and threads`, `Usage & outside agents`, and `Writer` summary.

use std::time::SystemTime;

use gpui::{AnyElement, Context, Div, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{AlertAction, AlertVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        data_table::{DataTable, DataTableColumn, DataTableRow, TableSize},
        empty::{Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle},
        form::FieldSize,
        input::Input as CarbonInput,
        input_group::{InputGroup, InputGroupAddon, InputGroupInput},
        spinner::{Spinner, SpinnerSize},
        switch::{Switch, SwitchSize},
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::workspace::{ProviderCardTexts, ProviderInstanceCard, ProviderStatus},
    theme::LayerLevel,
    tokens::ColorRole,
    u0::{
        primitives::Stepper,
        settings::{AgentRow, AgentRowTexts, AgentState},
    },
};

use super::Tab;
use super::srow::{SGroup, SRow, carbon_page, whole_row};
use crate::{
    desk::Desk,
    fonts::{Faces, Weighted as _},
    hub::{Auth, Stage},
    registry::Way,
    settings::{CustomAgent, Settings},
    theme, ui, when,
};

const REGISTRY_PREVIEW_COUNT: usize = 7;

impl Desk {
    /// Settings › Agents (`SetProviders`).
    pub(super) fn agents_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let host = self.pages.on;
        let settings = self.edited();
        let defaults = Settings::default();

        // ── Instances 2-column grid ────────────────────────────────────────
        let mut cards: Vec<AnyElement> = Vec::new();
        let mut slots: Vec<_> = self.slots_on(host).collect();
        // Put instances needing sign-in or missing first so action items stand out.
        slots.sort_by_key(|s| {
            let urgent = matches!(s.auth, Auth::Needed(_))
                || matches!(s.stage, Stage::Missing(_) | Stage::Failed(_));
            (!urgent, self.name_of(&s.entry.id).to_lowercase())
        });
        for slot in slots {
            if settings.custom_agents.contains_key(&slot.entry.id) {
                continue;
            }
            cards.push(self.provider_instance_card(faces, host, slot, cx));
        }
        for (custom_id, custom) in &settings.custom_agents {
            cards.push(self.custom_agent_card(faces, host, custom_id, custom, cx));
        }
        cards.push(self.add_instance_dashed_card(faces, host, cx));

        let mut grid = div().flex().flex_col().gap(px(16.));
        // Group owned `AnyElement`s two per row without cloning.
        let mut iter = cards.into_iter();
        while let Some(first) = iter.next() {
            let second = iter.next();
            grid = grid.child(
                div()
                    .flex()
                    .items_stretch()
                    .gap(px(16.))
                    .child(div().flex_1().min_w(px(0.)).flex().flex_col().child(first))
                    .child(match second {
                        Some(card) => div().flex_1().min_w(px(0.)).flex().flex_col().child(card),
                        None => div().flex_1().min_w(px(0.)),
                    }),
            );
        }

        let instances_group = SGroup::of(
            crate::tr("Instances"),
            vec![whole_row(
                "agents-instances-grid",
                "instances accounts ready sign in custom agent",
                grid,
            )],
        )
        .description(crate::tr(
            "An instance is one agent with one account. Those needing sign-in come first.",
        ));

        // ── Agents from the ACP registry (paginated to 7) ──────────────────
        let search = self
            .pages
            .agent_search
            .read(cx)
            .value()
            .trim()
            .to_lowercase();
        let mut agents: Vec<_> = self
            .registry
            .agents
            .iter()
            .filter(|e| settings.enabled.contains(&e.id) || !matches!(e.way(), Way::None))
            .filter(|e| {
                search.is_empty()
                    || e.name.to_lowercase().contains(&search)
                    || e.id.to_lowercase().contains(&search)
            })
            .collect();
        agents.sort_by_key(|e| {
            let installed = self
                .here_on(host, &e.id)
                .is_some_and(|here| here.missing.is_none());
            (
                !installed,
                settings
                    .enabled
                    .iter()
                    .position(|id| id == &e.id)
                    .unwrap_or(usize::MAX),
                e.name.to_lowercase(),
            )
        });
        let total_agents = agents.len();
        let show_limit = if search.is_empty() && !self.pages.show_all_agents {
            REGISTRY_PREVIEW_COUNT.min(total_agents)
        } else {
            total_agents
        };

        let mut reg_items: Vec<(SharedString, AnyElement)> = Vec::new();
        if let Some(trouble) = self.registry_trouble.clone() {
            let empty_reg = self.registry.agents.is_empty();
            let shown = if empty_reg {
                Empty::new()
                    .child(
                        EmptyHeader::new()
                            .child(EmptyTitle::new(crate::tr("Registry not read yet")))
                            .child(EmptyDescription::new(trouble)),
                    )
                    .child(
                        EmptyContent::new().child(
                            CarbonButton::new(
                                "empty-refresh-registry",
                                crate::tr("Read the registry again"),
                            )
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Renew)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_registry(cx))),
                        ),
                    )
                    .into_any_element()
            } else {
                let desk = cx.entity();
                let again = AlertAction::new(crate::tr("Read the registry again"))
                    .on_click(move |_, cx| desk.update(cx, Self::refresh_registry));
                crate::desk::banners::banner(
                    "registry-trouble",
                    AlertVariant::Error,
                    crate::tr("Registry not read yet"),
                    trouble,
                    None,
                    Some(again),
                )
            };
            reg_items.push(whole_row("registry-trouble-row", "", shown));
        }
        if self.registry.agents.is_empty() && self.registry_trouble.is_none() {
            reg_items.push(whole_row(
                "registry-reading-row",
                "",
                Spinner::new("registry-reading")
                    .size(SpinnerSize::Inline)
                    .description(crate::tr("Reading the registry…")),
            ));
        }
        for slot in self.slots_on(host) {
            if let Stage::Missing(m @ crate::registry::Missing::Runner(_)) = &slot.stage {
                let (agent_id, name) = (slot.entry.id.clone(), self.name_of(&slot.entry.id));
                let body = m.say(&name);
                let desk = cx.entity();
                let id = agent_id.clone();
                let again = AlertAction::new(crate::tr("Try again")).on_click(move |_, cx| {
                    let id = id.clone();
                    desk.update(cx, |this, cx| this.recheck(host, &id, cx));
                });
                reg_items.push(whole_row(
                    SharedString::from(format!("missing-runner-row-{agent_id}")),
                    "",
                    crate::desk::banners::banner(
                        SharedString::from(format!("missing-runner-{agent_id}")),
                        AlertVariant::Error,
                        crate::tr_with("%{name} cannot start yet", &[("name", &name)]),
                        body,
                        None,
                        Some(again),
                    ),
                ));
            }
        }

        reg_items.push(whole_row(
            "agent-search-row",
            "search registry",
            InputGroup::new("agent-search")
                .layer(LayerLevel::Two)
                .addon(
                    InputGroupAddon::new().child(
                        CarbonGlyph::carbon(CarbonIcon::Search)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    ),
                )
                .input(
                    InputGroupInput::new(&self.pages.agent_search).placeholder(crate::tr_with(
                        "Search %{n} agents in the registry",
                        &[("n", &self.registry.agents.len())],
                    )),
                ),
        ));

        for e in agents.into_iter().take(show_limit) {
            reg_items.push(whole_row(
                SharedString::from(format!("agent-row-{}", e.id)),
                format!("{} {}", e.name, e.id),
                self.registry_agent_row(host, e, cx),
            ));
        }

        let read_ago = self.registry_read.map_or_else(
            || crate::tr("Registry not read yet"),
            |t| match when::ago(t, SystemTime::now()).as_str() {
                "now" => crate::tr("Registry checked just now"),
                ago => crate::tr_with("Registry checked %{ago} ago", &[("ago", &ago)]),
            },
        );
        let showing_all = self.pages.show_all_agents;
        let can_expand = search.is_empty() && total_agents > REGISTRY_PREVIEW_COUNT;
        let desk_expand = cx.entity();
        let footer = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .min_h(px(36.))
            .w_full()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(ui::fine(
                        faces,
                        crate::tr_with(
                            "Showing %{shown} of %{total} agents · %{checked}",
                            &[
                                ("shown", &show_limit),
                                ("total", &total_agents),
                                ("checked", &read_ago),
                            ],
                        ),
                    ))
                    .child(
                        CarbonButton::new("refresh-registry", crate::tr("Refresh"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| this.refresh_registry(cx))),
                    ),
            )
            .when(can_expand, |d| {
                let label = if showing_all {
                    crate::tr("Show fewer")
                } else {
                    crate::tr_with("Show all %{n}", &[("n", &total_agents)])
                };
                d.child(
                    CarbonButton::new("toggle-all-agents", label)
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk_expand.update(cx, |this, cx| {
                                this.pages.show_all_agents = !this.pages.show_all_agents;
                                cx.notify();
                            });
                        }),
                )
            });
        reg_items.push(whole_row("registry-footer-row", "show all", footer));

        let registry_group = SGroup::of(crate::tr("Agents from the ACP registry"), reg_items)
            .description(crate::tr_with(
                "Installed into %{home}. Turn on the agents you use.",
                &[("home", &Desk::shown(self.home_on(host)))],
            ));

        // ── Models DataTable ───────────────────────────────────────────────
        let models_group = self.agents_models_group(host, cx);

        // ── Health and threads ─────────────────────────────────────────────
        let mins_now = settings.health_check_mins;
        let mins_def = defaults.health_check_mins;
        let desk_mins = cx.entity();
        let desk_mins_reset = cx.entity();
        let compact_now = settings.compact_idle;
        let compact_def = defaults.compact_idle;
        let desk_compact = cx.entity();
        let desk_compact_reset = cx.entity();
        let mut health_interval_row = self
            .srow(
                "health_check_mins",
                crate::tr("Health check interval"),
                crate::tr("How often u0 checks each agent is installed and signed in."),
            )
            .keywords(["health", "interval", "poll"])
            .modified(mins_now != mins_def, move |_, cx| {
                desk_mins_reset.update(cx, |this, cx| {
                    this.settings_on_mut(host).health_check_mins = mins_def;
                    this.save_settings_on(host);
                    cx.notify();
                });
            });
        let mins_locked = health_interval_row.is_locked();
        health_interval_row = health_interval_row.control(
            Stepper::new("health-check-stepper")
                .value(f64::from(mins_now))
                .min(1.)
                .max(120.)
                .step(1.)
                .unit(crate::tr("min"))
                .level(LayerLevel::Two)
                .disabled(mins_locked)
                .on_value_change(move |v, _, cx| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "stepper bounds clamp value to 1..=120"
                    )]
                    let val = v.round().clamp(1., 120.) as u32;
                    desk_mins.update(cx, |this, cx| {
                        this.settings_on_mut(host).health_check_mins = val;
                        this.save_settings_on(host);
                        cx.notify();
                    });
                }),
        );
        let health_group = SGroup::new(
            crate::tr("Health and threads"),
            vec![
                health_interval_row,
                self.srow(
                    "compact_idle",
                    crate::tr("Compact idle threads"),
                    crate::tr("Compact a thread's context after it has been idle a while."),
                )
                .keywords(["compact", "idle", "context"])
                .modified(compact_now != compact_def, move |_, cx| {
                    desk_compact_reset.update(cx, |this, cx| {
                        this.settings_on_mut(host).compact_idle = compact_def;
                        this.save_settings_on(host);
                        cx.notify();
                    });
                })
                .switch(compact_now, move |on, _, cx| {
                    desk_compact.update(cx, |this, cx| {
                        this.settings_on_mut(host).compact_idle = on;
                        this.save_settings_on(host);
                        cx.notify();
                    });
                }),
            ],
        )
        .description(crate::tr(
            "How u0 checks agents and keeps their threads alive.",
        ));

        // ── Agents outside u0 & Writer link ────────────────────────────────
        let acts = settings.outside_acts;
        let desk_acts = cx.entity();
        let outside_group = SGroup::of(
            crate::tr("Agents outside u0"),
            vec![
                self.srow(
                    "outside_acts",
                    crate::tr("Agents outside u0 may act"),
                    crate::tr(
                        "Off, they only read. On, they may write or stop a turn, asking you first.",
                    ),
                )
                .switch(acts, move |on, _, cx| {
                    desk_acts.update(cx, |this, cx| {
                        this.settings_on_mut(host).outside_acts = on;
                        this.save_settings_on(host);
                        cx.notify();
                    });
                })
                .into_search_row(),
                self.srow(
                    "new_tools_key",
                    crate::tr("Key for agents outside u0"),
                    crate::tr("The key survives restarts; a new key revokes the old one."),
                )
                .control(
                    CarbonButton::new("new-tools-key", crate::tr("New key"))
                        .variant(ButtonVariant::Secondary)
                        .size(ButtonSize::Sm)
                        .disabled(self.edited_offline())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.call(host, crate::proto::Call::NewToolsKey);
                            cx.notify();
                        })),
                )
                .into_search_row(),
                whole_row(
                    "agents-mcp-row",
                    "mcp tools",
                    super::pairing::add_u0_to_agent_card("agents-mcp"),
                ),
            ],
        );

        let desk_writing = cx.entity();
        let writer_group = SGroup::new(
            crate::tr("Writer"),
            vec![
                SRow::new("agents-writer-row", crate::tr("Writer"))
                    .description(crate::tr(
                        "One of the agents above and one of its models. Chosen in Writing.",
                    ))
                    .keywords(["writer", "titles", "commits"])
                    .control(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(ui::fine(faces, self.writer_shown()))
                            .child(
                                CarbonButton::new(
                                    "agents-go-writing",
                                    crate::tr("Change in Writing"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, window, cx| {
                                    desk_writing.update(cx, |this, cx| {
                                        this.pick_settings_tab(Tab::Writing, window, cx);
                                    });
                                }),
                            ),
                    ),
            ],
        )
        .description(crate::tr(
            "u0 has no model of its own. When it needs words it asks one of your agents.",
        ));

        carbon_page(
            self.page_id("settings-agents"),
            Tab::Agents.title(),
            crate::tr(
                "The coding agents on this machine. Each signs in with its own CLI, so u0 never sees those credentials.",
            ),
            self.carbon_settings_banner(Tab::Agents, cx),
            vec![
                instances_group,
                registry_group,
                models_group,
                health_group,
                outside_group,
                writer_group,
            ],
            query,
            faces,
        )
    }

    fn provider_instance_card(
        &self,
        faces: &Faces,
        host: crate::hub::Host,
        slot: &crate::hub::Slot,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = slot.entry.id.clone();
        let (base, account_suffix) = crate::registry::instance(&id);
        let provider_name = self.name_of(base);
        let card_name = if let Some(acct) = account_suffix {
            format!("{provider_name} · {acct}")
        } else {
            provider_name.clone()
        };
        let here = self.here_on(host, &id).or_else(|| self.here_on(host, base));
        let installed_ver = here.and_then(|h| h.installed.as_deref());
        let has_update = installed_ver.is_some_and(|v| v != slot.entry.version);
        let status = match (&slot.stage, &slot.auth) {
            (Stage::Missing(_) | Stage::Failed(_), _) => ProviderStatus::Error,
            (_, Auth::Needed(_)) => ProviderStatus::Signin,
            _ if has_update => ProviderStatus::Updating,
            _ => ProviderStatus::Ready,
        };
        let models_count = {
            let listed = self
                .option_values(
                    host,
                    &id,
                    &agent_client_protocol::v1::schema::SessionConfigOptionCategory::Model,
                )
                .len();
            let custom = self.edited().models.get(&id).map_or(0, Vec::len);
            listed + custom
        };
        let login_cmd = here
            .and_then(|h| h.cli.as_ref())
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let env_var = crate::registry::known(base)
            .and_then(|k| k.4)
            .and_then(|var| {
                self.edited()
                    .env
                    .get(&id)
                    .and_then(|m| m.get(var))
                    .and_then(|o| o.as_deref())
                    .map(|val| format!("{var}={}", Desk::shown(std::path::Path::new(val))))
            });

        let mut card = ProviderInstanceCard::new(
            SharedString::from(format!("prov-card-{}-{id}", host.0)),
            card_name,
            provider_name,
        )
        .mark(ui::mark(faces, &self.mark_of(&id), 32.))
        .status(status)
        .texts(ProviderCardTexts {
            status: Some(crate::tr(status.label())),
            more: crate::tr("More"),
            account: crate::tr("Authenticated as"),
            models: crate::tr("Models"),
            available: std::rc::Rc::new(|n| crate::tr_with("%{n} available", &[("n", &n)])),
            endpoint: crate::tr("Environment"),
            sign_in_run: (crate::tr("Sign in by running "), ".".into()),
            sign_in: crate::tr("Sign in with the agent's login command."),
            run: crate::tr("Run in terminal"),
            signed_in: crate::tr("I've signed in"),
            not_found: crate::tr("The CLI was not found on PATH."),
            set_path: crate::tr("Set path…"),
        });

        if status == ProviderStatus::Ready || status == ProviderStatus::Updating {
            let acct_label = account_suffix.map_or_else(
                || crate::tr("Signed in by its CLI").to_string(),
                str::to_owned,
            );
            card = card.account(acct_label);
        }
        if let Some(ver) = installed_ver {
            card = card.version(ver.to_owned());
        }
        if models_count > 0 {
            card = card.models(models_count);
        }
        if let Some(env_str) = env_var {
            card = card.env(env_str);
        }
        if let Some(cmd) = login_cmd {
            card = card.login_command(cmd);
        }

        let (id_more, id_run, id_signed, id_path) = (id.clone(), id.clone(), id.clone(), id);
        let (desk_more, desk_run, desk_signed, desk_path) =
            (cx.entity(), cx.entity(), cx.entity(), cx.entity());
        let offline = self.edited_offline();
        let mut card = card
            .on_more(move |window, cx| {
                let id = id_more.clone();
                desk_more.update(cx, |this, cx| this.open_agent(host, &id, window, cx));
            })
            .on_set_path(move |window, cx| {
                let id = id_path.clone();
                desk_path.update(cx, |this, cx| this.open_agent(host, &id, window, cx));
            });
        if !offline {
            card = card
                .on_run(move |_, cx| {
                    let id = id_run.clone();
                    desk_run.update(cx, |this, cx| {
                        this.pages.agent_signing_in = Some(id.clone());
                        this.sign_in_agent(host, &id, cx);
                        cx.notify();
                    });
                })
                .on_signed_in(move |_, cx| {
                    let id = id_signed.clone();
                    desk_signed.update(cx, |this, cx| {
                        this.pages.agent_signing_in = None;
                        this.recheck_auth(host, &id, cx);
                    });
                });
        }
        card.into_any_element()
    }

    fn custom_agent_card(
        &self,
        faces: &Faces,
        host: crate::hub::Host,
        id: &str,
        custom: &CustomAgent,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let found = !custom.command.trim().is_empty()
            && !matches!(
                self.here_on(host, id).and_then(|h| h.missing.as_ref()),
                Some(crate::registry::Missing::Command(_))
            );
        let desk_del = cx.entity();
        let cid = id.to_owned();
        let custom_locked = self.edited_locked(&["custom_agents", "enabled"]);
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(16.))
            .bg(theme::role(ColorRole::Layer01))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(ui::mark(faces, &self.mark_of(id), 32.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .child(
                                ui::text(faces, custom.name.clone())
                                    .text_size(px(16.))
                                    .weight(gpui::FontWeight::SEMIBOLD),
                            )
                            .child(ui::fine(faces, crate::tr("Custom ACP command"))),
                    )
                    .child(
                        CarbonButton::new(
                            SharedString::from(format!("drop-custom-agent-{id}")),
                            crate::tr("Remove"),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(custom_locked)
                        .on_click(move |_, _, cx| {
                            let key = cid.clone();
                            desk_del.update(cx, |this, cx| {
                                this.settings_on_mut(host).custom_agents.remove(&key);
                                this.purge_agent_state(host, &key);
                                this.save_settings_on(host);
                                this.fill_slots(host);
                                cx.notify();
                            });
                        }),
                    ),
            )
            .child(ui::fine_mono(faces, custom.command.clone()))
            .when(!found, |d| {
                d.child(ui::fine(faces, crate::tr("Command not found on PATH.")))
            })
            .into_any_element()
    }

    fn add_instance_dashed_card(
        &self,
        faces: &Faces,
        host: crate::hub::Host,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let desk_inst = cx.entity();
        let desk_custom = cx.entity();
        let desk_save_custom = cx.entity();
        let desk_cancel_custom = cx.entity();
        let mut box_div = div()
            .flex()
            .flex_col()
            .justify_center()
            .gap(px(8.))
            .p(px(16.))
            .border_1()
            .border_dashed()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .bg(theme::bg())
            .child(
                ui::text(faces, crate::tr("Another account or agent"))
                    .text_size(px(crate::style::BODY))
                    .weight(gpui::FontWeight::SEMIBOLD),
            )
            .child(ui::fine(
                faces,
                crate::tr("A second Codex or Claude account is its own instance."),
            ));

        let custom_locked = self.edited_locked(&["custom_agents", "enabled"]);
        let accounts_locked = self.edited_locked(&["enabled", "env"]);
        if self.pages.show_add_custom_agent {
            box_div = box_div
                .child(
                    CarbonInput::new("custom-agent-name", &self.pages.custom_agent_name)
                        .label(crate::tr("Name"))
                        .placeholder(crate::tr("My agent"))
                        .size(FieldSize::Sm)
                        .layer(LayerLevel::Two)
                        .disabled(custom_locked),
                )
                .child(
                    CarbonInput::new("custom-agent-cmd", &self.pages.custom_agent_cmd)
                        .label(crate::tr("ACP command"))
                        .placeholder("/usr/local/bin/my-agent --acp")
                        .size(FieldSize::Sm)
                        .layer(LayerLevel::Two)
                        .disabled(custom_locked),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .pt(px(4.))
                        .child(
                            CarbonButton::new("save-custom-agent", crate::tr("Add"))
                                .variant(ButtonVariant::Primary)
                                .size(ButtonSize::Sm)
                                .disabled(custom_locked)
                                .on_click(move |_, window, cx| {
                                    desk_save_custom.update(cx, |this, cx| {
                                        let name = this
                                            .pages
                                            .custom_agent_name
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        let command = this
                                            .pages
                                            .custom_agent_cmd
                                            .read(cx)
                                            .value()
                                            .trim()
                                            .to_owned();
                                        if name.is_empty() || command.is_empty() {
                                            return;
                                        }
                                        let base = crate::git::slug(&name);
                                        if base.is_empty() {
                                            return;
                                        }
                                        let is_registry_id = |cand: &str, d: &Self| {
                                            d.registry.agents.iter().any(|e| e.id == cand)
                                                || crate::registry::known(cand).is_some()
                                        };
                                        let mut id = if is_registry_id(&base, this) {
                                            format!("custom-{base}")
                                        } else {
                                            base.clone()
                                        };
                                        let mut n = 2u32;
                                        while is_registry_id(&id, this)
                                            || this
                                                .settings_on(host)
                                                .custom_agents
                                                .contains_key(&id)
                                        {
                                            id = format!("{base}-{n}");
                                            n += 1;
                                        }
                                        let set = this.settings_on_mut(host);
                                        set.custom_agents
                                            .insert(id.clone(), CustomAgent { name, command });
                                        if !set.enabled.contains(&id) {
                                            set.enabled.push(id);
                                        }
                                        this.save_settings_on(host);
                                        this.fill_slots(host);
                                        this.look_here(host);
                                        this.pages.custom_agent_name.update(cx, |i, cx| {
                                            i.set_value("", window, cx);
                                        });
                                        this.pages.custom_agent_cmd.update(cx, |i, cx| {
                                            i.set_value("", window, cx);
                                        });
                                        this.pages.show_add_custom_agent = false;
                                        cx.notify();
                                    });
                                }),
                        )
                        .child(
                            CarbonButton::new("cancel-custom-agent", crate::tr("Cancel"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    desk_cancel_custom.update(cx, |this, cx| {
                                        this.pages.show_add_custom_agent = false;
                                        cx.notify();
                                    });
                                }),
                        ),
                );
        } else if self.pages.show_add_instance {
            let mut choices: Vec<AnyElement> = Vec::new();
            for &(agent_id, .., var, _) in &crate::registry::KNOWN {
                if var.is_some() {
                    let aid = agent_id.to_owned();
                    let d = cx.entity();
                    choices.push(
                        CarbonButton::new(
                            SharedString::from(format!("pick-inst-{agent_id}")),
                            self.name_of(agent_id),
                        )
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .disabled(accounts_locked)
                        .on_click(move |_, window, cx| {
                            let aid = aid.clone();
                            d.update(cx, |this, cx| {
                                this.pages.show_add_instance = false;
                                this.pages.agent_show_add_account = true;
                                this.open_agent(host, &aid, window, cx);
                            });
                        })
                        .into_any_element(),
                    );
                }
            }
            let desk_back = cx.entity();
            box_div = box_div.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(4.))
                    .children(choices)
                    .child(
                        CarbonButton::new("cancel-pick-inst", crate::tr("Cancel"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                desk_back.update(cx, |this, cx| {
                                    this.pages.show_add_instance = false;
                                    cx.notify();
                                });
                            }),
                    ),
            );
        } else {
            box_div = box_div.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(8.))
                    .pt(px(4.))
                    .child(
                        CarbonButton::new("agents-add-instance", crate::tr("Add instance"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Add)
                            .disabled(accounts_locked)
                            .on_click(move |_, _, cx| {
                                desk_inst.update(cx, |this, cx| {
                                    this.pages.show_add_instance = true;
                                    this.pages.show_add_custom_agent = false;
                                    cx.notify();
                                });
                            }),
                    )
                    .child(
                        CarbonButton::new("agents-add-acp", crate::tr("Add ACP command"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .disabled(custom_locked)
                            .on_click(move |_, _, cx| {
                                desk_custom.update(cx, |this, cx| {
                                    this.pages.show_add_custom_agent = true;
                                    this.pages.show_add_instance = false;
                                    cx.notify();
                                });
                            }),
                    ),
            );
        }

        box_div.into_any_element()
    }

    fn registry_agent_row(
        &self,
        host: crate::hub::Host,
        e: &crate::registry::Entry,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = e.id.clone();
        let on = self.edited().enabled.contains(&id);
        let here = self.here_on(host, &id).cloned().unwrap_or_default();
        let installed = self.here_on(host, &id).is_some() && here.missing.is_none();
        let slot = self.slot(host, &id);
        let stage = slot.map(|s| &s.stage);
        let auth = slot.map(|s| &s.auth);
        let version = here.installed.clone().unwrap_or_else(|| e.version.clone());

        let (agent_state, progress) = match stage {
            Some(Stage::Installing(p)) => (AgentState::Installing, p.share.unwrap_or(0.) * 100.),
            _ if !installed && !on => (AgentState::Missing, 0.),
            _ => (AgentState::Installed, 0.),
        };

        let accounts: Vec<SharedString> = self
            .edited()
            .enabled
            .iter()
            .filter(|e_id| crate::registry::instance(e_id).0 == id)
            .map(|e_id| self.name_of(e_id).into())
            .collect();

        let (id_inst, id_upd, id_sign, id_cancel, id_tog) =
            (id.clone(), id.clone(), id.clone(), id.clone(), id.clone());
        let (d_inst, d_upd, d_sign, d_cancel, d_tog) = (
            cx.entity(),
            cx.entity(),
            cx.entity(),
            cx.entity(),
            cx.entity(),
        );

        let offline = self.edited_offline();
        let enabled_locked = self.edited_locked(&["enabled"]);
        let switch_shown =
            agent_state != AgentState::Missing && !matches!(stage, Some(Stage::Installing(_)));
        let mark = ui::mark(crate::fonts::faces(cx), &self.mark_of(&id), 24.);
        let agent_texts = AgentRowTexts {
            installing: crate::tr("Installing"),
            updating: crate::tr("Updating"),
            not_installed: crate::tr("Not installed"),
            signed_in: crate::tr("Signed in"),
            accounts: std::rc::Rc::new(|n| crate::tr_with(" · %{n} accounts", &[("n", &n)])),
            not_signed_in: crate::tr("Not signed in"),
            available: std::rc::Rc::new(|v| {
                crate::tr_with("· %{version} available", &[("version", &v)])
            }),
            install: crate::tr("Install"),
            update: crate::tr("Update"),
            sign_in: crate::tr("Sign in"),
            cancel: crate::tr("Cancel"),
            enabled: std::rc::Rc::new(|name| crate::tr_with("%{name} enabled", &[("name", &name)])),
        };
        let mut row = AgentRow::new(
            SharedString::from(format!("reg-agent-{}-{id}", host.0)),
            self.name_of(&id),
        )
        .mark(mark)
        .version(version)
        .state(agent_state)
        .progress(progress)
        .enabled(on)
        .signed_in(matches!(auth, Some(Auth::Ready)))
        .accounts(accounts)
        .latest(e.version.clone())
        .texts(agent_texts)
        .on_install(move |window, cx| {
            let id = id_inst.clone();
            d_inst.update(cx, |this, cx| {
                this.open_agent(host, &id, window, cx);
            });
        });
        if !offline {
            row = row
                .on_update(move |_, cx| {
                    let id = id_upd.clone();
                    d_upd.update(cx, |this, cx| this.install(host, &id, cx));
                })
                .on_sign_in(move |_, cx| {
                    let id = id_sign.clone();
                    d_sign.update(cx, |this, cx| this.sign_in_agent(host, &id, cx));
                })
                .on_cancel(move |_, cx| {
                    let id = id_cancel.clone();
                    d_cancel.update(cx, |this, cx| this.cancel_install(host, &id, cx));
                });
        }
        if !enabled_locked {
            row = row.on_toggle(move |_, _, cx| {
                let id = id_tog.clone();
                d_tog.update(cx, |this, cx| this.toggle_agent(host, &id, cx));
            });
        }

        if !matches!(stage, Some(Stage::Installing(_))) {
            row = row.accent(1);
        }

        div()
            .relative()
            .w_full()
            .child(row)
            .when(enabled_locked && switch_shown, |d| {
                d.child(
                    div()
                        .absolute()
                        .right_0()
                        .top_0()
                        .bottom_0()
                        .w(px(52.))
                        .cursor_not_allowed()
                        .occlude(),
                )
            })
    }

    fn agents_models_group(&self, host: crate::hub::Host, cx: &mut Context<Self>) -> SGroup {
        struct ModelEntry {
            row_id: String,
            agent_id: String,
            model_id: String,
            model_label: String,
            agent_label: String,
            listed_by: String,
            status_label: String,
            visible: bool,
        }

        let settings = self.edited();
        let writer_agent = settings.writer.agent.as_deref();
        let writer_model = settings.writer.model.as_deref();

        let mut entries: Vec<ModelEntry> = Vec::new();
        for slot in self.slots_on(host) {
            let aid = &slot.entry.id;
            let aname = self.name_of(aid);
            let hidden = settings.hidden_models.get(aid);
            for (mid, mname) in self.option_values(
                host,
                aid,
                &agent_client_protocol::v1::schema::SessionConfigOptionCategory::Model,
            ) {
                let is_hidden = hidden.is_some_and(|list| list.contains(&mid));
                let mut status = if is_hidden {
                    crate::tr("Hidden").to_string()
                } else {
                    crate::tr("Shown").to_string()
                };
                if !is_hidden {
                    if settings.default_agent.as_deref() == Some(aid.as_str())
                        && settings.default_model.as_deref() == Some(mid.as_str())
                    {
                        status = crate::tr("Shown · default").to_string();
                    } else if writer_agent == Some(aid.as_str())
                        && writer_model == Some(mid.as_str())
                    {
                        status = crate::tr("Shown · Writer").to_string();
                    }
                }
                entries.push(ModelEntry {
                    row_id: format!("{aid}::{mid}"),
                    agent_id: aid.clone(),
                    model_id: mid,
                    model_label: mname,
                    agent_label: aname.clone(),
                    listed_by: aname.clone(),
                    status_label: status,
                    visible: !is_hidden,
                });
            }
            for mid in settings.models.get(aid).into_iter().flatten() {
                if entries
                    .iter()
                    .any(|e| e.agent_id == *aid && e.model_id == *mid)
                {
                    continue;
                }
                let is_hidden = hidden.is_some_and(|list| list.contains(mid));
                entries.push(ModelEntry {
                    row_id: format!("{aid}::{mid}"),
                    agent_id: aid.clone(),
                    model_id: mid.clone(),
                    model_label: mid.clone(),
                    agent_label: aname.clone(),
                    listed_by: crate::tr("You").to_string(),
                    status_label: crate::tr(if is_hidden { "Hidden" } else { "Shown" }).to_string(),
                    visible: !is_hidden,
                });
            }
        }

        if entries.is_empty() {
            return SGroup::new(
                crate::tr("Models"),
                vec![
                    SRow::new("models-empty", crate::tr("No models listed yet"))
                        .description(crate::tr(
                            "Models appear here once an enabled agent finishes probing.",
                        ))
                        .keywords(["models", "picker"]),
                ],
            )
            .description(crate::tr(
                "Each agent lists its own models; choose which appear in the picker.",
            ));
        }

        let lookup: std::collections::HashMap<String, (String, String, bool)> = entries
            .iter()
            .map(|e| {
                (
                    e.row_id.clone(),
                    (e.agent_id.clone(), e.model_id.clone(), e.visible),
                )
            })
            .collect();
        let desk_toggle = cx.entity();
        let models_locked = self.edited_locked(&["hidden_models"]);

        let rows: Vec<DataTableRow> = entries
            .into_iter()
            .map(|e| {
                DataTableRow::new(e.row_id)
                    .cell("model", e.model_label)
                    .cell("provider", e.agent_label)
                    .cell("picker", e.status_label)
                    .cell("from", e.listed_by)
            })
            .collect();

        let columns = vec![
            DataTableColumn::new("model", crate::tr("Model")),
            DataTableColumn::new("provider", crate::tr("Provider")),
            DataTableColumn::new("picker", crate::tr("In picker")).render(move |val, row| {
                let info = lookup.get(row.id.as_ref()).cloned();
                let checked = info.as_ref().is_some_and(|(_, _, v)| *v);
                let desk = desk_toggle.clone();
                let label = val.clone();
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        Switch::new(SharedString::from(format!("model-vis-{}", row.id)))
                            .size(SwitchSize::Sm)
                            .label(label.clone())
                            .hide_label(true)
                            .checked(checked)
                            .disabled(models_locked)
                            .on_checked_change(move |show, _, cx| {
                                if let Some((aid, mid, _)) = &info {
                                    let (aid, mid) = (aid.clone(), mid.clone());
                                    desk.update(cx, |this, cx| {
                                        let map = &mut this.settings_on_mut(host).hidden_models;
                                        let list = map.entry(aid.clone()).or_default();
                                        list.retain(|m| m != &mid);
                                        if !show {
                                            list.push(mid);
                                        }
                                        if list.is_empty() {
                                            map.remove(&aid);
                                        }
                                        this.save_settings_on(host);
                                        cx.notify();
                                    });
                                }
                            }),
                    )
                    .child(label)
                    .into_any_element()
            }),
            DataTableColumn::new("from", crate::tr("Listed by")),
        ];

        SGroup::of(
            crate::tr("Models"),
            vec![whole_row(
                "agents-models-table-row",
                "models picker hidden shown",
                DataTable::new("agents-models-table")
                    .size(TableSize::Sm)
                    .search(false)
                    .page_size(8)
                    .columns(columns)
                    .rows(rows),
            )],
        )
        .description(crate::tr(
            "Each agent lists its own models; choose which appear in the picker.",
        ))
    }
}
