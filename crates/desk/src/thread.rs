//! The middle: the top bar, the session's thread, and the line you type
//! into, drawn as the design has them.
//!
//! What you said sits in a bubble; what the agent said is prose; each tool
//! call is a row (an icon, its kind as a verb, what it was about, how it
//! went) that opens into a framed box with its diff or its output; a
//! question the agent asks is a card with its choices. Every agent is drawn
//! the same way, from the same ACP updates.

mod cards;
mod composer;
mod dialogs;
pub mod drawer;
mod fold;
mod form;
pub mod kinds;
mod later;
mod lines;
mod modes;
mod permission;
mod picker;
mod split;
mod start;
pub(crate) mod subagent;
mod welcome;

pub use dialogs::ThreadDialogs;
pub use fold::Line;
pub use lines::Find;
pub use picker::Picker;
pub mod output;
pub use split::Split;
mod topbar;
pub use welcome::Onboarding;

use std::{path::Path, sync::Arc};

use agent_client_protocol::v1::schema::{
    Plan, PlanEntryStatus, SessionConfigKind, SessionConfigOptionCategory, SessionConfigSelect,
    SessionConfigSelectOption, SessionConfigSelectOptions, ToolCall, ToolCallContent,
    ToolCallStatus, ToolKind,
};
use gpui::component::{input::Textarea, scroll::ScrollableElement as _};
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, div, prelude::*, px};
use u0ui::{
    components::{
        alert::{Alert, AlertVariant},
        badge::{Badge, BadgeSize},
        button::{Button as CarbonButton, ButtonSize, ButtonVariant},
        checkbox::Checkbox,
        dialog::{Dialog, DialogSize},
        form::FieldSize,
        list_box::ListItem,
        select::Select,
    },
    icons::{CarbonIcon, Icon as CarbonGlyph},
    t3::{
        IdentitySize, ProjectFavicon, Spin,
        composer::{ContextChip, ContextChipKind},
        fmt_elapsed,
        review::{BranchToolbar, BranchToolbarTexts, WorkspaceMode},
        timeline::{
            DividerKind, StageStatus, SubagentBar, SubagentStatus, TimelineDivider, UserMessage,
            UserMessageTexts, WorktreeSetupCard, WorktreeStage, WorktreeState, WorktreeTexts,
            exit_tag,
        },
    },
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::TypeStyled as _,
    u0::panels::image_viewer::{ImageViewer, ImageViewerTexts},
    u0::thread::MessageImage,
};

use crate::{
    desk::Desk,
    fonts::Faces,
    git, markdown,
    session::{Format, Item, Picture, Session, Tool, text_of},
    theme,
    ui::{self, Mark},
    when,
};

/// Shared `u0ui::u0::panels::image_viewer::ImageViewer` builder for both
/// in-thread images (`Desk::zoomed`) and composer attachments (`Desk::view_image`).
pub(crate) fn image_viewer(
    id: impl Into<gpui::ElementId>,
    name: impl Into<SharedString>,
    src: gpui::ImageSource,
    bytes: &[u8],
) -> ImageViewer {
    let mut viewer = ImageViewer::new(id, name).src(src).texts(ImageViewerTexts {
        zoom_out: crate::tr("Zoom out"),
        zoom_in: crate::tr("Zoom in"),
        fit: crate::tr("Fit"),
        ..ImageViewerTexts::default()
    });
    if let Ok(dim) = imagesize::blob_size(bytes)
        && let (Ok(w), Ok(h)) = (u32::try_from(dim.width), u32::try_from(dim.height))
    {
        viewer = viewer.dimensions(w, h);
    }
    viewer
}

/// A picture of the session's as GPUI draws it: decoded once, and known
/// after that by its hash, as GPUI keeps an image of its own.
pub(crate) fn picture(picture: &Arc<Picture>) -> gpui::ImageSource {
    let picture = picture.clone();
    gpui::ImageSource::Custom(Arc::new(move |window, cx| {
        window.use_asset::<Decoded>(&picture, cx)
    }))
}

/// Pictures decoded for drawing.
enum Decoded {}

impl gpui::Asset for Decoded {
    type Source = Arc<Picture>;
    type Output = Result<Arc<gpui::RenderImage>, gpui::ImageCacheError>;

    fn load(
        picture: Self::Source,
        cx: &mut gpui::App,
    ) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        let format = match picture.format {
            Format::Png => gpui::ImageFormat::Png,
            Format::Jpeg => gpui::ImageFormat::Jpeg,
            Format::Gif => gpui::ImageFormat::Gif,
            Format::Webp => gpui::ImageFormat::Webp,
            Format::Svg => gpui::ImageFormat::Svg,
            Format::Bmp => gpui::ImageFormat::Bmp,
            Format::Tiff => gpui::ImageFormat::Tiff,
            Format::Ico => gpui::ImageFormat::Ico,
        };
        async move {
            gpui::Image::from_bytes(format, picture.bytes.clone())
                .to_image_data(renderer)
                .map_err(Into::into)
        }
    }
}

/// The parts of a tool call's row.
struct Row {
    /// u0's word for what the call does, set before what it knows of it;
    /// none where the row is the agent's own title.
    verb: Option<&'static str>,
    object: String,
    kind: Object,
}

/// How what a row is about is set.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Object {
    /// A path or a pattern, in mono.
    Mono,
    /// A command: its program in one colour, the rest in another.
    Command,
    /// An address, as a link.
    Link,
    /// Words.
    Plain,
}

/// The key a call is opened under: its id, so that what is opened is
/// that call alone, wherever the thread's items move it.
fn tool_key(session: u64, tool: &Tool) -> String {
    format!("{session}-call-{}", tool.call.tool_call_id)
}

/// What of a call's input its `title` names: the title itself when it is
/// one of the strings the call was given (a command, a pattern, an
/// address), or what follows the one word the agent put before such a
/// string (`Fetch <url>`). `None` when the title is the agent's own words
/// about the call, which are then shown as they are.
fn given(title: &str, input: Option<&serde_json::Value>) -> Option<String> {
    use serde_json::Value;
    let clean = |s: &str| s.trim().trim_matches('`').trim().to_owned();
    let mut inputs = Vec::new();
    if let Some(Value::Object(fields)) = input {
        for v in fields.values() {
            match v {
                Value::String(s) => inputs.push(clean(s)),
                // A command as its words, or the script a shell was given.
                Value::Array(w) => {
                    let w: Vec<&str> = w.iter().filter_map(Value::as_str).collect();
                    inputs.push(clean(&w.join(" ")));
                    inputs.extend(w.last().map(|l| clean(l)));
                }
                _ => {}
            }
        }
    }
    let is = |s: &str| !s.is_empty() && inputs.iter().any(|i| i == s);
    let t = clean(title);
    if is(&t) {
        return Some(t);
    }
    let rest = clean(t.split_once(' ')?.1);
    is(&rest).then_some(rest)
}

/// Whether text a call returned is the agent's Markdown: what it marks so
/// (a resource of `text/markdown`), or what a call returned that is not a
/// file's text, a command's output or a listing of files and lines (a
/// search's whose lines begin with a path). Those are drawn as printed,
/// so that the code in them is not read as Markdown.
fn is_markdown(
    call: &agent_client_protocol::v1::schema::ToolCall,
    block: &agent_client_protocol::v1::schema::ContentBlock,
    text: &str,
) -> bool {
    use agent_client_protocol::v1::schema::{ContentBlock, EmbeddedResourceResource};
    if let ContentBlock::Resource(r) = block
        && let EmbeddedResourceResource::TextResourceContents(t) = &r.resource
        && let Some(mime) = &t.mime_type
    {
        return mime == "text/markdown";
    }
    let listing = || {
        text.lines()
            .filter_map(|l| l.split_whitespace().next())
            .any(crate::markdown::path_like)
    };
    match call.kind {
        ToolKind::Read | ToolKind::Edit | ToolKind::Delete | ToolKind::Move | ToolKind::Execute => {
            false
        }
        ToolKind::Search => call.locations.is_empty() && !listing(),
        _ => true,
    }
}

/// A path shown relative to the session's folder when it is inside it.
fn rel(path: &Path, folder: &Path) -> String {
    path.strip_prefix(folder)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// An address without its scheme, shortened in the middle when long.
fn short_url(url: &str) -> String {
    let u = url
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    if u.chars().count() <= 60 {
        return u.to_owned();
    }
    let parts: Vec<&str> = u.split('/').collect();
    if parts.len() > 3 {
        format!("{}/{}/…/{}", parts[0], parts[1], parts[parts.len() - 1])
    } else {
        ui::fit(u, 60)
    }
}

fn row_of(tool: &Tool, folder: &Path) -> Row {
    let call = &tool.call;
    let path = call
        .content
        .iter()
        .find_map(|c| match c {
            ToolCallContent::Diff(d) => Some(d.path.clone()),
            _ => None,
        })
        .or_else(|| call.locations.first().map(|l| l.path.clone()))
        .map(|p| rel(&p, folder));
    let input = given(&call.title, call.raw_input.as_ref());
    let created = call
        .content
        .iter()
        .any(|c| matches!(c, ToolCallContent::Diff(d) if d.old_text.is_none()));
    let running = matches!(
        call.status,
        ToolCallStatus::Pending | ToolCallStatus::InProgress
    );
    // Its status sets the tense: going on, or done (or failed, said at
    // the end of the row).
    let tense = |doing: &'static str, done: &'static str| if running { doing } else { done };
    // A change to the files is said in the past only once it is made: until
    // then it waits for you, or is being made.
    let changed = |wants: &'static str, doing: &'static str, done: &'static str| match call.status {
        ToolCallStatus::Pending => wants,
        ToolCallStatus::InProgress => doing,
        _ => done,
    };
    // u0's word goes before only what it knows of the call (a path, a
    // command it was given); else the agent's title is the row, as it
    // wrote it, never under a word of u0's.
    let (verb, object, kind) = match (call.kind, path, input) {
        (ToolKind::Read, Some(p), _) => (Some(tense("Reading", "Read")), p, Object::Mono),
        (ToolKind::Edit, Some(p), _) if created => (
            Some(changed("Wants to create", "Creating", "Created")),
            p,
            Object::Mono,
        ),
        (ToolKind::Edit, Some(p), _) => (
            Some(changed("Wants to edit", "Editing", "Edited")),
            p,
            Object::Mono,
        ),
        (ToolKind::Delete, Some(p), _) => (
            Some(changed("Wants to delete", "Deleting", "Deleted")),
            p,
            Object::Mono,
        ),
        (ToolKind::Move, _, Some(i)) => (Some(tense("Moving", "Moved")), i, Object::Mono),
        (ToolKind::Search, _, Some(i)) => (Some(tense("Searching", "Searched")), i, Object::Mono),
        (ToolKind::Execute, _, Some(i)) => (Some(tense("Running", "Ran")), i, Object::Command),
        (ToolKind::Fetch, _, Some(i)) => (
            Some(tense("Fetching", "Fetched")),
            short_url(&i),
            Object::Link,
        ),
        // A call to think with a task given is a subagent sent off with it.
        (ToolKind::Think, _, _) if !call.content.is_empty() => (
            Some(tense("Running a subagent", "Ran a subagent")),
            call.title.clone(),
            Object::Plain,
        ),
        _ => (None, call.title.trim().to_owned(), Object::Plain),
    };
    Row { verb, object, kind }
}

/// Whether a command runs over more than one line (a script given to
/// `python3 -c`, a heredoc): its row shows the first.
fn several_lines(command: &str) -> bool {
    command.trim().lines().skip(1).any(|l| !l.trim().is_empty())
}

/// What a command's row says of it, when it runs over several lines: its
/// command, or the agent's title for it, as the row shows it (`row_of`).
/// The row shows its first line, and opens to the whole of it.
fn whole_command(call: &agent_client_protocol::v1::schema::ToolCall) -> Option<String> {
    let said =
        given(&call.title, call.raw_input.as_ref()).unwrap_or_else(|| call.title.trim().to_owned());
    (call.kind == ToolKind::Execute && several_lines(&said)).then_some(said)
}

/// A command's first line, with "…" after it when more follow, so that
/// its row stays one line.
fn first_line(command: &str) -> String {
    let first = command.trim().lines().next().unwrap_or_default().trim_end();
    if several_lines(command) {
        format!("{first} …")
    } else {
        first.to_owned()
    }
}

/// A command as the design colours it: the program, then its arguments.
pub fn command(faces: &Faces, text: &str, size: f32) -> Div {
    let (program, rest) = text.split_once(' ').unwrap_or((text, ""));
    div()
        .flex()
        .min_w(px(0.))
        .overflow_hidden()
        .whitespace_nowrap()
        .font_family(faces.mono.clone())
        .text_size(px(size))
        .child(
            div()
                .flex_none()
                .text_color(theme::code_program())
                .child(program.to_owned()),
        )
        .when(!rest.is_empty(), |d| {
            d.child(
                div()
                    .min_w(px(0.))
                    .truncate()
                    .text_color(theme::code_argument())
                    .child(format!(" {rest}")),
            )
        })
}

fn meta(faces: &Faces, text: impl Into<SharedString>) -> Div {
    ui::text(faces, text)
        .text_size(px(crate::style::CAPTION))
        .line_height(px(18.))
        .text_color(theme::faint())
}

fn tool_kind_icon(kind: ToolKind) -> CarbonIcon {
    match kind {
        ToolKind::Read => CarbonIcon::Document,
        ToolKind::Edit => CarbonIcon::Edit,
        ToolKind::Delete => CarbonIcon::TrashCan,
        ToolKind::Move => CarbonIcon::ArrowRight,
        ToolKind::Search => CarbonIcon::Search,
        ToolKind::Execute => CarbonIcon::Terminal,
        ToolKind::Fetch => CarbonIcon::Earth,
        ToolKind::Think => CarbonIcon::Idea,
        ToolKind::SwitchMode => CarbonIcon::List,
        _ => CarbonIcon::Plug,
    }
}

fn command_exit_code(call: &ToolCall) -> Option<i32> {
    if let Some(code) = call
        .raw_output
        .as_ref()
        .and_then(|v| {
            v.get("exit_code")
                .or_else(|| v.get("exitCode"))
                .and_then(serde_json::Value::as_i64)
        })
        .or_else(|| {
            call.meta
                .as_ref()
                .and_then(|m| m.get("terminal_exit"))
                .and_then(|t| t.get("exit_code"))
                .and_then(serde_json::Value::as_i64)
        })
        && let Ok(code) = i32::try_from(code)
    {
        return Some(code);
    }
    match call.status {
        ToolCallStatus::Completed => Some(0),
        ToolCallStatus::Failed => Some(1),
        _ => None,
    }
}

/// A well of mono text, for output: on the well's ground, as Claude sets
/// a call's IN and OUT.
pub fn well(faces: &Faces) -> Div {
    div()
        .px(px(12.))
        .py(px(8.))
        .bg(theme::well())
        .font_family(faces.mono.clone())
        .text_size(px(crate::style::LABEL))
        .line_height(px(19.))
        .text_color(theme::text2())
}

/// A plan's steps as the checklist draws them.
pub fn plan_steps(plan: &Plan) -> Vec<(kinds::Status, String)> {
    plan.entries
        .iter()
        .map(|e| {
            let status = match e.status {
                PlanEntryStatus::Completed => kinds::Status::Done,
                PlanEntryStatus::InProgress => kinds::Status::Doing,
                _ => kinds::Status::Todo,
            };
            (status, e.content.clone())
        })
        .collect()
}

/// A menu's choices: `(id, name, current)` each.
type Choices = Vec<(String, String, bool)>;

pub(crate) fn select_options(
    kind: &SessionConfigKind,
) -> Option<(&SessionConfigSelect, Vec<&SessionConfigSelectOption>)> {
    let SessionConfigKind::Select(select) = kind else {
        return None;
    };
    let all = match &select.options {
        SessionConfigSelectOptions::Ungrouped(o) => o.iter().collect(),
        SessionConfigSelectOptions::Grouped(g) => g.iter().flat_map(|g| g.options.iter()).collect(),
        _ => return None,
    };
    Some((select, all))
}

pub(crate) fn select_choices(kind: &SessionConfigKind) -> Option<(String, Choices)> {
    let (select, all) = select_options(kind)?;
    let current = all
        .iter()
        .find(|o| o.value == select.current_value)
        .map_or_else(|| select.current_value.0.to_string(), |o| o.name.clone());
    let choices = all
        .into_iter()
        .map(|o| {
            (
                o.value.0.to_string(),
                o.name.clone(),
                o.value == select.current_value,
            )
        })
        .collect();
    Some((current, choices))
}

impl Desk {
    /// An agent's name as the desk shows it.
    pub(crate) fn name_of(&self, id: &str) -> String {
        self.entry(id).map_or(id, |e| e.name.as_str()).to_owned()
    }

    /// The short provider name shown in thread headers, composer placeholders,
    /// mode menus, and the model picker ("Claude", "Codex", "Gemini",
    /// "Antigravity"), leaving the full registry name ("Claude Code") for
    /// system error/sign-in banners.
    pub(crate) fn short_name_of(&self, id: &str) -> String {
        let (base, account) = crate::registry::instance(id);
        let full = self.name_of(id);
        if account.is_some() {
            return full
                .replace("Claude Code", "Claude")
                .replace("Google Antigravity", "Antigravity")
                .replace("Gemini CLI", "Gemini");
        }
        match base {
            "claude-acp" => "Claude".to_owned(),
            "codex-acp" => "Codex".to_owned(),
            "antigravity-acp" => "Antigravity".to_owned(),
            "gemini" => "Gemini".to_owned(),
            "opencode" => "OpenCode".to_owned(),
            _ => full
                .strip_suffix(" Code")
                .or_else(|| full.strip_suffix(" CLI"))
                .unwrap_or(&full)
                .to_owned(),
        }
    }

    /// The mark of the agent `id`: its logo where the home holds one (an
    /// account of an agent shows its agent's), else `u0ui`'s Simple Icons or
    /// provider mark where known, else its initial.
    pub(crate) fn mark_of(&self, id: &str) -> Mark {
        let agent = crate::registry::instance(id).0;
        if self.registry.logos.contains(agent) {
            return Mark::Logo(agent.to_owned().into());
        }
        let name = self.name_of(id);
        if let Some(mark) = ui::provider_mark(agent, &name) {
            return Mark::Provider(mark);
        }
        Mark::Letter(
            name.chars()
                .find(|c| c.is_alphanumeric())
                .map_or('?', |c| c.to_ascii_uppercase()),
        )
    }

    /// The name of the value chosen for the session's option in `category`.
    pub(crate) fn option_name(
        s: &Session,
        category: &SessionConfigOptionCategory,
    ) -> Option<String> {
        s.options
            .iter()
            .find(|o| o.category.as_ref() == Some(category))
            .and_then(|o| select_choices(&o.kind))
            .map(|(current, _)| current)
    }

    /// The session's mode, by name, from its options or its modes.
    pub(crate) fn mode_name(s: &Session) -> Option<String> {
        Self::option_name(s, &SessionConfigOptionCategory::Mode).or_else(|| {
            let m = s.modes.as_ref()?;
            m.available_modes
                .iter()
                .find(|x| x.id == m.current_mode_id)
                .map(|x| x.name.clone())
        })
    }

    /// Whether the middle pane is currently rendering the top-down New Thread
    /// start page (empty draft or unbegun start state with at least one project).
    pub(super) fn is_new_thread_page(&self) -> bool {
        if !self.lines.is_empty() {
            return false;
        }
        if self.projects().is_empty() && self.current.is_none() {
            return false;
        }
        self.session()
            .is_none_or(|s| s.is_draft() && s.items.is_empty())
    }

    pub(crate) fn thread(
        &self,
        faces: &Faces,
        column: f32,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if !self.is_new_thread_page() {
            if self.projects().is_empty() && self.current.is_none() {
                return self.no_projects_view(faces, window, cx);
            }
            return self.thread_list(column, cx).into_any_element();
        }
        self.new_thread_page(faces, column, window, cx)
    }

    /// Top-down `NewThread.dc.html` page: optional prompt-link info alert,
    /// project monogram + 28px light hero heading, 32px `.nt-where` run-on
    /// toolbar + background checkbox, undocked composer, and `"Pick up where
    /// you left off"` `ContinueRow`s.
    fn new_thread_page(
        &self,
        faces: &Faces,
        column: f32,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        use crate::desk::Place;
        use crate::hub::Host;
        use crate::session::Begin;
        use crate::settings::Icon as ProjectIcon;

        let unbegun = self.unbegun();
        let active = self.session().or(unbegun.as_ref());
        let project = active
            .map(Place::project_of)
            .or_else(|| self.chosen_project());
        let project_name = project.as_ref().map_or_else(
            || crate::tr("Scratch").to_string(),
            |p| self.project_name(p),
        );

        let prompt_link_alert = self.composer.draft.from_link.then(|| {
            let body = if let Some(s) = active
                && let Some(mode) = Self::mode_name(s)
            {
                crate::tr_with(
                    "This draft starts in %{agent}’s %{mode} mode, and nothing runs until you send it.",
                    &[
                        ("agent", &self.short_name_of(&s.meta.agent)),
                        ("mode", &mode),
                    ],
                )
            } else {
                crate::tr("Review it before sending — nothing runs until you send it.")
            };
            let desk = cx.entity();
            Alert::new("nt-prompt-link")
                .variant(AlertVariant::Info)
                .full_width(true)
                .title(crate::tr("Opened from a prompt link"))
                .words(body)
                .on_close(move |_, cx| {
                    desk.update(cx, |this, cx| {
                        this.composer.draft.from_link = false;
                        cx.notify();
                    });
                })
        });

        let mut favicon = ProjectFavicon::new(project_name.clone()).size(IdentitySize::Sm);
        if let Some(p) = &project
            && let Some(ProjectIcon::Picture(path)) = self.icon_of(p)
        {
            favicon = favicon.src(path);
        }
        let hero = div()
            .flex()
            .items_center()
            .gap(px(12.))
            .mt(px(8.))
            .child(favicon)
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .font_family(faces.ui.clone())
                    .text_size(px(28.))
                    .line_height(px(36.))
                    .font_weight(FontWeight::LIGHT)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(crate::tr_with(
                        "What’s next for %{project}?",
                        &[("project", &project_name)],
                    )),
            );

        // `.nt-where`: Project Select + BranchToolbar + helper/checkbox row.
        let projects = self.projects();
        let mut select_items: Vec<ListItem> = projects
            .iter()
            .enumerate()
            .map(|(i, p)| ListItem::labeled(i.to_string(), self.project_on(p)))
            .collect();
        select_items.push(ListItem::labeled(
            "__scratch__",
            crate::tr("No project (scratch)"),
        ));
        if active.is_none_or(|s| s.host == Host::HERE) {
            select_items.push(ListItem::labeled(
                "__choose__",
                crate::tr("Choose a folder…"),
            ));
        }
        let current_project_val: Option<SharedString> = project.as_ref().map(|p| {
            if self.is_scratch(p) {
                "__scratch__".into()
            } else if let Some(idx) = projects.iter().position(|x| x == p) {
                idx.to_string().into()
            } else {
                "__scratch__".into()
            }
        });
        let projects_for_cb = projects.clone();
        let desk_proj = cx.entity();
        let project_select = div()
            .relative()
            .flex_none()
            .w(px(184.))
            .child(
                Select::new("nt-project")
                    .size(FieldSize::Md)
                    .layer(LayerLevel::One)
                    .items(select_items)
                    .value(current_project_val)
                    .placeholder(crate::tr("No project (scratch)"))
                    .on_value_change(move |val, window, cx| {
                        let Some(val) = val else { return };
                        if val.as_ref() == "__scratch__" {
                            desk_proj.update(cx, |this, cx| this.new_scratch(window, cx));
                            return;
                        }
                        if val.as_ref() == "__choose__" {
                            desk_proj.update(cx, |this, cx| {
                                if this.current.is_some() {
                                    this.choose_folder(cx);
                                } else {
                                    Self::add_project(window, cx);
                                }
                            });
                            return;
                        }
                        if let Ok(idx) = val.parse::<usize>()
                            && let Some(p) = projects_for_cb.get(idx).cloned()
                        {
                            desk_proj.update(cx, |this, cx| {
                                if let Some(key) = this.draft_in(&p) {
                                    this.show(key, window, cx);
                                } else if let Some(key) = this.current {
                                    this.work_in(key, &p, cx);
                                } else {
                                    this.new_in(p, window, cx);
                                }
                            });
                        }
                    }),
            )
            .child(
                div()
                    .absolute()
                    .right_0()
                    .top(px(8.))
                    .bottom(px(8.))
                    .w(px(1.))
                    .bg(theme::role(ColorRole::BorderSubtle01)),
            );

        let cur_host = active.map_or(Host::HERE, |s| s.host);
        let machine_label = |h: Host, name: &str| -> SharedString {
            if h == Host::HERE {
                crate::tr("This Mac")
            } else {
                SharedString::from(name.to_owned())
            }
        };
        let envs: Vec<SharedString> = self
            .machines
            .iter()
            .map(|m| machine_label(m.host, &m.name))
            .collect();
        let cur_env = self
            .machine(cur_host)
            .map_or_else(|| crate::tr("This Mac"), |m| machine_label(m.host, &m.name));

        let has_git = active.is_some_and(|s| s.git_dir().is_some());
        let wants_wt = active.is_some_and(|s| s.wants_worktree) && has_git;
        let ws_mode = if wants_wt {
            WorkspaceMode::Worktree
        } else {
            WorkspaceMode::Local
        };
        let base_shown = active.map_or_else(
            || "main".into(),
            |s| match &s.begin {
                Some(Begin::Branch(b)) => b.clone(),
                Some(Begin::Pr(n, title)) => format!("#{n} {title}"),
                None => s.branch.clone().unwrap_or_else(|| "HEAD".into()),
            },
        );
        let branch_label = if has_git {
            crate::tr_with("from %{branch}", &[("branch", &base_shown)])
        } else {
            crate::tr("Not a git repo")
        };

        let mut branches: Vec<SharedString> = active
            .map(|s| s.git.branches.iter().map(SharedString::from).collect())
            .unwrap_or_default();
        let prs: Vec<(u64, String)> = active
            .and_then(|s| self.prs.get(&Place::project_of(s)))
            .cloned()
            .unwrap_or_default();
        for (n, title) in &prs {
            branches.push(SharedString::from(format!("#{n} {}", ui::fit(title, 34))));
        }

        let desk_env = cx.entity();
        let desk_mode = cx.entity();
        let desk_branch = cx.entity();
        let desk_add_machine = cx.entity();
        let active_key = active.map(|s| s.key).filter(|&k| k != 0);
        let branch_bar = BranchToolbar::new("nt-where-bar")
            .environments(envs)
            .environment(cur_env)
            .mode(ws_mode)
            .branch(branch_label)
            .branches(branches)
            .texts(BranchToolbarTexts {
                run_on: crate::tr("Run on"),
                this_computer: crate::tr("This Mac"),
                add_machine: crate::tr("Add to another machine"),
                workspace: crate::tr("Workspace"),
                local: crate::tr("Local"),
                worktree: crate::tr("New worktree"),
                main: SharedString::from(base_shown.clone()),
            })
            .on_environment(move |chosen, window, cx| {
                desk_env.update(cx, |this, cx| {
                    let target = this.machines.iter().find(|m| {
                        let label = if m.host == Host::HERE {
                            crate::tr("This Mac")
                        } else {
                            SharedString::from(m.name.clone())
                        };
                        label == chosen
                    });
                    let Some(host) = target.map(|m| m.host) else {
                        return;
                    };
                    if host == cur_host {
                        return;
                    }
                    if let Some(p) = this
                        .projects()
                        .into_iter()
                        .find(|p| p.host == host && !this.is_scratch(p))
                    {
                        this.new_in(p, window, cx);
                    } else {
                        this.new_scratch_on(host, window, cx);
                    }
                });
            })
            .on_mode_change(move |mode, _, cx| {
                desk_mode.update(cx, |this, cx| {
                    let on = mode == WorkspaceMode::Worktree;
                    if this.current.is_some() {
                        this.set_worktree(on, cx);
                    } else {
                        this.settings.worktree = on;
                        this.save_settings();
                        cx.notify();
                    }
                });
            })
            .on_branch(move |picked, _, cx| {
                let prs = prs.clone();
                desk_branch.update(cx, |this, cx| {
                    let Some(key) = active_key.or(this.current) else {
                        return;
                    };
                    let Some(s) = this.sessions.at_mut(key) else {
                        return;
                    };
                    if let Some((num, title)) = prs
                        .iter()
                        .find(|(n, t)| format!("#{n} {}", ui::fit(t, 34)) == picked.as_ref())
                    {
                        s.begin = Some(Begin::Pr(*num, title.clone()));
                    } else {
                        s.begin = Some(Begin::Branch(picked.to_string()));
                    }
                    if !s.wants_worktree && s.git_dir().is_some() {
                        s.wants_worktree = true;
                    }
                    cx.notify();
                });
            })
            .on_add_machine(move |window, cx| {
                desk_add_machine.update(cx, |this, cx| {
                    this.open_tab(crate::pages::Tab::Devices, window, cx);
                });
            });

        let helper_text: Option<SharedString> =
            if wants_wt && !self.composer.draft.also_run.is_empty() {
                let total = self.composer.draft.also_run.len() + 1;
                Some(crate::tr_with(
                    "%{n} worktrees from %{branch}, one per agent",
                    &[("n", &total), ("branch", &base_shown)],
                ))
            } else if wants_wt {
                Some(crate::tr_with(
                    "New worktree from %{branch}",
                    &[("branch", &base_shown)],
                ))
            } else {
                active.and_then(|s| s.branch.as_deref()).map(|branch| {
                    crate::tr_with("Local checkout on %{branch}", &[("branch", &branch)])
                })
            };

        let desk_bg = cx.entity();
        let where_block = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(
                div()
                    .flex()
                    .items_stretch()
                    .w_full()
                    .min_h(px(32.))
                    .child(project_select)
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .min_h(px(32.))
                            .flex()
                            .items_center()
                            .bg(theme::role(ColorRole::Field01))
                            .border_b_1()
                            .border_color(theme::role(ColorRole::BorderStrong01))
                            .child(branch_bar),
                    ),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .min_h(px(20.))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .children(helper_text),
                    )
                    .child(
                        div().flex_none().child(
                            Checkbox::new("nt-start-bg")
                                .inline(true)
                                .label(crate::tr("Start in the background"))
                                .checked(self.composer.draft.in_background)
                                .on_checked_change(move |on, _, cx| {
                                    desk_bg.update(cx, |this, cx| {
                                        this.composer.draft.in_background = on;
                                        cx.notify();
                                    });
                                }),
                        ),
                    ),
            );

        let col_width = column.min(720.);
        let mut col = div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(720.))
            .pt(px(32.))
            .px(px(24.))
            .pb(px(16.))
            .gap(px(16.))
            .children(prompt_link_alert)
            .child(hero)
            .child(where_block);

        if active.is_some() {
            col = col.child(
                div()
                    .mt(px(8.))
                    .w_full()
                    .child(self.composer_inner(faces, col_width, false, window, cx)),
            );
        }

        col = col.child(div().mt(px(16.)).child(self.start(cx)));

        div()
            .id("thread")
            .flex()
            .flex_col()
            .items_center()
            .flex_1()
            .min_h(px(0.))
            .overflow_y_scrollbar()
            .child(col)
            .into_any_element()
    }

    /// What goes over the first turn: the thread it branched off, its new
    /// worktree being set up (`WorktreeSetupCard`), and the agent it was
    /// handed off from (`TimelineDivider`).
    fn turn_header(&self, faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let name = self.short_name_of(&s.meta.agent);
        let origin = self.origin_of(s).and_then(|k| self.sessions.at(k));
        let handoff = s.handoff_agent().map(|from| {
            let from_name = self.short_name_of(from);
            let mut divider = TimelineDivider::new(
                DividerKind::Handoff,
                crate::tr_with(
                    "Handed off from %{from} to %{to} · context carried over",
                    &[("from", &from_name), ("to", &name)],
                ),
            );
            if let Some(t) = s.time_of(0) {
                divider = divider.time(when::clock(t, self.settings.twelve));
            }
            div().mt(px(8.)).child(divider)
        });
        let setup = (!s.setup.is_empty()).then(|| {
            let key = s.key;
            let waiting = !s.holding.is_empty();
            let wt_state = if waiting {
                WorktreeState::Running
            } else {
                WorktreeState::Ready
            };
            let stages: Vec<WorktreeStage> = s
                .setup
                .iter()
                .map(|step| {
                    WorktreeStage::new(
                        step.clone(),
                        if waiting {
                            StageStatus::Running
                        } else {
                            StageStatus::Done
                        },
                    )
                })
                .collect();
            let elapsed = s.since.map_or(0, |t| t.elapsed().as_secs());
            let branch = s.branch.as_deref().unwrap_or_default().to_owned();
            let path = s.meta.folder.display().to_string();
            let desk_cancel = cx.entity();
            let desk_term = cx.entity();
            let mut card = WorktreeSetupCard::new(
                SharedString::from(format!("wt-setup-{key}")),
                wt_state,
                branch,
                path,
            )
            .stages(stages)
            .elapsed(elapsed)
            .texts(WorktreeTexts {
                head: std::rc::Rc::new(|st| {
                    crate::tr(match st {
                        WorktreeState::Running => "Setting up worktree…",
                        WorktreeState::Ready => "Worktree ready",
                        WorktreeState::ScriptFailed => "Worktree ready, setup script failed",
                        WorktreeState::Failed => "Worktree setup failed",
                        WorktreeState::Cancelled => "Worktree setup cancelled",
                    })
                }),
                branch: crate::tr("Branch"),
                path: crate::tr("Path"),
                cancel: crate::tr("Cancel"),
                open_terminal: crate::tr("Open terminal"),
                work_locally: crate::tr("Work locally"),
            })
            .on_open_terminal(move |_, cx| {
                desk_term.update(cx, |this, cx| {
                    this.drawer.open = true;
                    cx.notify();
                });
            });
            if waiting {
                card = card.on_cancel(move |_, cx| {
                    desk_cancel.update(cx, |this, cx| this.cancel_setup(key, cx));
                });
            }
            div().mt(px(8.)).child(card)
        });
        div()
            .flex()
            .flex_col()
            .mb(px(12.))
            .children(origin.map(|o| {
                div().flex().items_center().gap(px(8.)).child({
                    let (back, here) = (o.key, s.key);
                    div()
                        .id("from")
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .cursor_pointer()
                        .child(ui::icon("branch", 12.).text_color(theme::faint()))
                        .child(
                            ui::one_line(meta(
                                faces,
                                crate::tr_with("from “%{title}”", &[("title", &o.meta.title)]),
                            ))
                            .max_w(px(320.))
                            .hover(|st| st.text_color(theme::text2())),
                        )
                        .on_click(
                            cx.listener(move |this, _, window, cx| this.show(back, window, cx)),
                        )
                        .child(
                            ui::button("bring-back", crate::tr("Bring it back"), ui::Weight::Quiet)
                                .tooltip(crate::tr("Name this branch in what you write there"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.bring_back(here, window, cx);
                                })),
                        )
                })
            }))
            .children(setup)
            .children(handoff)
    }

    fn item(
        &self,
        faces: &Faces,
        s: &Session,
        i: usize,
        item: &Item,
        window: Option<&mut gpui::Window>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let key = format!("{}-{i}", s.key);
        match item {
            Item::You(text) => {
                let idle = matches!(
                    s.state,
                    crate::session::State::Idle | crate::session::State::Closed
                );
                let first = s.items.iter().position(|x| matches!(x, Item::You(_))) == Some(i);
                let branch = idle && s.fork_point(i).is_some() && self.can_fork(s);
                let back = idle && s.meta.id.is_some() && (branch || first);
                let at = s.key;
                let copy = text.clone();
                let mut contexts = Vec::new();
                let mut k = i + 1;
                while let Some(next) = s.items.get(k) {
                    match next {
                        Item::File { name, uri } => {
                            let kind = if name.to_lowercase().ends_with(".pdf") {
                                ContextChipKind::DocPdf
                            } else {
                                ContextChipKind::File
                            };
                            let link = uri.clone();
                            let desk = cx.entity();
                            contexts.push(
                                ContextChip::new(
                                    SharedString::from(format!("{key}-ctx-{k}")),
                                    kind,
                                    name.clone(),
                                )
                                .on_click(move |_, cx| {
                                    desk.update(cx, |this, cx| this.follow_link(&link, cx));
                                }),
                            );
                        }
                        Item::Image { yours: true, .. } => {}
                        _ => break,
                    }
                    k += 1;
                }
                let long = text.lines().count() > 4 || text.len() > 400;
                let mut msg =
                    UserMessage::new(SharedString::from(format!("{key}-you")), text.clone())
                        .author(crate::tr("You"))
                        .contexts(contexts)
                        .folded(long)
                        .texts(UserMessageTexts {
                            show_more: crate::tr("Show more"),
                            show_less: crate::tr("Show less"),
                            copy: crate::tr("Copy"),
                            edit: crate::tr("Edit and resend"),
                        })
                        .on_copy(move |_, cx| {
                            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                        });
                if let Some(t) = s.time_of(i) {
                    msg = msg.time(when::said_at(
                        t,
                        std::time::SystemTime::now(),
                        self.settings.twelve,
                    ));
                }
                if back {
                    let desk = cx.entity();
                    msg = msg.on_edit(move |window, cx| {
                        desk.update(cx, |this, cx| this.rewind(at, i, false, window, cx));
                    });
                }
                msg.into_any_element()
            }
            Item::Agent(text) => {
                let streaming = self.settings.paragraphs
                    && i + 1 == s.items.len()
                    && matches!(s.state, crate::session::State::Working);
                let streamed = |t: &str| -> String {
                    if streaming {
                        t[..t.rfind("\n\n").unwrap_or(0)].to_owned()
                    } else {
                        t.to_owned()
                    }
                };
                let find_query = if self.find.open {
                    let q = self.find.input.read(cx).value().trim().to_string();
                    (!q.is_empty()).then_some(q)
                } else {
                    None
                };
                let active_hit = find_query.is_some()
                    && self
                        .find_hits(cx)
                        .get(self.find.at)
                        .is_some_and(|&hit_ix| hit_ix == i);
                let group = SharedString::from(format!("{key}-said"));
                let idle = matches!(
                    s.state,
                    crate::session::State::Idle | crate::session::State::Closed
                );
                let after = idle && s.through(i).is_some() && self.can_fork(s);
                let at = s.key;
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .group(group.clone())
                    .child(markdown::render_highlighted(
                        faces,
                        &key,
                        &streamed(text),
                        find_query.as_deref(),
                        active_hit,
                        window,
                        cx,
                    ))
                    .child(
                        div()
                            .flex()
                            .invisible()
                            .group_hover(group, Styled::visible)
                            .child(
                                CarbonButton::new(
                                    SharedString::from(format!("{key}-choose")),
                                    crate::tr("Choose words from it"),
                                )
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::List)
                                .icon_only(true)
                                .on_click(cx.listener(
                                    move |this, _, window, cx| {
                                        this.read_from(at, i, window, cx);
                                    },
                                )),
                            )
                            .when(after && s.beside.is_none(), |d| {
                                d.child(
                                    CarbonButton::new(
                                        SharedString::from(format!("{key}-beside")),
                                        crate::tr("Ask a side question of it"),
                                    )
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Idea)
                                    .icon_only(true)
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            this.ask_beside(at, cx);
                                        },
                                    )),
                                )
                            }),
                    )
                    .into_any_element()
            }
            Item::Asked(asked) => self.asked(faces, s, &key, asked, cx).into_any_element(),
            Item::Elicited(e) => match &e.answered {
                Some(said) => div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .min_h(px(32.))
                    .child(
                        CarbonGlyph::carbon(CarbonIcon::User)
                            .size_length(px(16.))
                            .color(theme::role(ColorRole::IconSecondary)),
                    )
                    .child(
                        div()
                            .type_style(TypeStyle::BodyCompact01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(format!("{} · {said}", e.message)),
                    )
                    .into_any_element(),
                None => self.inline_elicit_card(faces, s, e, window, cx),
            },
            Item::Plan(plan) => self.plan_card(s, i, plan, cx).into_any_element(),
            Item::Image { image, yours } => {
                let (width, height) = imagesize::blob_size(&image.bytes)
                    .map_or(if *yours { (240., 180.) } else { (320., 240.) }, |dim| {
                        (dim.width as f32, dim.height as f32)
                    });
                let (width, height) = if *yours {
                    let scale = (240. / width).min(180. / height).min(1.);
                    (width * scale, height * scale)
                } else {
                    (width, height)
                };
                let at = (s.key, i);
                let desk = cx.entity();
                div()
                    .flex()
                    .when(*yours, Styled::justify_end)
                    .child(
                        MessageImage::new(SharedString::from(format!("{key}-image")), "")
                            .src(picture(image))
                            .dimensions(width, height)
                            .on_open(move |_, cx| {
                                desk.update(cx, |this, cx| {
                                    this.zoom = Some(at);
                                    cx.notify();
                                });
                            }),
                    )
                    .into_any_element()
            }
            Item::File { name, uri } => {
                let kind = if name.to_lowercase().ends_with(".pdf") {
                    ContextChipKind::DocPdf
                } else {
                    ContextChipKind::File
                };
                let uri = uri.clone();
                let desk = cx.entity();
                div()
                    .flex()
                    .justify_end()
                    .child(
                        ContextChip::new(
                            SharedString::from(format!("{key}-file")),
                            kind,
                            name.clone(),
                        )
                        .on_click(move |_, cx| {
                            desk.update(cx, |this, cx| this.follow_link(&uri, cx));
                        }),
                    )
                    .into_any_element()
            }
            Item::Told(text) => subagent::told(&key, text),
            Item::Note {
                text,
                trouble: true,
            } => self.trouble_note(s, i, text, cx).into_any_element(),
            Item::Note { text, .. } => ui::text(faces, text.clone())
                .text_size(px(crate::style::LABEL))
                .line_height(px(20.))
                .text_color(theme::muted())
                .into_any_element(),
            Item::Compacted {
                before,
                after,
                summary,
            } => {
                let fmt_tok = |n: u64| {
                    if n >= 1000 {
                        format!("{}k", (n + 500) / 1000)
                    } else {
                        n.to_string()
                    }
                };
                let label = match (before, after) {
                    (Some(b), Some(a)) => crate::tr_with(
                        "Context compacted · %{before} → %{after} tokens",
                        &[("before", &fmt_tok(*b)), ("after", &fmt_tok(*a))],
                    ),
                    _ => crate::tr("Context compacted"),
                };
                let open = self.expanded.contains(&key);
                let toggle = key.clone();
                let mut divider = TimelineDivider::new(DividerKind::Compact, label);
                if let Some(t) = s.time_of(i) {
                    divider = divider.time(when::clock(t, self.settings.twelve));
                }
                let head = div()
                    .id(SharedString::from(format!("{key}-compact")))
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .when(summary.is_some(), |d| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&toggle, cx)))
                    })
                    .child(div().flex_1().min_w(px(0.)).child(divider))
                    .when(summary.is_some(), |d| {
                        d.child(
                            CarbonGlyph::carbon(if open {
                                CarbonIcon::ChevronDown
                            } else {
                                CarbonIcon::ChevronRight
                            })
                            .size_length(px(12.))
                            .color(theme::faint()),
                        )
                    });
                let mut col = div().flex().flex_col().gap(px(6.)).child(head);
                if open && let Some(sum) = summary {
                    col = col.child(well(faces).font_family(faces.ui.clone()).child(sum.clone()));
                }
                col.into_any_element()
            }
            Item::Ended { reason, secs } => self.ended(s, i, *reason, *secs, cx).into_any_element(),
            Item::Tool(tool) => Self::rich_tool_card(faces, &key, tool, cx),
            Item::Thought { .. } | Item::Child { .. } => div().into_any_element(),
        }
    }

    /// The agent's plan (`ProposedPlanCard`): where each step stands, how
    /// far it has got; copied as a checklist, or kept as PLAN.md in the
    /// folder. The latest plan of a thread at rest in a mode that only
    /// plans can be carried out from here, out of that mode to the one the
    /// agent lists for it, or planned on (your words to the composer).
    fn plan_card(
        &self,
        s: &Session,
        i: usize,
        plan: &Plan,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use u0ui::t3::timeline::{PlanStep, PlanTexts, ProposedPlanCard};
        use u0ui::u0::thread::PlanStatus;
        let steps = plan_steps(plan);
        let done = steps
            .iter()
            .filter(|(st, _)| *st == kinds::Status::Done)
            .count();
        let written = steps.iter().fold(String::new(), |mut w, (st, text)| {
            w.push_str(if *st == kinds::Status::Done {
                "- [x] "
            } else {
                "- [ ] "
            });
            w.push_str(text);
            w.push('\n');
            w
        });
        let shown = steps.iter().map(|(st, text)| {
            PlanStep::new(text.clone()).status(match st {
                kinds::Status::Done => PlanStatus::Done,
                kinds::Status::Doing => PlanStatus::InProgress,
                kinds::Status::Todo => PlanStatus::Pending,
            })
        });
        let (copy, download, keep) = (written.clone(), written.clone(), written);
        let folder = s.meta.folder.clone();
        let slug = git::slug(&s.meta.title);
        let title = if slug.is_empty() {
            crate::tr("Plan")
        } else {
            SharedString::from(format!("{} · {slug}", crate::tr("Plan")))
        };
        let dl_name = if slug.is_empty() {
            "PLAN.md".to_owned()
        } else {
            format!("{slug}.md")
        };
        let mut card = ProposedPlanCard::new(
            SharedString::from(format!("plan-{}-{i}", s.key)),
            title,
            shown.collect(),
        )
        .texts(PlanTexts {
            copy: crate::tr("Copy the plan"),
            download: crate::tr("Download as Markdown"),
            save: crate::tr("Keep it as PLAN.md in the folder"),
            keep: crate::tr("Keep planning"),
            implement: crate::tr("Implement plan"),
        })
        .progress(crate::tr_with(
            "%{done} of %{all} done",
            &[("done", &done), ("all", &steps.len())],
        ))
        .on_copy(move |_, cx| {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
        })
        .on_download({
            let desk = cx.entity();
            let folder = folder.clone();
            move |_, cx| {
                let ask = cx.prompt_for_new_path(&folder, Some(&dl_name));
                let text = download.clone();
                let desk = desk.clone();
                cx.spawn(async move |cx| {
                    if let Ok(Ok(Some(path))) = ask.await {
                        desk.update(cx, |this, _| this.write(path, text));
                    }
                })
                .detach();
            }
        })
        .on_save({
            let desk = cx.entity();
            move |_, cx| {
                desk.update(cx, |this, _| {
                    this.write(folder.join("PLAN.md"), keep.clone());
                });
            }
        });
        let latest = !s.items[i + 1..]
            .iter()
            .any(|x| matches!(x, Item::Plan(_) | Item::You(_)));
        let resting = matches!(
            s.state,
            crate::session::State::Idle | crate::session::State::Closed
        );
        if latest
            && resting
            && let Some(out) = crate::desk::lists::out_of_planning(s)
        {
            let key = s.key;
            let (implement, plan_on) = (cx.entity(), cx.entity());
            card = card
                .note(crate::tr_with(
                    "Implementing switches %{name} to %{mode}",
                    &[
                        ("name", &self.short_name_of(&s.meta.agent)),
                        ("mode", &out.name()),
                    ],
                ))
                .on_implement(move |_, cx| {
                    implement.update(cx, |this, cx| this.run_plan(key, cx));
                })
                .on_keep_planning(move |window, cx| {
                    plan_on.update(cx, |this, cx| {
                        let line = gpui::Focusable::focus_handle(this.composer.input.read(cx), cx);
                        window.focus(&line, cx);
                    });
                });
        }
        card
    }

    /// The image looked at large in `ImageViewer` inside a Carbon `Dialog`,
    /// with previous/next navigation across the session's images.
    pub(crate) fn zoomed(
        &self,
        _faces: &Faces,
        _window: &gpui::Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        let (key, item) = self.zoom?;
        let s = self.sessions.at(key)?;
        let images: Vec<usize> = s
            .items
            .iter()
            .enumerate()
            .filter(|(_, i)| matches!(i, Item::Image { .. }))
            .map(|(n, _)| n)
            .collect();
        let Some(Item::Image { image, .. }) = s.items.get(item) else {
            return None;
        };
        let at = images.iter().position(|n| *n == item)?;
        let before = at.checked_sub(1).map(|n| images[n]);
        let after = images.get(at + 1).copied();
        let title = if images.len() > 1 {
            crate::tr_with(
                "%{n} of %{all}",
                &[("n", &(at + 1)), ("all", &images.len())],
            )
        } else {
            crate::tr_with("Image %{n}", &[("n", &(at + 1))])
        };
        let desk_close = cx.entity();
        let mut body = div().flex().flex_col().gap(px(8.)).child(image_viewer(
            SharedString::from(format!("zoom-viewer-{key}-{item}")),
            title.clone(),
            picture(image),
            &image.bytes,
        ));
        if images.len() > 1 {
            let desk_prev = cx.entity();
            let desk_next = cx.entity();
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        CarbonButton::new("zoom-before", crate::tr("The one before"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::ChevronLeft)
                            .disabled(before.is_none())
                            .on_click(move |_, _, cx| {
                                if let Some(to) = before {
                                    desk_prev.update(cx, |this, cx| {
                                        this.zoom = Some((key, to));
                                        cx.notify();
                                    });
                                }
                            }),
                    )
                    .child(
                        CarbonButton::new("zoom-after", crate::tr("The one after"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::ChevronRight)
                            .disabled(after.is_none())
                            .on_click(move |_, _, cx| {
                                if let Some(to) = after {
                                    desk_next.update(cx, |this, cx| {
                                        this.zoom = Some((key, to));
                                        cx.notify();
                                    });
                                }
                            }),
                    ),
            );
        }
        Some(
            Dialog::new("zoom-dialog")
                .open(true)
                .size(DialogSize::Lg)
                .passive(true)
                .title(title)
                .close_label(crate::tr("Close"))
                .on_open_change(move |open, _, cx| {
                    if !open {
                        desk_close.update(cx, |this, cx| {
                            this.zoom = None;
                            cx.notify();
                        });
                    }
                })
                .child(body)
                .into_any_element(),
        )
    }

    /// Open the agent's message at `item` of the session `key` to choose
    /// words from: to copy them, or quote them in your reply.
    pub fn read_from(
        &mut self,
        key: u64,
        item: usize,
        window: &mut gpui::Window,
        cx: &mut Context<Self>,
    ) {
        let Some(Item::Agent(text)) = self.sessions.at(key).and_then(|s| s.items.get(item)) else {
            return;
        };
        let text = text.clone();
        self.reader
            .update(cx, |i, cx| i.set_value(&text, window, cx));
        self.reading = Some((key, item));
        window.focus(&gpui::Focusable::focus_handle(self.reader.read(cx), cx), cx);
        cx.notify();
    }

    /// The message open to choose words from, over the thread.
    pub(crate) fn reading_view(
        &self,
        faces: &Faces,
        cx: &mut Context<Self>,
    ) -> Option<gpui::AnyElement> {
        self.reading?;
        Some(
            div()
                .id("reading")
                .absolute()
                .inset_0()
                .flex()
                .justify_center()
                .pt(px(72.))
                .bg(gpui::black().opacity(0.45))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.reading = None;
                    cx.notify();
                }))
                .child(
                    div()
                        .id("reading-panel")
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .w(px(680.))
                        .max_h(px(560.))
                        .p(px(14.))
                        .bg(theme::panel())
                        .border_1()
                        .border_color(theme::border2())
                        .shadow_lg()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .child(
                                    meta(
                                        faces,
                                        crate::tr("Choose the words, then copy them or quote them"),
                                    )
                                    .flex_1(),
                                )
                                .child(
                                    ui::button(
                                        "reading-quote",
                                        crate::tr("Cite in composer"),
                                        ui::Weight::Secondary,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, window, cx| {
                                            let reader = this.reader.read(cx);
                                            let chosen = reader.selected_value();
                                            let text = if chosen.is_empty() {
                                                reader.value().to_string()
                                            } else {
                                                chosen.to_string()
                                            };
                                            let from = this.reading.take();
                                            this.quote(&text, from, window, cx);
                                        },
                                    )),
                                )
                                .when(
                                    self.reading
                                        .and_then(|(k, _)| self.sessions.at(k))
                                        .is_some_and(|s| self.can_fork(s) && s.beside.is_none()),
                                    |d| {
                                        d.child(
                                            ui::button(
                                                "reading-side",
                                                crate::tr("Ask in side chat"),
                                                ui::Weight::Quiet,
                                            )
                                            .on_click(
                                                cx.listener(|this, _, _, cx| {
                                                    let reader = this.reader.read(cx);
                                                    let chosen = reader.selected_value();
                                                    let text = if chosen.is_empty() {
                                                        reader.value().to_string()
                                                    } else {
                                                        chosen.to_string()
                                                    };
                                                    if let Some((key, _)) = this.reading.take() {
                                                        this.ask_beside(key, cx);
                                                        if !text.trim().is_empty() {
                                                            cx.write_to_clipboard(
                                                                gpui::ClipboardItem::new_string(
                                                                    text,
                                                                ),
                                                            );
                                                        }
                                                    }
                                                    cx.notify();
                                                }),
                                            ),
                                        )
                                    },
                                )
                                .child(
                                    ui::icon_button("reading-close", "x", crate::tr("Close"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.reading = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(
                            div()
                                .id("reading-text")
                                .overflow_y_scroll()
                                .px(px(4.))
                                .child(
                                    Textarea::new(&self.reader).appearance(false).readonly(true),
                                ),
                        ),
                )
                .into_any_element(),
        )
    }

    /// Whether `tool` is open: collapsed by default in `Normal` / `Thinking`
    /// unless clicked open, and open by default in `View::Verbose`.
    fn tool_open(&self, session: u64, tool: &Tool) -> bool {
        if !has_body(tool) {
            return false;
        }
        let default_open = self.settings.view == crate::settings::View::Verbose;
        default_open != self.expanded.contains(&tool_key(session, tool))
    }

    /// A turn's `WorkLog`: `"Worked for %{took}"` / `"Working for %{took}"` +
    /// `"%{n} steps"` header, with `1px` `BorderSubtle01` left rail holding
    /// `Thinking`, tool calls, and `SubagentBar`.
    fn work_log(
        &self,
        faces: &Faces,
        s: &Session,
        w: &fold::WorkGroup,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let toggle = fold::turn_key(s.key, w.from);
        let step_count = w.steps.len();
        let steps_text = if step_count == 1 {
            crate::tr("1 step")
        } else {
            crate::tr_with("%{n} steps", &[("n", &step_count)])
        };
        let heading = if w.live {
            let secs = s.since.map_or(0, |t| t.elapsed().as_secs());
            crate::tr_with("Working for %{took}", &[("took", &fmt_elapsed(secs))])
        } else if let Some(secs) = w.secs {
            crate::tr_with("Worked for %{took}", &[("took", &fmt_elapsed(secs))])
        } else {
            crate::tr("Worked")
        };

        let header = div()
            .id(SharedString::from(toggle.clone()))
            .flex()
            .items_center()
            .gap(px(4.))
            .py(px(4.))
            .pr(px(4.))
            .cursor_pointer()
            .text_color(theme::role(ColorRole::TextSecondary))
            .hover(|st| st.text_color(theme::role(ColorRole::TextPrimary)))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&toggle, cx)))
            .child(
                CarbonGlyph::carbon(if w.open {
                    CarbonIcon::ChevronDown
                } else {
                    CarbonIcon::ChevronRight
                })
                .size_length(px(16.))
                .color(theme::role(ColorRole::IconSecondary)),
            )
            .child(div().type_style(TypeStyle::BodyCompact01).child(heading))
            .when(step_count > 0, |d| {
                d.child(
                    div()
                        .ml(px(8.))
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child(steps_text),
                )
            });

        if !w.open {
            return header.into_any_element();
        }

        let mut list = div()
            .flex()
            .flex_col()
            .mt(px(4.))
            .ml(px(8.))
            .pl(px(12.))
            .border_l_1()
            .border_color(theme::role(ColorRole::BorderSubtle01));

        for &idx in &w.steps {
            match &s.items[idx] {
                Item::Thought { text, secs } => {
                    list = list.child(self.work_thought(s, idx, text, *secs, cx));
                }
                Item::Tool(tool) => {
                    list = list.child(self.work_tool(faces, s, tool, cx));
                }
                _ => {}
            }
        }
        if !w.children.is_empty() {
            list = list.children(self.work_subagents(s, &w.children, cx));
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .child(header)
            .child(list)
            .into_any_element()
    }

    fn work_thought(
        &self,
        s: &Session,
        idx: usize,
        text: &str,
        secs: Option<u64>,
        cx: &mut Context<Self>,
    ) -> Div {
        let key = format!("{}-{idx}", s.key);
        let default_open = matches!(
            self.settings.view,
            crate::settings::View::Thinking | crate::settings::View::Verbose
        );
        let open = default_open != self.expanded.contains(&key);
        let toggle = key.clone();
        let label = match secs {
            None => crate::tr("Thinking"),
            Some(n) => format!("{} {}", crate::tr("Thought for"), fmt_elapsed(n)).into(),
        };
        let row = div()
            .id(SharedString::from(format!("{key}-think-head")))
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(32.))
            .px(px(8.))
            .cursor_pointer()
            .text_color(theme::role(ColorRole::TextSecondary))
            .hover(|st| {
                st.bg(theme::role(ColorRole::LayerHover01))
                    .text_color(theme::role(ColorRole::TextPrimary))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.toggle(&toggle, cx)))
            .child(
                CarbonGlyph::carbon(if open {
                    CarbonIcon::ChevronDown
                } else {
                    CarbonIcon::ChevronRight
                })
                .size_length(px(14.))
                .color(theme::role(ColorRole::IconSecondary)),
            )
            .child(
                CarbonGlyph::carbon(CarbonIcon::Idea)
                    .size_length(px(16.))
                    .color(theme::role(ColorRole::IconSecondary)),
            )
            .child(div().text_size(px(13.)).line_height(px(18.)).child(label));
        div().flex().flex_col().child(row).when(open, |d| {
            d.child(
                div()
                    .pl(px(36.))
                    .pr(px(8.))
                    .pb(px(8.))
                    .text_size(px(13.))
                    .line_height(px(20.))
                    .italic()
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(text.to_owned()),
            )
        })
    }

    fn work_subagents(
        &self,
        s: &Session,
        children: &[usize],
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let statuses: Vec<SubagentStatus> = children
            .iter()
            .filter_map(|&idx| match &s.items[idx] {
                Item::Child { id, .. } => Some(
                    self.sessions
                        .all
                        .iter()
                        .find(|c| c.parent == Some(s.key) && c.meta.id.as_ref() == Some(id))
                        .map_or(SubagentStatus::Completed, subagent::status),
                ),
                _ => None,
            })
            .collect();
        if statuses.is_empty() {
            return None;
        }
        let desk = cx.entity();
        Some(
            div().my(px(4.)).child(
                SubagentBar::new(
                    SharedString::from(format!("subbar-{}-{}", s.key, children[0])),
                    statuses,
                )
                .texts(
                    |n| {
                        if n == 1 {
                            crate::tr("1 subagent")
                        } else {
                            crate::tr_with("%{n} subagents", &[("n", &n)])
                        }
                    },
                    |n| {
                        if n == 0 {
                            SharedString::default()
                        } else {
                            crate::tr_with("%{n} running", &[("n", &n)])
                        }
                    },
                    crate::tr("View all"),
                )
                .on_view_all(move |_, cx| {
                    desk.update(cx, |this, cx| {
                        this.open_surface(crate::aside::Surface::Details, cx);
                    });
                }),
            ),
        )
    }

    fn work_tool(&self, faces: &Faces, s: &Session, tool: &Tool, cx: &mut Context<Self>) -> Div {
        let call = &tool.call;
        let key = tool_key(s.key, tool);
        let row = row_of(tool, &s.meta.folder);
        let open = self.tool_open(s.key, tool);
        let running = matches!(
            call.status,
            ToolCallStatus::Pending | ToolCallStatus::InProgress
        );
        let failed = call.status == ToolCallStatus::Failed;
        let (added, gone) = call.content.iter().fold((0, 0), |(a, g), c| match c {
            ToolCallContent::Diff(d) => {
                let file = git::edit_diff(d, None);
                (a + file.added, g + file.gone)
            }
            _ => (a, g),
        });

        let is_cmd = call.kind == ToolKind::Execute;
        let cmd_text = if is_cmd {
            if row.kind == Object::Command {
                first_line(&row.object)
            } else {
                first_line(&tool.command_line())
            }
        } else {
            String::new()
        };
        let target: AnyElement = if is_cmd {
            div()
                .flex()
                .flex_1()
                .min_w(px(0.))
                .items_center()
                .gap(px(6.))
                .overflow_hidden()
                .whitespace_nowrap()
                .font_family(faces.mono.clone())
                .text_size(px(13.))
                .child(
                    div()
                        .flex_none()
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child("$"),
                )
                .child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_color(theme::role(if failed {
                            ColorRole::TextError
                        } else {
                            ColorRole::TextPrimary
                        }))
                        .child(cmd_text.clone()),
                )
                .into_any_element()
        } else {
            let text_color = theme::role(if failed {
                ColorRole::TextError
            } else {
                ColorRole::TextPrimary
            });
            match row.kind {
                Object::Mono => div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .font_family(faces.mono.clone())
                    .text_size(px(12.))
                    .text_color(text_color)
                    .child(row.object.clone())
                    .into_any_element(),
                Object::Link => div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(13.))
                    .text_color(theme::role(ColorRole::LinkPrimary))
                    .child(row.object.clone())
                    .into_any_element(),
                _ => div()
                    .flex_1()
                    .min_w(px(0.))
                    .truncate()
                    .text_size(px(13.))
                    .text_color(text_color)
                    .child(row.object.clone())
                    .into_any_element(),
            }
        };

        let chevron: AnyElement = if has_body(tool) {
            CarbonGlyph::carbon(if open {
                CarbonIcon::ChevronDown
            } else {
                CarbonIcon::ChevronRight
            })
            .size_length(px(14.))
            .color(theme::role(ColorRole::IconSecondary))
            .into_any_element()
        } else {
            div().w(px(14.)).flex_none().into_any_element()
        };

        let icon_el: AnyElement = if running {
            Spin::new(SharedString::from(format!("{key}-spin"))).into_any_element()
        } else {
            CarbonGlyph::carbon(tool_kind_icon(call.kind))
                .size_length(px(16.))
                .color(theme::role(if failed {
                    ColorRole::SupportError
                } else {
                    ColorRole::IconSecondary
                }))
                .into_any_element()
        };

        let duration_text: Option<String> = if running {
            tool.running().map(|d| fmt_elapsed(d.as_secs()))
        } else {
            tool.took_said().map(|d| fmt_elapsed(d.as_secs()))
        };
        let exit_badge = (!running && is_cmd)
            .then(|| command_exit_code(call))
            .flatten()
            .map(|code| {
                let (label, variant) = exit_tag(code);
                Badge::new(label).size(BadgeSize::Sm).variant(variant)
            });

        let diff_of = call.content.iter().find_map(|c| match c {
            ToolCallContent::Diff(d) => Some(d.path.clone()),
            _ => None,
        });
        let group = SharedString::from(format!("{key}-call"));
        let mut handy = div()
            .flex()
            .flex_none()
            .gap(px(2.))
            .invisible()
            .group_hover(group.clone(), Styled::visible);
        if is_cmd && !running {
            let (copy, again) = (tool.command_line(), tool.command_line());
            handy = handy
                .child(
                    CarbonButton::new(
                        SharedString::from(format!("{key}-copy-cmd")),
                        crate::tr("Copy the command"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Copy)
                    .icon_only(true)
                    .on_click(move |_, _, cx| {
                        cx.stop_propagation();
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy.clone()));
                    }),
                )
                .child(
                    CarbonButton::new(
                        SharedString::from(format!("{key}-again")),
                        crate::tr("Run it in a terminal of yours"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Play)
                    .icon_only(true)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        this.open_terminal(Some(&again), window, cx);
                    })),
                );
        }
        if let Some(path) = diff_of.filter(|_| !running) {
            handy = handy.child(
                CarbonButton::new(
                    SharedString::from(format!("{key}-editor")),
                    crate::tr("Open in your editor"),
                )
                .variant(ButtonVariant::Ghost)
                .size(ButtonSize::Sm)
                .icon(CarbonIcon::Document)
                .icon_only(true)
                .on_click(cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.open_named(&path.display().to_string());
                })),
            );
        }

        let toggle = key.clone();
        let whole = whole_command(call);
        let mut line = div()
            .id(SharedString::from(format!("{key}-row")))
            .group(group)
            .flex()
            .items_center()
            .gap(px(8.))
            .min_h(px(32.))
            .px(px(8.))
            .text_size(px(13.))
            .line_height(px(18.))
            .when_some(whole.clone(), |d, w| d.tooltip(ui::tip(w)))
            .child(chevron)
            .child(icon_el)
            .when(!is_cmd, |d| {
                d.children(row.verb.map(|said| {
                    div()
                        .flex_none()
                        .text_color(theme::role(if failed {
                            ColorRole::TextError
                        } else {
                            ColorRole::TextSecondary
                        }))
                        .child(crate::tr(said))
                }))
            })
            .child(target)
            .when(added + gone > 0 && !is_cmd, |d| {
                d.child(ui::counts(faces, added, gone, 12.).gap(px(6.)))
            })
            .when_some(duration_text.clone(), |d, t| {
                d.child(
                    div()
                        .flex_none()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child(t),
                )
            })
            .children(exit_badge)
            .when(failed && !is_cmd, |d| {
                d.child(
                    CarbonGlyph::carbon(CarbonIcon::ErrorFilled)
                        .size_length(px(14.))
                        .color(theme::role(ColorRole::SupportError)),
                )
            })
            .child(handy);

        if has_body(tool) {
            line = line
                .cursor_pointer()
                .hover(|st| st.bg(theme::role(ColorRole::LayerHover01)))
                .on_click(cx.listener(move |this, _, _, cx| this.toggle(&toggle, cx)));
        }
        if !open {
            return div().child(line);
        }

        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .pb(px(6.))
            .child(line)
            .children(whole.map(|w| well(faces).child(w)));
        let mut diff_n = 0;
        for (j, c) in call.content.iter().enumerate() {
            match c {
                ToolCallContent::Diff(d) => {
                    let start = tool.starts.get(diff_n).copied().flatten();
                    diff_n += 1;
                    let file = git::edit_diff(d, start);
                    body = body.child(self.edit_view(&format!("{key}-{j}"), &file, cx));
                }
                ToolCallContent::Content(x) => {
                    if matches!(
                        x.content,
                        agent_client_protocol::v1::schema::ContentBlock::Image(_)
                    ) {
                        continue;
                    }
                    let text = text_of(&x.content);
                    if text.trim().is_empty() {
                        continue;
                    }
                    let call_id = call.tool_call_id.clone();
                    let show_all = CarbonButton::new(
                        SharedString::from(format!("{key}-{j}-show-all")),
                        crate::tr("Show all"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.open_surface(crate::aside::Surface::Output(call_id.clone()), cx);
                    }))
                    .into_any_element();
                    if is_markdown(call, &x.content, &text) {
                        let lines: Vec<&str> = text.lines().collect();
                        let (shown, left) = output::capped(&lines);
                        body = body.child(
                            well(faces)
                                .font_family(faces.ui.clone())
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .child(crate::markdown::render(
                                    faces,
                                    &format!("{key}-{j}"),
                                    &shown.join("\n"),
                                    cx,
                                ))
                                .when(left > 0, |d| {
                                    d.child(output::left_out(faces, left, Some(show_all)))
                                }),
                        );
                    } else if output::lines(output::unfenced(&text)).len() > output::MOST {
                        let code = (!running && is_cmd)
                            .then(|| command_exit_code(call))
                            .flatten();
                        let header_label = if is_cmd {
                            cmd_text.clone()
                        } else {
                            call.title.trim().to_owned()
                        };
                        body = body.child(output::long_output_card(
                            faces,
                            &header_label,
                            code,
                            duration_text.as_deref(),
                            &text,
                            show_all,
                        ));
                    } else {
                        let expand_key = format!("{key}-all");
                        let all = self.expanded.contains(&expand_key);
                        let desk_toggle = cx.entity();
                        let toggle_id = SharedString::from(format!("{key}-{j}-expand"));
                        body = body.child(well(faces).child(output::printed_toggle(
                            faces,
                            &text,
                            all,
                            Some(show_all),
                            Some((
                                toggle_id,
                                Box::new(move |_, cx| {
                                    desk_toggle.update(cx, |this, cx| this.toggle(&expand_key, cx));
                                }),
                            )),
                        )));
                    }
                }
                _ => {}
            }
        }
        if let Some(url) = tool.external_url() {
            body = body.child(
                div().flex().justify_end().child(
                    ui::button(
                        SharedString::from(format!("{key}-open-web")),
                        crate::tr("Open in your browser"),
                        ui::Weight::Quiet,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.browse(&url, cx))),
                ),
            );
        }
        for (n, (mime, pic)) in tool.images().into_iter().enumerate() {
            let bytes = pic.bytes.clone();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .p(px(10.))
                    .bg(theme::well())
                    .child(gpui::img(picture(&pic)).max_w(px(480.)).max_h(px(320.)))
                    .child(
                        div().flex().justify_end().child(
                            ui::button(
                                SharedString::from(format!("{key}-attach-img-{n}")),
                                crate::tr("Add the image to chat"),
                                ui::Weight::Secondary,
                            )
                            .on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.add_attached(
                                        crate::desk::mention::Attached::Image {
                                            mime: mime.clone(),
                                            bytes: bytes.clone(),
                                        },
                                        cx,
                                    );
                                },
                            )),
                        ),
                    ),
            );
        }
        let fields = tool.output_facts();
        if !fields.is_empty() {
            let mut table = well(faces).flex().flex_col().gap(px(4.));
            for (k, v) in fields {
                table = table.child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(10.))
                        .child(
                            ui::mono(faces, k)
                                .w(px(120.))
                                .flex_none()
                                .text_size(px(crate::style::CAPTION))
                                .text_color(theme::faint()),
                        )
                        .child(
                            ui::mono(faces, v)
                                .flex_1()
                                .min_w(px(0.))
                                .text_size(px(crate::style::CAPTION))
                                .text_color(theme::text2()),
                        ),
                );
            }
            body = body.child(table);
        }
        div().child(body)
    }

    /// Rich MCP tool result card (`ThreadPlanApps.dc.html`): `Layer01` card
    /// with `36px` header (`tool_name`, subtitle, `"Open in your browser"` +
    /// `Launch`), two-column `Layer02` image stage + `240px` divided facts table
    /// + `"Add the image to chat"`, and provenance footer.
    fn rich_tool_card(faces: &Faces, key: &str, tool: &Tool, cx: &mut Context<Self>) -> AnyElement {
        let call = &tool.call;
        let title_raw = call.title.trim();
        let (tool_name, subtitle) = if let Some((head, tail)) = title_raw.split_once(' ') {
            (head.to_owned(), tail.trim().to_owned())
        } else {
            (title_raw.to_owned(), String::new())
        };
        let empty_sub = subtitle.is_empty();
        let ext_url = tool.external_url();
        let header = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .h(px(36.))
            .pl(px(16.))
            .pr(px(4.))
            .child(
                CarbonGlyph::carbon(CarbonIcon::Plug)
                    .size_length(px(14.))
                    .color(theme::role(ColorRole::IconSecondary))
                    .flex_none(),
            )
            .child(
                div()
                    .type_style(TypeStyle::BodyCompact01)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::role(ColorRole::TextPrimary))
                    .child(tool_name),
            )
            .when(!empty_sub, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w(px(0.))
                        .truncate()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary))
                        .child(subtitle),
                )
            })
            .when(empty_sub, |d| d.child(div().flex_1()))
            .when_some(ext_url, |d, url| {
                d.child(
                    CarbonButton::new(
                        SharedString::from(format!("{key}-mcp-open")),
                        crate::tr("Open in your browser"),
                    )
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Launch)
                    .on_click(cx.listener(move |this, _, _, cx| this.browse(&url, cx))),
                )
            });

        let images = tool.images();
        let fields = tool.output_facts();
        let first_image = images.first().cloned();
        let left_stage = first_image.clone().map(|(_, pic)| {
            let dims = imagesize::blob_size(&pic.bytes)
                .ok()
                .map_or_else(String::new, |dim| {
                    format!("{} × {} · image", dim.width, dim.height)
                });
            div()
                .flex_1()
                .min_w(px(0.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(
                    div()
                        .p(px(12.))
                        .bg(theme::role(ColorRole::Layer02))
                        .flex()
                        .justify_center()
                        .child(gpui::img(picture(&pic)).max_w_full().max_h(px(280.))),
                )
                .when(!dims.is_empty(), |d| {
                    d.child(
                        div()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(dims),
                    )
                })
        });

        let mut right_col = div()
            .when(left_stage.is_some(), |d| d.w(px(240.)).flex_none())
            .when(left_stage.is_none(), |d| d.flex_1().min_w(px(0.)))
            .flex()
            .flex_col()
            .gap(px(8.));
        if !fields.is_empty() {
            let mut table = div().flex().flex_col().w_full();
            for (k, v) in fields {
                table = table.child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(8.))
                        .py(px(4.))
                        .border_b_1()
                        .border_color(theme::role(ColorRole::BorderSubtle01))
                        .child(
                            div()
                                .w(px(76.))
                                .flex_none()
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary))
                                .child(k),
                        )
                        .child(
                            ui::mono(faces, v)
                                .flex_1()
                                .min_w(px(0.))
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .text_color(theme::role(ColorRole::TextPrimary)),
                        ),
                );
            }
            right_col = right_col.child(table);
        }
        if let Some((mime, pic)) = first_image {
            let bytes = pic.bytes.clone();
            right_col = right_col.child(
                div().child(
                    CarbonButton::new(
                        SharedString::from(format!("{key}-mcp-attach")),
                        crate::tr("Add the image to chat"),
                    )
                    .variant(ButtonVariant::Tertiary)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Add)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.add_attached(
                            crate::desk::mention::Attached::Image {
                                mime: mime.clone(),
                                bytes: bytes.clone(),
                            },
                            cx,
                        );
                    })),
                ),
            );
        }

        div()
            .flex()
            .flex_col()
            .w_full()
            .bg(theme::role(ColorRole::Layer01))
            .child(header)
            .when(left_stage.is_some() || !tool.output_facts().is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .gap(px(16.))
                        .px(px(16.))
                        .pb(px(16.))
                        .children(left_stage)
                        .child(right_col),
                )
            })
            .child(
                div()
                    .px(px(16.))
                    .py(px(8.))
                    .border_t_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr(
                        "Drawn by u0 from what the tool returned. A tool’s own HTML never runs inside u0, so it stays this card; Open in your browser shows its page there.",
                    )),
            )
            .into_any_element()
    }
}

/// Whether a call has anything to open: a diff, an image, structured output,
/// or output with words in it.
fn has_body(tool: &Tool) -> bool {
    whole_command(&tool.call).is_some()
        || !tool.images().is_empty()
        || tool.external_url().is_some()
        || !tool.output_facts().is_empty()
        || tool.call.content.iter().any(|c| match c {
            ToolCallContent::Diff(_) => true,
            ToolCallContent::Content(x) => !text_of(&x.content).trim().is_empty(),
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each call an agent began in `sent` (a fixture of core's), as its
    /// row reads in a project at `/work/project`: u0's word, what follows.
    fn rows(sent: &str) -> Vec<(Option<&'static str>, String)> {
        use agent_client_protocol::v1::schema::{SessionNotification, SessionUpdate};
        let sent: Vec<SessionNotification> = serde_json::from_str(sent).unwrap();
        (sent.into_iter())
            .filter_map(|n| match n.update {
                SessionUpdate::ToolCall(call) => Some(call),
                _ => None,
            })
            .map(|call| {
                let tool = Tool {
                    call,
                    started: None,
                    took: None,
                    starts: Vec::new(),
                };
                let row = row_of(&tool, Path::new("/work/project"));
                (row.verb, row.object)
            })
            .collect()
    }

    fn row(verb: Option<&'static str>, object: &str) -> (Option<&'static str>, String) {
        (verb, object.to_owned())
    }

    #[test]
    fn an_agents_own_title_is_shown_as_it_is_never_under_a_word_of_u0s() {
        // Antigravity's, as `agy acp` sends them.
        assert_eq!(
            rows(include_str!(
                "../../core/src/fixtures/antigravity-load.json"
            )),
            [
                row(None, "Run update_steps"),
                row(Some("Read"), "src/parser.rs"),
                row(Some("Ran"), "cargo test -p parser"),
                row(None, "MCP Tool lookup"),
                row(Some("Edited"), "src/parser.rs"),
                row(None, "Run manage_task"),
            ]
        );
        // Codex's: a command its title, a search in its own words.
        assert_eq!(
            rows(include_str!(
                "../../core/src/fixtures/codex-tools-load.json"
            )),
            [
                row(Some("Ran"), "git status --short"),
                row(Some("Read"), "src/parser.rs"),
                row(None, "Search for 'fn parse|struct Token' in src"),
                row(Some("Edited"), "src/parser.rs"),
                row(None, "wait"),
            ]
        );
        // Claude Code's: a command waiting, an address after its verb.
        let claude = rows(include_str!(
            "../../core/src/fixtures/claude-subagents-load.json"
        ));
        assert!(claude.contains(&row(Some("Running"), "wc -l src/parser.rs")));
        assert!(claude.contains(&row(Some("Fetching"), "example.com/grammar.md")));
        assert!(claude.contains(&row(None, "grep \"parser\" docs")));
    }

    #[test]
    fn a_search_going_on_is_said_by_the_agent_not_stacked_on_searched() {
        // As Antigravity sends one while it runs.
        let call = serde_json::from_str(
            r#"{"toolCallId":"s","title":"Running search_web","kind":"search","status":"in_progress","rawInput":{"Query":"who keeps vLLM"}}"#,
        )
        .unwrap();
        let tool = Tool {
            call,
            started: None,
            took: None,
            starts: Vec::new(),
        };
        let row = row_of(&tool, Path::new("/work/project"));
        assert_eq!(
            (row.verb, row.object.as_str()),
            (None, "Running search_web")
        );
    }

    #[test]
    fn only_what_is_not_a_file_or_a_listing_is_read_as_markdown() {
        use agent_client_protocol::v1::schema::{ContentBlock, TextContent, ToolCall};
        let call = |kind: &str| -> ToolCall {
            serde_json::from_str(&format!(
                r#"{{"toolCallId":"x","title":"t","kind":"{kind}","status":"completed"}}"#
            ))
            .unwrap()
        };
        let text = |t: &str| ContentBlock::Text(TextContent::new(t));
        let summary = "**Ada Lovelace** wrote the first program[1].\n\n[1] [example.org](https://example.org)";
        assert!(is_markdown(&call("search"), &text(summary), summary));
        assert!(is_markdown(&call("other"), &text(summary), summary));
        let grep =
            "Found 2 files\nsrc/parser.rs:12: fn parse(a: *const u8, b: *const u8)\nsrc/lib.rs";
        assert!(!is_markdown(&call("search"), &text(grep), grep));
        let file = "# a comment\nfn main() {}";
        assert!(!is_markdown(&call("read"), &text(file), file));
        assert!(!is_markdown(&call("execute"), &text(summary), summary));
    }

    #[test]
    fn the_input_a_title_names_is_found_in_what_the_call_was_given() {
        let input = serde_json::json!({"command": "cargo test", "url": "https://a.b/c"});
        assert_eq!(
            given("`cargo test`", Some(&input)).as_deref(),
            Some("cargo test")
        );
        assert_eq!(
            given("Run `cargo test`", Some(&input)).as_deref(),
            Some("cargo test")
        );
        assert_eq!(
            given("Fetch https://a.b/c", Some(&input)).as_deref(),
            Some("https://a.b/c")
        );
        assert_eq!(given("MCP Tool cargo test", Some(&input)), None);
        assert_eq!(given("cargo test", None), None);
        let words = serde_json::json!({"command": ["bash", "-lc", "ls -la"]});
        assert_eq!(given("ls -la", Some(&words)).as_deref(), Some("ls -la"));
    }

    #[test]
    fn an_edit_is_said_in_the_past_only_once_it_is_made() {
        let verb = |status: &str| {
            let call = serde_json::from_str(&format!(
                r#"{{"toolCallId":"e","title":"Edit a.rs","kind":"edit","status":"{status}","locations":[{{"path":"/r/a.rs"}}]}}"#
            ))
            .unwrap();
            let tool = Tool {
                call,
                started: None,
                took: None,
                starts: Vec::new(),
            };
            row_of(&tool, Path::new("/r")).verb
        };
        assert_eq!(verb("pending"), Some("Wants to edit"));
        assert_eq!(verb("in_progress"), Some("Editing"));
        assert_eq!(verb("completed"), Some("Edited"));
    }

    #[test]
    fn a_command_of_several_lines_shows_its_first_on_its_row() {
        let script = "python3 -c \"\n import re, html\n s = open('a').read()\n\"";
        assert!(several_lines(script));
        assert_eq!(first_line(script), "python3 -c \" …");
        assert!(!several_lines("cargo test\n"));
        assert_eq!(first_line("cargo test\n"), "cargo test");
    }

    #[test]
    fn a_command_opens_to_the_whole_of_what_its_row_shows() {
        let call = |title: &str,
                    input: serde_json::Value|
         -> agent_client_protocol::v1::schema::ToolCall {
            serde_json::from_value(serde_json::json!({
                "toolCallId": "x", "title": title, "kind": "execute",
                "status": "completed", "rawInput": input,
            }))
            .unwrap()
        };
        let script = "python3 -c \"\nprint(1)\n\"";
        // Its title the command it was given.
        let given = call(script, serde_json::json!({"CommandLine": script}));
        assert_eq!(whole_command(&given).as_deref(), Some(script));
        // The agent's own title, of several lines, with nothing that names it.
        let own = call("Check the build\nthen the tests", serde_json::json!({}));
        assert_eq!(
            whole_command(&own).as_deref(),
            Some("Check the build\nthen the tests")
        );
        // One line: nothing more to open to.
        let short = call("cargo test", serde_json::json!({"command": "cargo test"}));
        assert_eq!(whole_command(&short), None);
    }

    #[test]
    fn a_long_address_keeps_its_host_and_its_end() {
        assert_eq!(
            short_url("https://docs.aws.amazon.com/AmazonS3/latest/API/ErrorResponses.html"),
            "docs.aws.amazon.com/AmazonS3/latest/API/ErrorResponses.html"
        );
        assert_eq!(
            short_url(
                "https://docs.example.com/a/very/long/path/that/keeps/going/on/and/on/ErrorResponses.html"
            ),
            "docs.example.com/a/…/ErrorResponses.html"
        );
    }
}
