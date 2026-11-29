//! The session's mode, as Claude lists them: each one's name over what it
//! does, from the composer's chip and from the model picker's foot. One
//! list, whether the agent says its modes as modes or as an option.

use agent_client_protocol::v1::schema::SessionConfigOptionCategory as Category;
use gpui::component::popover::Popover;
use gpui::{Anchor, Context, Window, div, prelude::*, px};
use u0ui::{
    components::kbd::Kbd,
    icons::CarbonIcon,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::composer::{Mode as CarbonMode, ModeList},
};

use super::composer::over_box;
use crate::{
    desk::{Desk, Popup},
    fonts::Faces,
    session::Session,
    theme,
};

/// A mode the session can be put in: its id, name and what it does, and
/// whether it is the one now.
struct Mode {
    id: String,
    name: String,
    about: Option<String>,
    on: bool,
}

/// The session's modes, and the option they are values of when the agent
/// says them as one rather than as modes.
fn modes_of(s: &Session) -> Option<(Option<String>, Vec<Mode>)> {
    if let Some(o) = s
        .options
        .iter()
        .find(|o| o.category == Some(Category::Mode))
        && let Some((select, all)) = super::select_options(&o.kind)
    {
        let modes = all
            .into_iter()
            .map(|m| Mode {
                id: m.value.0.to_string(),
                name: m.name.clone(),
                about: m.description.clone(),
                on: m.value == select.current_value,
            })
            .collect();
        return Some((Some(o.id.0.to_string()), modes));
    }
    let state = s.modes.as_ref()?;
    let modes = state
        .available_modes
        .iter()
        .map(|m| Mode {
            id: m.id.0.to_string(),
            name: m.name.clone(),
            about: m.description.clone(),
            on: m.id == state.current_mode_id,
        })
        .collect();
    Some((None, modes))
}

impl Desk {
    /// The mode chip in the composer's footer (u0ui's `ComposerControl`):
    /// the mode as its agent names it, its Carbon `ModeList` popover over it.
    pub(crate) fn mode_chip(
        &self,
        _faces: &Faces,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> Option<Popover> {
        let name = Self::mode_name(s)?;
        let chip =
            u0ui::t3::composer::ComposerControl::new("chip-mode", name).icon(if s.planning() {
                CarbonIcon::View
            } else {
                CarbonIcon::Locked
            });
        let anchor = if self.is_new_thread_page() {
            Anchor::TopLeft
        } else {
            Anchor::BottomLeft
        };
        Some(over_box(
            self.popover(
                Popup::Mode,
                chip,
                |d, window, cx| d.mode_list_panel(window, cx),
                cx,
            )
            .p_0(),
            anchor,
        ))
    }

    /// The picker's foot: the mode, its Carbon `ModeList` opening upward.
    pub(super) fn mode_button(
        &self,
        _faces: &Faces,
        s: &Session,
        cx: &mut Context<Self>,
    ) -> Option<Popover> {
        let name = Self::mode_name(s)?;
        let button = u0ui::t3::composer::ComposerControl::new("picker-mode", name)
            .icon(if s.planning() {
                CarbonIcon::View
            } else {
                CarbonIcon::Locked
            })
            .active(self.popup == Popup::ModelMode);
        Some(
            self.popover(
                Popup::ModelMode,
                button,
                |d, window, cx| d.mode_list_panel(window, cx),
                cx,
            )
            .p_0()
            .anchor(Anchor::BottomRight),
        )
    }

    /// The session's modes as the agent lists them (`u0ui::u0::composer::ModeList`),
    /// with `"Mode · listed by %{name}"` + `<Kbd>⇧⌘A</Kbd>` header and `⌘1..⌘9`
    /// keycaps (`ComposerMore.dc.html`).
    fn mode_list_panel(&self, _window: &mut Window, cx: &mut Context<Self>) -> gpui::Div {
        let unbegun = self.unbegun();
        let shown = self.session().or(unbegun.as_ref());
        let header = match shown {
            Some(s) => crate::tr_with(
                "Mode · listed by %{name}",
                &[("name", &self.short_name_of(&s.meta.agent))],
            ),
            None => crate::tr("Mode · this thread"),
        };
        let keys = crate::keys::keys_of(cx, "mode");
        let (config, modes) = shown
            .and_then(modes_of)
            .unwrap_or_else(|| (None, Vec::new()));
        let active = modes
            .iter()
            .find(|m| m.on)
            .map(|m| m.id.clone())
            .unwrap_or_default();
        let list_modes: Vec<CarbonMode> = modes
            .into_iter()
            .enumerate()
            .map(|(n, m)| {
                let mut item = CarbonMode::new(m.id, m.name);
                if let Some(about) = m.about {
                    item = item.description(about);
                }
                if n < 9 {
                    item = item.shortcut(format!("⌘ {}", n + 1));
                }
                item
            })
            .collect();
        let desk = cx.entity();
        let mut list =
            ModeList::new("mode-list-pop", list_modes).on_value_change(move |id, window, cx| {
                let cfg = config.clone();
                desk.update(cx, |this, cx| {
                    this.pick_mode(cfg, id.to_string(), cx);
                    this.close_popup(window, cx);
                });
            });
        if !active.is_empty() {
            list = list.value(active);
        }
        div()
            .flex()
            .flex_col()
            .w(px(320.))
            .bg(theme::role(ColorRole::Layer01))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(px(12.))
                    .pt(px(8.))
                    .pb(px(4.))
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(div().type_style(TypeStyle::Label01).child(header))
                    .when(!keys.is_empty(), |d| {
                        d.child(Kbd::new(crate::keys::written(&keys)))
                    }),
            )
            .child(list)
    }

    /// Put the session in the mode `id`: as a value of the option `config`
    /// when the agent says its modes as one.
    fn pick_mode(&mut self, config: Option<String>, id: String, cx: &mut Context<Self>) {
        match config {
            Some(config) => self.set_option(config, id, cx),
            None => self.set_mode(id, cx),
        }
    }

    /// Open the mode's menu (⇧⌘A).
    pub fn open_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page == crate::desk::Page::Thread
            && self.current.is_none()
            && self.unbegun().is_some()
        {
            self.begin_unbegun(window, cx);
        }
        if self.has_writable_composer() && self.session().and_then(Self::mode_name).is_some() {
            self.popup = Popup::Mode;
            cx.notify();
        }
    }

    /// Choose the `n`th of what the open picker or mode menu lists (⌘1 to
    /// ⌘9): false when neither is open.
    pub(crate) fn choose_nth(
        &mut self,
        n: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.has_writable_composer() {
            return false;
        }
        match self.popup {
            Popup::Model => self.pick_nth_model(n, window, cx),
            Popup::Mode | Popup::ModelMode => {
                if let Some((config, modes)) = self.session().and_then(modes_of)
                    && let Some(m) = modes.into_iter().nth(n)
                {
                    self.pick_mode(config, m.id, cx);
                    self.close_popup(window, cx);
                }
            }
            _ => return false,
        }
        true
    }
}
