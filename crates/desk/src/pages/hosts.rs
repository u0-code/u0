//! `Settings › Source control & issues` (`SetSourceControl.dc.html`): git hosts
//! with 20px brand marks and `AccountRow` states, split `Issue trackers`,
//! `Pulling and merging`, `Commit and pull request writing`, and `Review guides`.

use std::rc::Rc;

use gpui::{AnyElement, Context, SharedString, Window, div, prelude::*, px};
use u0ui::{
    components::{
        badge::{Badge, BadgeSize, BadgeVariant},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        form::FieldSize,
        input::Input as CarbonInput,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    theme::LayerLevel,
    u0::{
        primitives::Stepper,
        settings::{AccountRow, AccountRowTexts, TokenState},
    },
};

use super::{
    Tab,
    srow::{SGroup, SRow, carbon_page, whole_row},
};
use crate::{desk::Desk, fonts::Faces, forge::Host, settings::CommitStyle};

fn forge_domain(host: Host) -> &'static str {
    match host {
        Host::GitHub => "github.com",
        Host::GitLab => "gitlab.com",
        Host::Bitbucket => "bitbucket.org",
        Host::Azure => "dev.azure.com",
        Host::Linear => "linear.app",
    }
}

fn forge_mark(host: Host) -> AnyElement {
    let icon_name = match host {
        Host::GitHub => Some("github"),
        Host::GitLab => Some("gitlab"),
        Host::Bitbucket => Some("bitbucket"),
        Host::Linear => Some("linear"),
        Host::Azure => None,
    };
    icon_name
        .and_then(|slug| crate::ui::brand_icon(slug, 20.))
        .map_or_else(
            || {
                CarbonGlyph::carbon(CarbonIcon::Fork)
                    .size_length(px(20.))
                    .into_any_element()
            },
            IntoElement::into_any_element,
        )
}

impl Desk {
    /// Carbon `Source control & issues` page (`SetSourceControl.dc.html`).
    pub(super) fn source_control_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // ── 1. Source control hosts ───────────────────────────────────────
        let git_hosts = [Host::GitHub, Host::GitLab, Host::Bitbucket, Host::Azure];
        let mut sc_rows: Vec<(SharedString, AnyElement)> = Vec::new();
        for host in git_hosts {
            let n = Host::ALL.iter().position(|h| *h == host).unwrap_or(0);
            let seen = self.pages.forges.iter().find(|s| s.host == host);
            let has_token = seen.is_some_and(|s| s.token);
            let cli_ver = seen.and_then(|s| s.cli.as_deref());
            let token_state = if has_token {
                TokenState::Ok
            } else if cli_ver.is_some() {
                TokenState::Cli
            } else {
                TokenState::Missing
            };
            let host_sub = match (cli_ver, has_token) {
                (Some(v), _) => format!("{} · {v}", forge_domain(host)),
                (None, true) => {
                    crate::tr_with("%{domain} · Keychain", &[("domain", &forge_domain(host))])
                        .to_string()
                }
                (None, false) => forge_domain(host).to_owned(),
            };
            let texts = AccountRowTexts {
                state: Rc::new(|t| {
                    crate::tr(match t {
                        TokenState::Ok => "Token valid",
                        TokenState::Cli => "Signed in",
                        TokenState::Expiring => "Expires soon",
                        TokenState::Expired => "Token expired",
                        TokenState::Missing => "No token",
                        TokenState::Scopes => "Missing repo scope",
                    })
                }),
                action: Rc::new(move |t| {
                    crate::tr(match t {
                        TokenState::Ok => "Replace token",
                        TokenState::Cli => "Check sign-in",
                        TokenState::Expiring | TokenState::Expired => "Renew token",
                        TokenState::Missing => "Add token",
                        TokenState::Scopes => "Fix scopes",
                    })
                }),
                replace: crate::tr("Replace token"),
                remove: crate::tr("Remove account"),
                open_on: Rc::new(|f| crate::tr_with("Open on %{forge}", &[("forge", &f)])),
                more: Rc::new(|l| crate::tr_with("More actions for %{login}", &[("login", &l)])),
            };
            let offline = self.edited_offline();
            let (d_replace, d_forget_tok, d_open) = (cx.entity(), cx.entity(), cx.entity());
            let mut row =
                AccountRow::new(SharedString::from(format!("sc-account-{n}")), host.name())
                    .mark(forge_mark(host))
                    .forge(host.name())
                    .host(host_sub)
                    .token(token_state)
                    .texts(texts)
                    .on_open(move |_, cx| {
                        let url = format!("https://{}", forge_domain(host));
                        d_open.update(cx, |this, cx| this.browse(&url, cx));
                    });
            if !offline {
                row = row.on_replace(move |_, cx| {
                    d_replace.update(cx, |this, cx| {
                        if token_state == TokenState::Cli {
                            this.call(this.pages.on, crate::proto::Call::CheckForge(host));
                        }
                        this.pages.hosts_editing = if this.pages.hosts_editing == Some(host) {
                            None
                        } else {
                            Some(host)
                        };
                        cx.notify();
                    });
                });
                if has_token {
                    row = row.on_remove(move |_, cx| {
                        d_forget_tok.update(cx, |this, cx| this.set_token(host, None, cx));
                    });
                }
            }
            sc_rows.push(whole_row(
                SharedString::from(format!("sc-host-{n}")),
                format!("{} {} token", host.name(), forge_domain(host)),
                row,
            ));

            if self.pages.hosts_editing == Some(host) {
                sc_rows.push(whole_row(
                    SharedString::from(format!("sc-host-edit-{n}")),
                    "",
                    self.host_token_editor(n, host, cx),
                ));
            }
        }

        let offline = self.edited_offline();
        let (d_conn, d_self) = (cx.entity(), cx.entity());
        sc_rows.push(whole_row(
            "sc-hosts-footer",
            "connect account self hosted forgejo",
            div()
                .flex()
                .items_center()
                .gap(px(12.))
                .w_full()
                .child(
                    CarbonButton::new("sc-connect-btn", crate::tr("Connect an account"))
                        .variant(ButtonVariant::Tertiary)
                        .size(ButtonSize::Sm)
                        .icon(CarbonIcon::Add)
                        .disabled(offline)
                        .on_click(move |_, _, cx| {
                            d_conn.update(cx, |this, cx| {
                                this.pages.hosts_editing = Some(Host::GitHub);
                                cx.notify();
                            });
                        }),
                )
                .child(
                    CarbonButton::new("sc-self-hosted-btn", crate::tr("Add a self-hosted server"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .disabled(offline)
                        .on_click(move |_, _, cx| {
                            d_self.update(cx, |this, cx| {
                                this.pages.hosts_editing = Some(Host::GitLab);
                                cx.notify();
                            });
                        }),
                )
                .child(div().flex_1())
                .child(
                    Badge::new(crate::tr("Forgejo · Later"))
                        .variant(BadgeVariant::Outline)
                        .size(BadgeSize::Sm),
                ),
        ));
        let source_control = SGroup::of(crate::tr("Source control"), sc_rows);

        // ── 2. Issue trackers ─────────────────────────────────────────────
        let linear_ix = Host::ALL
            .iter()
            .position(|h| *h == Host::Linear)
            .unwrap_or(4);
        let linear_seen = self.pages.forges.iter().find(|s| s.host == Host::Linear);
        let linear_connected = linear_seen.is_some_and(|s| s.token);
        let gh_connected = self
            .pages
            .forges
            .iter()
            .any(|s| s.host == Host::GitHub && (s.token || s.cli.is_some()));
        let (d_lin_replace, d_lin_forget, d_lin_open) = (cx.entity(), cx.entity(), cx.entity());
        let linear_texts = AccountRowTexts {
            state: Rc::new(|t| {
                crate::tr(match t {
                    TokenState::Ok => "Token valid",
                    TokenState::Cli => "Signed in",
                    TokenState::Expiring => "Expires soon",
                    TokenState::Expired => "Token expired",
                    TokenState::Missing => "No token",
                    TokenState::Scopes => "Missing repo scope",
                })
            }),
            action: Rc::new(|t| {
                crate::tr(match t {
                    TokenState::Ok => "Replace token",
                    TokenState::Cli => "Check sign-in",
                    TokenState::Expiring | TokenState::Expired => "Renew token",
                    TokenState::Missing => "Add token",
                    TokenState::Scopes => "Fix scopes",
                })
            }),
            replace: crate::tr("Replace token"),
            remove: crate::tr("Remove account"),
            open_on: Rc::new(|f| crate::tr_with("Open on %{forge}", &[("forge", &f)])),
            more: Rc::new(|l| crate::tr_with("More actions for %{login}", &[("login", &l)])),
        };
        let mut linear_row = AccountRow::new("tracker-linear", "Linear")
            .mark(forge_mark(Host::Linear))
            .forge("Linear")
            .host("linear.app")
            .token(if linear_connected {
                TokenState::Ok
            } else {
                TokenState::Missing
            })
            .texts(linear_texts)
            .action_label(crate::tr(if linear_connected {
                "Replace token"
            } else {
                "Add token"
            }))
            .on_open(move |_, cx| {
                d_lin_open.update(cx, |this, cx| this.browse("https://linear.app", cx));
            });
        if !offline {
            linear_row = linear_row.on_replace(move |_, cx| {
                d_lin_replace.update(cx, |this, cx| {
                    this.pages.hosts_editing = if this.pages.hosts_editing == Some(Host::Linear) {
                        None
                    } else {
                        Some(Host::Linear)
                    };
                    cx.notify();
                });
            });
            if linear_connected {
                linear_row = linear_row.on_remove(move |_, cx| {
                    d_lin_forget.update(cx, |this, cx| this.set_token(Host::Linear, None, cx));
                });
            }
        }
        let mut tracker_rows = vec![whole_row(
            "tracker-linear-row",
            "linear issues tracker",
            linear_row,
        )];
        if self.pages.hosts_editing == Some(Host::Linear) {
            tracker_rows.push(whole_row(
                "tracker-linear-edit",
                "",
                self.host_token_editor(linear_ix, Host::Linear, cx),
            ));
        }
        tracker_rows.push(
            SRow::new("tracker-github-issues", crate::tr("GitHub Issues"))
                .description(crate::tr(if gh_connected {
                    "Enabled via GitHub above."
                } else {
                    "Connect GitHub above to read and open issues."
                }))
                .control(forge_mark(Host::GitHub))
                .into_search_row(),
        );
        let trackers = SGroup::of(crate::tr("Issue trackers"), tracker_rows);

        // ── 3. Pulling and merging ────────────────────────────────────────
        let fetch_on = self.edited().fetch_every.is_some();
        let fetch_mins = self.edited().fetch_every.unwrap_or(5);
        let (d_f1, d_f2, d_f3) = (cx.entity(), cx.entity(), cx.entity());
        let fetch_switch = self
            .srow(
                "fetch_every_on",
                crate::tr("Background git fetch"),
                crate::tr("Fetch project remotes periodically in the background."),
            )
            .policy_key("fetch_every")
            .modified(
                self.edited().fetch_every.is_some()
                    != crate::settings::Settings::default().fetch_every.is_some(),
                move |_, cx| {
                    d_f1.update(cx, |this, cx| {
                        this.edited_mut().fetch_every =
                            crate::settings::Settings::default().fetch_every;
                        this.save_edited();
                        cx.notify();
                    });
                },
            )
            .switch(fetch_on, move |on, _, cx| {
                d_f2.update(cx, |this, cx| {
                    this.edited_mut().fetch_every = if on { Some(fetch_mins.max(1)) } else { None };
                    this.save_edited();
                    cx.notify();
                });
            });

        let mut fetch_stepper = self
            .srow(
                "fetch_every",
                crate::tr("Git fetch interval"),
                crate::tr("Minutes between background fetches from each remote."),
            )
            .disabled(self.edited_offline() || !fetch_on);
        let fetch_locked = fetch_stepper.is_locked();
        fetch_stepper = fetch_stepper.control(
            Stepper::new("fetch-every-stepper")
                .value(f64::from(fetch_mins))
                .min(1.)
                .max(60.)
                .step(1.)
                .unit(crate::tr("min"))
                .level(LayerLevel::Two)
                .disabled(fetch_locked)
                .on_value_change(move |v, _, cx| {
                    #[allow(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped positive stepper range 1..=60 fits u32"
                    )]
                    let mins = (v.round().clamp(1., 60.)) as u32;
                    d_f3.update(cx, |this, cx| {
                        this.edited_mut().fetch_every = Some(mins);
                        this.save_edited();
                        cx.notify();
                    });
                }),
        );

        let pulling = SGroup::new(
            crate::tr("Pulling and merging"),
            vec![
                self.machine_switch(
                    "auto_pull",
                    "Automatically pull",
                    "Fast-forward clean default branches on startup and each fetch.",
                    |s| s.auto_pull,
                    |s, v| s.auto_pull = v,
                    cx,
                ),
                fetch_switch,
                fetch_stepper,
                self.machine_srow(
                    "merge",
                    "Default merge method",
                    "Used by Merge and by merging once checks pass.",
                    [
                        ("Squash", crate::git::Method::Squash),
                        ("Merge commit", crate::git::Method::Merge),
                        ("Rebase", crate::git::Method::Rebase),
                    ],
                    |s| s.merge,
                    |s, v| s.merge = v,
                    cx,
                ),
            ],
        );

        // ── 4. Commit and pull request writing ────────────────────────────
        let edited_writer = &self.edited().writer;
        let writer_agent = edited_writer.agent.as_deref().map_or_else(
            || crate::tr("The thread's own agent").to_string(),
            |id| self.name_of(id),
        );
        let desk_writing = cx.entity();
        let writing = SGroup::new(
            crate::tr("Commit and pull request writing"),
            vec![
                SRow::new("sc-writer", crate::tr("Writer"))
                    .description(writer_agent)
                    .button(
                        crate::tr("Change in Writing"),
                        ButtonVariant::Ghost,
                        move |window, cx| {
                            desk_writing.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Writing, window, cx);
                            });
                        },
                    ),
                self.machine_srow(
                    "commit_style",
                    "Commit message style",
                    "Format the Writer follows for generated commit messages.",
                    [
                        ("Match repository history", CommitStyle::MatchHistory),
                        ("Conventional Commits", CommitStyle::Conventional),
                        ("Plain", CommitStyle::Plain),
                    ],
                    |s| s.commit_style,
                    |s, v| s.commit_style = v,
                    cx,
                ),
                self.machine_switch(
                    "uncredit",
                    "Include agent credit",
                    "Keep agent attribution lines in squashed commit messages.",
                    |s| !s.uncredit,
                    |s, v| s.uncredit = !v,
                    cx,
                ),
                self.machine_switch(
                    "sign_commits",
                    "Sign commits",
                    "Sign commits created by u0 using git's configured signing key.",
                    |s| s.sign_commits,
                    |s, v| s.sign_commits = v,
                    cx,
                ),
                self.machine_switch(
                    "run_git_hooks",
                    "Run git hooks",
                    "Execute repository git hooks when committing or pushing from u0.",
                    |s| s.run_git_hooks,
                    |s, v| s.run_git_hooks = v,
                    cx,
                ),
                self.machine_switch(
                    "pr_drafts",
                    "Open pull requests as drafts",
                    "Create new pull requests as drafts by default.",
                    |s| s.pr_drafts,
                    |s, v| s.pr_drafts = v,
                    cx,
                ),
                self.machine_switch(
                    "pr_templates",
                    "Use pull request templates",
                    "Populate pull request descriptions from repository PR templates.",
                    |s| s.pr_templates,
                    |s, v| s.pr_templates = v,
                    cx,
                ),
            ],
        );

        // ── 5. Review guides ──────────────────────────────────────────────
        let desk_guide_w = cx.entity();
        let review_guides = SGroup::new(
            crate::tr("Review guides"),
            vec![
                self.machine_switch(
                    "review_guides",
                    "Guided pull request reviews",
                    "Show Writer-generated review tours on the pull request review page.",
                    |s| s.review_guides,
                    |s, v| s.review_guides = v,
                    cx,
                )
                .badge(crate::tr("Preview")),
                SRow::new("sc-guide-instructions", crate::tr("Guide instructions"))
                    .description(if self.edited().writer.guides.trim().is_empty() {
                        crate::tr("None set — u0's default tour format is used.")
                    } else {
                        self.edited().writer.guides.trim().to_owned().into()
                    })
                    .button(
                        crate::tr("Change in Writing"),
                        ButtonVariant::Ghost,
                        move |window, cx| {
                            desk_guide_w.update(cx, |this, cx| {
                                this.pick_settings_tab(Tab::Writing, window, cx);
                            });
                        },
                    ),
            ],
        );

        carbon_page(
            self.page_id("settings-source-control"),
            Tab::SourceControl.title(),
            crate::tr("Accounts for pull requests and issues, and what a merge keeps."),
            self.carbon_settings_banner(Tab::SourceControl, cx),
            vec![source_control, trackers, pulling, writing, review_guides],
            query,
            faces,
        )
    }

    fn host_token_editor(&self, n: usize, host: Host, cx: &mut Context<Self>) -> AnyElement {
        let offline = self.edited_offline();
        let (d_keep, d_cancel) = (cx.entity(), cx.entity());
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .w_full()
            .child(
                div().flex_1().child(
                    CarbonInput::new(
                        SharedString::from(format!("forge-token-{n}")),
                        &self.pages.tokens[n],
                    )
                    .placeholder(crate::tr("a token"))
                    .layer(LayerLevel::Two)
                    .size(FieldSize::Sm)
                    .password(true)
                    .disabled(offline),
                ),
            )
            .child(
                CarbonButton::new(
                    SharedString::from(format!("keep-token-{n}")),
                    crate::tr("Keep"),
                )
                .variant(ButtonVariant::Primary)
                .size(ButtonSize::Sm)
                .disabled(offline)
                .on_click(move |_, window, cx| {
                    d_keep.update(cx, |this, cx| {
                        this.keep_token(n, host, window, cx);
                    });
                }),
            )
            .child(
                CarbonButton::new(
                    SharedString::from(format!("cancel-token-{n}")),
                    crate::tr("Cancel"),
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .on_click(move |_, _, cx| {
                    d_cancel.update(cx, |this, cx| {
                        this.pages.hosts_editing = None;
                        cx.notify();
                    });
                }),
            )
            .into_any_element()
    }

    fn keep_token(&mut self, n: usize, host: Host, window: &mut Window, cx: &mut Context<Self>) {
        let token = self.pages.tokens[n].read(cx).value().trim().to_owned();
        if token.is_empty() {
            return;
        }
        self.pages.tokens[n].update(cx, |i, cx| i.set_value("", window, cx));
        self.pages.hosts_editing = None;
        self.set_token(host, Some(token), cx);
    }
}
