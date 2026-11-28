//! `Settings › Worktrees` (`SetWorktrees.dc.html`): where a thread's own
//! worktree is made, what its branch begins with and starts from, what it
//! is given of your checkout, and when it is taken away.

use gpui::{
    AnyElement, Context, Div, IntoElement as _, ParentElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

use gpui::Entity;
use gpui::component::input::InputState;

use super::{
    Pages, Tab,
    srow::{SGroup, SRow, carbon_page},
};
use u0ui::components::button::{Button as CarbonButton, ButtonSize, ButtonVariant};

use crate::{
    desk::Desk,
    fonts::Faces,
    hub::Host,
    settings::{Settings, Submodules, WorktreeBase},
};

impl Desk {
    /// Carbon `Worktrees` page.
    pub(super) fn worktrees_tab(
        &self,
        query: &str,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let scoped = self.pages.scope.is_some();
        let groups = vec![
            SGroup::new(
                crate::tr("Creating worktrees"),
                vec![
                    self.worktree_location_srow(scoped, cx),
                    self.text_srow(
                        "branch_prefix",
                        "Worktree branches begin with",
                        "Then the name the writer gives the work, as in u0/retry-s3-uploads.",
                        |p| &p.prefix,
                        |s| &mut s.branch_prefix,
                        faces,
                        cx,
                    ),
                    self.own_srow(
                        "branch_kind",
                        "Or they begin with",
                        "The kind of work, as the writer sees it: feat/, fix/, docs/.",
                        [("The prefix", false), ("The kind of work", true)],
                        |s| s.branch_kind,
                        |s, v| s.branch_kind = v,
                        cx,
                    ),
                    self.own_srow(
                        "worktree_from",
                        "New worktrees start from",
                        "Where a thread names no branch of its own.",
                        [
                            ("The remote's default, fetched", WorktreeBase::OriginDefault),
                            ("Your own default branch", WorktreeBase::LocalMain),
                            ("Where the folder is", WorktreeBase::CurrentBranch),
                        ],
                        |s| s.worktree_from,
                        |s, v| s.worktree_from = v,
                        cx,
                    ),
                    self.text_srow(
                        "copy_untracked",
                        "Copy untracked files",
                        "Copied from your checkout into each new worktree. They may hold secrets.",
                        |p| &p.copy_untracked,
                        |s| &mut s.copy_untracked,
                        faces,
                        cx,
                    ),
                    self.own_srow(
                        "submodules",
                        "Submodules",
                        "How far a new worktree's submodules are checked out.",
                        [
                            ("Recursive", Submodules::Recursive),
                            ("Top level", Submodules::Top),
                            ("Skip", Submodules::Skip),
                        ],
                        |s| s.submodules,
                        |s, v| s.submodules = v,
                        cx,
                    ),
                ],
            )
            .description(crate::tr(
                "Where new worktrees go and what they begin with.",
            )),
            SGroup::new(
                crate::tr("Cleanup"),
                vec![self.own_srow(
                    "tidy_after",
                    "An archived thread's worktree is taken away after",
                    "Its branch and any uncommitted worktree stay; reopening restores it.",
                    [
                        ("A day", Some(1)),
                        ("7 days", Some(7)),
                        ("30 days", Some(30)),
                        ("Never", None),
                    ],
                    |s| s.tidy_after,
                    |s, v| s.tidy_after = v,
                    cx,
                )],
            )
            .description(crate::tr("When finished worktrees are removed.")),
        ];
        carbon_page(
            "settings-worktrees",
            Tab::Worktrees.title(),
            crate::tr(
                "A thread can work in a worktree of its own and leave your checkout as it is.",
            ),
            Some(
                self.scoped_banners(Tab::Worktrees, faces, cx)
                    .into_any_element(),
            ),
            groups,
            query,
            faces,
        )
    }

    /// A setting of the machine the page is of, written in a field, saved
    /// as it is typed, reset to its default; set for every project there.
    #[allow(
        clippy::too_many_arguments,
        reason = "a text setting row binds its key, copy, field and the setting it writes"
    )]
    fn text_srow(
        &self,
        id: &'static str,
        title: &'static str,
        about: &'static str,
        field: fn(&Pages) -> &Entity<InputState>,
        of: fn(&mut Settings) -> &mut String,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> SRow {
        let default = of(&mut Settings::default()).clone();
        let changed = field(&self.pages).read(cx).value().trim() != default;
        let desk = cx.entity();
        self.srow(id, crate::tr(title), crate::tr(about))
            .disabled(self.pages.scope.is_some())
            .modified(changed, move |window, cx| {
                let default = default.clone();
                desk.update(cx, |this, cx| {
                    default.clone_into(of(this.edited_mut()));
                    field(&this.pages)
                        .clone()
                        .update(cx, |i, cx| i.set_value(default, window, cx));
                    this.save_edited();
                    cx.notify();
                });
            })
            .text_input(field(&self.pages), faces, true)
    }

    /// Where new worktrees are made on the machine the page is of: u0's
    /// own folder, or one chosen; chosen in a folder of this Mac's only,
    /// where its picker shows.
    fn worktree_location_srow(&self, scoped: bool, cx: &mut Context<Self>) -> SRow {
        let here = self.pages.on == Host::HERE;
        let folder = &self.worktree_folders(self.pages.on)[0];
        let missing_err = (self.edited().worktrees.as_ref())
            .filter(|p| here && !p.exists())
            .map(|p| {
                crate::tr_with(
                    "That folder is not there: %{folder}",
                    &[("folder", &Desk::shown(p))],
                )
            });
        let row = self
            .srow(
                "worktrees",
                crate::tr("Worktree location"),
                crate::tr_with(
                    "New worktrees go in %{folder}. Existing ones stay put.",
                    &[("folder", &Desk::shown(folder))],
                ),
            )
            .disabled(scoped)
            .error(missing_err);
        if !here && self.edited().worktrees.is_none() {
            return row;
        }
        if self.edited().worktrees.is_none() {
            let desk_choose = cx.entity();
            row.button(
                crate::tr("Choose…"),
                ButtonVariant::Tertiary,
                move |_, cx| {
                    desk_choose.update(cx, |_, cx| {
                        Desk::ask_folder(
                            &crate::tr("Make worktrees here"),
                            |d, f| {
                                d.edited_mut().worktrees = Some(f);
                                d.save_edited();
                            },
                            cx,
                        );
                    });
                },
            )
        } else {
            let desk_own = cx.entity();
            let desk_choose = cx.entity();
            let controls = div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    CarbonButton::new("worktrees-own", crate::tr("u0's own"))
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            desk_own.update(cx, |this, cx| {
                                this.edited_mut().worktrees = None;
                                this.save_edited();
                                cx.notify();
                            });
                        }),
                )
                .when(here, |d| {
                    d.child(
                        CarbonButton::new("worktrees-choose", crate::tr("Choose…"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                desk_choose.update(cx, |_, cx| {
                                    Desk::ask_folder(
                                        &crate::tr("Make worktrees here"),
                                        |d, f| {
                                            d.edited_mut().worktrees = Some(f);
                                            d.save_edited();
                                        },
                                        cx,
                                    );
                                });
                            }),
                    )
                });
            row.control(controls)
        }
    }

    /// The banners atop a page with settings a project may hold
    /// otherwise: what keeps them from being changed, and the scope bar.
    pub(super) fn scoped_banners(&self, tab: Tab, faces: &Faces, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .children(self.carbon_settings_banner(tab, cx))
            .child(self.scope_banner(faces, cx))
    }
}
