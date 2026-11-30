//! The Files tab (`FileBrowserPanel`) and a file's own tab (`FileViewers` and
//! `FilesDevices` boards):
//! - `Files` tab: `u0ui::t3::workspace::FileBrowserPanel` over the repository's
//!   tracked and changed paths, with file-type glyphs and git status badges.
//! - `File(path)` tab: `FileBreadcrumbs`, saved/unsaved status, line-range
//!   commenting, optional `Outside <project>` `Alert` banner, and native viewers
//!   for Markdown/Mermaid (`Preview`/`Source`), HTML (`Open in your browser`),
//!   minified/large text (`Pretty-print` / `Load full file`), CSV/TSV
//!   (`DataTable` with hex color swatches), `.zip` (`TreeTable` + `Extract…`),
//!   PDF (`PdfViewer`), Image (`Fit`/`100%`), Video/Audio (`Open with the system
//!   player`), Binary (`FileSurfaceState`), and deleted/unreadable files.
//! - Split `Device` pane (`FilesDevices`): 316px side-by-side simulator/emulator
//!   stream with `Select` picker, `Streaming` badge, hardware frame, and
//!   `DeviceControlsRail`.

use std::{
    collections::{BTreeMap, HashMap},
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use agent_client_protocol::v1::schema::{ToolCallContent, ToolKind};
use gpui::component::{
    input::{Editor, EditorState, InputEvent, InputState},
    scroll::ScrollableElement as _,
};
use gpui::{
    AnyElement, App, AppContext as _, BoxShadow, Context, Div, Entity, ImageFormat, SharedString,
    Window, div, img, point, prelude::*, px, rgb,
};
#[cfg(target_os = "macos")]
use gpui_webview::WebView;
use u0ui::{
    components::{
        Badge, BadgeSize, BadgeVariant, Button, ButtonSize, ButtonVariant, DropdownMenu,
        DropdownMenuKind, DropdownMenuSize, FieldSize, MenuItem, Select, SelectType, ToggleGroup,
        ToggleGroupItem,
        alert::AlertVariant,
        data_table::{DataTable, DataTableColumn, DataTableRow},
        list_box::ListItem as SelectItem,
        table::TableSize,
        toggle::ToggleSize,
    },
    icons::{CarbonIcon, Icon},
    t3::{
        review::FileStatus,
        workspace::{
            DeviceAction, DeviceControlsRail, FileBreadcrumbs, FileBrowserPanel, FileBrowserTexts,
            FileNode, FileSurfaceKind, FileSurfaceState,
        },
    },
    theme::LayerLevel,
    tokens::{ColorRole, TypeStyle},
    typography::{Phrase, TypeStyled as _},
    u0::{
        panels::{ImageViewer, ImageViewerTexts, PdfViewer, PdfViewerTexts},
        primitives::{CellAlign, TreeTable, TreeTableColumn, TreeTableRow},
    },
};

use super::{diff::file_status_of, fine};
use crate::{
    desk::{Desk, Surface},
    devices::{Act, Key},
    fonts::Faces,
    git::Scope,
    markdown,
    proto::Call,
    repo::{Body, ZipEntry},
    session::Session,
    theme, ui,
};

/// What a file's tab shows once read.
pub enum Shown {
    /// Text, in the editor; what it held when read or last saved, and truncation metadata.
    Text {
        original: String,
        total_bytes: u64,
        truncated: bool,
        minified: bool,
    },
    /// CSV or TSV table, with raw text for switching to the text editor.
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
        total_rows: usize,
        raw: String,
    },
    /// A `.zip` archive's entries without extracting.
    Archive {
        bytes: u64,
        entries: Vec<ZipEntry>,
    },
    Image {
        width: u32,
        height: u32,
        bytes: u64,
        image: Arc<gpui::Image>,
    },
    /// Video or audio file opened with the system player.
    Media {
        audio: bool,
        bytes: u64,
    },
    /// A PDF's first pages, and how many it has.
    Pages(Vec<Arc<gpui::Image>>, usize),
    Binary,
    Trouble(String),
}

/// An open file buffer kept across tab and session switches when unsaved.
pub struct OpenFile {
    pub shown: Shown,
    pub editor: Entity<EditorState>,
    pub lines: Option<(usize, usize)>,
    pub drawn: bool,
    pub html_source: bool,
    pub raw_table: bool,
    pub pdf_page: usize,
}

/// State of the Files browser, open file viewer, and split Device pane.
#[allow(
    clippy::struct_excessive_bools,
    reason = "each toggle controls an independent view option in the file viewer and split device pane"
)]
pub struct Viewer {
    pub listed_for: Option<crate::desk::Place>,
    pub active_place: Option<crate::desk::Place>,
    pub path: Option<PathBuf>,
    pub shown: Option<Shown>,
    pub saving: bool,
    pub editor: Entity<EditorState>,
    pub drafts: HashMap<(crate::desk::Place, PathBuf), OpenFile>,
    pub drawn: bool,
    pub html_source: bool,
    #[cfg(target_os = "macos")]
    pub html_view: Option<(PathBuf, Entity<WebView>)>,
    pub raw_table: bool,
    pub pdf_page: usize,
    pub wrap: bool,
    pub beside_device: bool,
    pub split_keyboard: bool,
    pub lines: Option<(usize, usize)>,
    pub note: Entity<InputState>,
}

impl Viewer {
    pub fn new(window: &mut Window, cx: &mut Context<Desk>) -> Self {
        let note = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(
            &note,
            window,
            |this: &mut Desk, _, e: &InputEvent, window, cx| {
                if matches!(e, InputEvent::PressEnter { .. }) {
                    this.comment_lines(window, cx);
                }
            },
        )
        .detach();
        Self {
            listed_for: None,
            active_place: None,
            path: None,
            shown: None,
            saving: false,
            editor: cx.new(|cx| {
                EditorState::new(window, cx)
                    .line_number(true)
                    .searchable(true)
                    .soft_wrap(true)
            }),
            drafts: HashMap::new(),
            drawn: true,
            html_source: false,
            #[cfg(target_os = "macos")]
            html_view: None,
            raw_table: false,
            pdf_page: 0,
            wrap: true,
            beside_device: false,
            split_keyboard: false,
            lines: None,
            note,
        }
    }
}

/// Reconstruct the prior text of a single deleted file from its unified diff patch.
fn deleted_file_text(patch: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    let mut in_hunk = false;
    let mut no_newline = false;
    for raw in patch.lines() {
        if raw.starts_with("@@ ") {
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue;
        }
        if let Some(rest) = raw.strip_prefix('-') {
            lines.push(rest);
            no_newline = false;
        } else if raw == r"\ No newline at end of file" {
            no_newline = true;
        }
    }
    let mut out = lines.join("\n");
    if !lines.is_empty() && !no_newline {
        out.push('\n');
    }
    out
}

/// Whether `full` / `rel_display` was created or modified by an agent in
/// `sess` (`AGENTS.md`: an agent-authored HTML file stays source).
fn session_authored_html(sess: &Session, full: &Path, rel_display: &str) -> bool {
    let matches_path = |p: &Path| {
        if p == full
            || p == Path::new(rel_display)
            || (!rel_display.is_empty() && p.ends_with(rel_display))
        {
            return true;
        }
        !p.is_absolute() && sess.meta.folder.join(p) == full
    };
    if sess
        .total()
        .into_iter()
        .flatten()
        .any(|fd| matches_path(Path::new(&fd.path)))
    {
        return true;
    }
    if sess
        .turns
        .iter()
        .filter_map(|t| t.diff.as_ref())
        .flatten()
        .any(|fd| matches_path(Path::new(&fd.path)))
    {
        return true;
    }
    let file_name = full
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    sess.tools().any(|t| {
        if t.call.content.iter().any(|c| match c {
            ToolCallContent::Diff(d) => matches_path(&d.path),
            _ => false,
        }) {
            return true;
        }
        let non_read = !matches!(
            t.call.kind,
            ToolKind::Read | ToolKind::Search | ToolKind::Fetch | ToolKind::Think
        );
        if non_read && t.call.locations.iter().any(|l| matches_path(&l.path)) {
            return true;
        }
        if non_read && let Some(obj) = t.call.raw_input.as_ref().and_then(|v| v.as_object()) {
            for k in [
                "file_path",
                "path",
                "TargetFile",
                "Path",
                "destination",
                "to",
            ] {
                if let Some(val) = obj.get(k).and_then(|v| v.as_str())
                    && matches_path(Path::new(val))
                {
                    return true;
                }
            }
        }
        if t.call.kind == ToolKind::Execute {
            let cmd = t.command_line();
            let names_target = (!rel_display.is_empty() && cmd.contains(rel_display))
                || (!file_name.is_empty() && cmd.contains(file_name));
            let writes = cmd.contains('>')
                || cmd.contains("tee ")
                || cmd.contains("cp ")
                || cmd.contains("mv ")
                || cmd.contains("touch ")
                || cmd.contains("write");
            if names_target && writes {
                return true;
            }
        }
        false
    })
}

/// Clamp a byte offset into `text` down to a valid UTF-8 character boundary.
fn clamp_char_boundary(text: &str, mut at: usize) -> usize {
    at = at.min(text.len());
    while at > 0 && !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// 1-based inclusive `(from, to)` line span for a byte selection `range` in `text`.
fn selected_line_span(text: &str, range: std::ops::Range<usize>) -> (usize, usize) {
    let start = clamp_char_boundary(text, range.start);
    let raw_end = clamp_char_boundary(text, range.end).max(start);
    let end = if raw_end > start && text[..raw_end].ends_with('\n') {
        clamp_char_boundary(text, raw_end - 1).max(start)
    } else {
        raw_end
    };
    let from = (text[..start].matches('\n').count() + 1).max(1);
    let to = (text[..end].matches('\n').count() + 1).max(from);
    (from, to)
}

/// Safe 1-based line slice `(from, to, lines)` from `text`.
fn quoted_line_slice(text: &str, from: usize, to: usize) -> (usize, usize, Vec<&str>) {
    let safe_from = from.max(1);
    let safe_to = to.max(safe_from);
    let lines = text
        .lines()
        .skip(safe_from - 1)
        .take(safe_to - safe_from + 1)
        .collect();
    (safe_from, safe_to, lines)
}

/// Format a byte count cleanly (`4 KB`, `2.1 MB`).
fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        let tenths = (bytes * 10) / (1024 * 1024);
        format!("{}.{} MB", tenths / 10, tenths % 10)
    } else {
        format!("{} KB", bytes.div_ceil(1024).max(1))
    }
}

/// Parse `#RGB` or `#RRGGBB` into `gpui::Hsla` for CSV color swatches.
fn parse_hex_color(s: &str) -> Option<gpui::Hsla> {
    let hex = s.trim().strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    let val = match hex.len() {
        3 => {
            let r = u32::from_str_radix(&hex[0..1], 16).ok()?;
            let g = u32::from_str_radix(&hex[1..2], 16).ok()?;
            let b = u32::from_str_radix(&hex[2..3], 16).ok()?;
            (r * 17) << 16 | (g * 17) << 8 | (b * 17)
        }
        6 => u32::from_str_radix(hex, 16).ok()?,
        _ => return None,
    };
    Some(rgb(val).into())
}

/// Intermediate folder builder for `FileNode` trees.
#[derive(Default)]
struct BrowserDir {
    dirs: BTreeMap<String, BrowserDir>,
    files: Vec<(String, String, Option<FileStatus>)>,
}

fn build_file_nodes(paths: &[String], statuses: &BTreeMap<String, FileStatus>) -> Vec<FileNode> {
    fn emit(dir: BrowserDir, prefix: &str, depth: usize) -> Vec<FileNode> {
        let mut out = Vec::new();
        for (name, sub) in dir.dirs {
            let path = if prefix.is_empty() {
                name.clone()
            } else {
                format!("{prefix}/{name}")
            };
            let children = emit(sub, &path, depth + 1);
            out.push(FileNode::dir(path, name, children).open(depth == 0));
        }
        for (path, name, status) in dir.files {
            let mut node = FileNode::file(path, name);
            if let Some(st) = status {
                node = node.status(st);
            }
            out.push(node);
        }
        out
    }

    let mut root = BrowserDir::default();
    for path in paths {
        let parts: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
        let Some((&name, parents)) = parts.split_last() else {
            continue;
        };
        let mut cur = &mut root;
        for seg in parents {
            cur = cur.dirs.entry((*seg).to_owned()).or_default();
        }
        cur.files
            .push((path.clone(), name.to_owned(), statuses.get(path).copied()));
    }
    emit(root, "", 0)
}

/// Intermediate folder builder for `.zip` `TreeTableRow` trees.
#[derive(Default)]
struct ZipDir {
    dirs: BTreeMap<String, ZipDir>,
    files: Vec<(String, String, u64)>,
    bytes: u64,
}

fn build_zip_rows(entries: &[ZipEntry]) -> Vec<TreeTableRow> {
    fn emit(dir: ZipDir, prefix: &str, depth: usize) -> Vec<TreeTableRow> {
        let mut out = Vec::new();
        for (name, sub) in dir.dirs {
            let id = format!("dir:{prefix}{name}/");
            let total = sub.bytes;
            let children = emit(sub, &format!("{prefix}{name}/"), depth + 1);
            out.push(
                TreeTableRow::new(id)
                    .cell("name", name)
                    .cell("size", format_bytes(total))
                    .open(depth == 0)
                    .children(children),
            );
        }
        for (id, name, bytes) in dir.files {
            out.push(
                TreeTableRow::new(id)
                    .cell("name", name)
                    .cell("size", format_bytes(bytes)),
            );
        }
        out
    }

    let mut root = ZipDir::default();
    for e in entries {
        if e.is_dir {
            continue;
        }
        let parts: Vec<&str> = e.path.split('/').filter(|s| !s.is_empty()).collect();
        let Some((&name, parents)) = parts.split_last() else {
            continue;
        };
        let mut cur = &mut root;
        cur.bytes += e.bytes;
        for seg in parents {
            cur = cur.dirs.entry((*seg).to_owned()).or_default();
            cur.bytes += e.bytes;
        }
        cur.files
            .push((format!("file:{}", e.path), name.to_owned(), e.bytes));
    }
    emit(root, "", 0)
}

/// `.fv-bar`: 36px `Layer01` viewer header bar (`padding: 0 4px 0 12px`, `border-b-1`).
fn fv_bar(faces: &Faces, icon: impl Into<Icon>, name: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .min_h(px(36.))
        .pl(px(12.))
        .pr(px(4.))
        .bg(theme::role(ColorRole::Layer01))
        .border_b_1()
        .border_color(theme::role(ColorRole::BorderSubtle01))
        .child(
            icon.into()
                .size_length(px(16.))
                .color(theme::role(ColorRole::IconSecondary)),
        )
        .child(
            ui::mono(faces, name)
                .flex_none()
                .type_style(TypeStyle::Code01)
                .text_color(theme::role(ColorRole::TextPrimary)),
        )
}

/// `.fv-frame`: `Layer01` card with `1px BorderSubtle01`.
fn fv_frame() -> Div {
    div()
        .flex()
        .flex_col()
        .bg(theme::role(ColorRole::Layer01))
        .border_1()
        .border_color(theme::role(ColorRole::BorderSubtle01))
}

impl Desk {
    fn shown_is_unsaved(
        shown: Option<&Shown>,
        raw_table: bool,
        editor: &Entity<EditorState>,
        cx: &App,
    ) -> bool {
        let original = match shown {
            Some(Shown::Text {
                original,
                truncated: false,
                ..
            }) => Some(original.as_str()),
            Some(Shown::Table { raw, .. }) if raw_table => Some(raw.as_str()),
            _ => None,
        };
        original.is_some_and(|was| was != editor.read(cx).value().as_ref())
    }

    /// Whether `full` in `place` has unsaved editor changes (active or stashed).
    pub(super) fn is_file_unsaved(
        &self,
        place: &crate::desk::Place,
        full: &Path,
        cx: &App,
    ) -> bool {
        if self.is_read_only_host(place.host) {
            return false;
        }
        if self.viewer.active_place.as_ref() == Some(place)
            && self.viewer.path.as_deref() == Some(full)
        {
            return Self::shown_is_unsaved(
                self.viewer.shown.as_ref(),
                self.viewer.raw_table,
                &self.viewer.editor,
                cx,
            );
        }
        self.viewer
            .drafts
            .get(&(place.clone(), full.to_path_buf()))
            .is_some_and(|open| {
                Self::shown_is_unsaved(Some(&open.shown), open.raw_table, &open.editor, cx)
            })
    }

    /// Keep the Files tab's listing and the open file's contents in sync.
    pub(crate) fn sync_files(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.session() else { return };
        let folder = crate::desk::Place::folder_of(s);
        let surface = self.surface();
        if surface == Some(Surface::Files) && !self.files.contains_key(&folder) {
            if self.viewer.listed_for.as_ref() != Some(&folder) {
                self.viewer.listed_for = Some(folder.clone());
                self.list_files(&folder);
            }
            return;
        }
        let Some(Surface::File(path)) = surface else {
            return;
        };
        let full = if path.is_absolute() {
            path
        } else {
            folder.folder.join(&path)
        };
        if self.viewer.active_place.as_ref() == Some(&folder)
            && self.viewer.path.as_ref() == Some(&full)
        {
            return;
        }
        if let (Some(prev_place), Some(prev_path)) =
            (self.viewer.active_place.take(), self.viewer.path.take())
        {
            let unsaved = Self::shown_is_unsaved(
                self.viewer.shown.as_ref(),
                self.viewer.raw_table,
                &self.viewer.editor,
                cx,
            );
            if unsaved && let Some(shown) = self.viewer.shown.take() {
                self.viewer.drafts.insert(
                    (prev_place, prev_path),
                    OpenFile {
                        shown,
                        editor: self.viewer.editor.clone(),
                        lines: self.viewer.lines.take(),
                        drawn: self.viewer.drawn,
                        html_source: self.viewer.html_source,
                        raw_table: self.viewer.raw_table,
                        pdf_page: self.viewer.pdf_page,
                    },
                );
            } else {
                self.viewer.drafts.remove(&(prev_place, prev_path));
                self.viewer.shown = None;
                self.viewer.lines = None;
            }
        }
        self.viewer.active_place = Some(folder.clone());
        self.viewer.path = Some(full.clone());
        self.viewer.saving = false;
        if let Some(open) = self.viewer.drafts.remove(&(folder.clone(), full.clone())) {
            self.viewer.shown = Some(open.shown);
            self.viewer.editor = open.editor;
            self.viewer.lines = open.lines;
            self.viewer.drawn = open.drawn;
            self.viewer.html_source = open.html_source;
            self.viewer.raw_table = open.raw_table;
            self.viewer.pdf_page = open.pdf_page;
        } else {
            self.viewer.lines = None;
            self.viewer.drawn = true;
            self.viewer.html_source = false;
            self.viewer.raw_table = false;
            self.viewer.pdf_page = 0;
            self.viewer.shown = None;
            self.read_file(folder.host, full);
        }
    }

    /// Whether `full` was created or modified by an agent in `s` or any sibling
    /// or subagent session sharing `s`'s workspace on `s.host`.
    fn is_agent_authored_html(&self, s: &Session, full: &Path, rel_display: &str) -> bool {
        self.sessions.all.iter().any(|sess| {
            sess.host == s.host
                && (sess.meta.folder == s.meta.folder
                    || full.starts_with(&sess.meta.folder)
                    || s.meta.folder.starts_with(&sess.meta.folder))
                && session_authored_html(sess, full, rel_display)
        })
    }

    /// Keep the open HTML file's `WKWebView` in sync with column visibility and mode.
    #[cfg(target_os = "macos")]
    pub(crate) fn sync_html_view(
        &mut self,
        drawn: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active_html = if drawn
            && !self.preview_policy_disabled()
            && !self.viewer.html_source
            && let Some(Surface::File(p)) = self.surface()
            && let Some(s) = self.session()
            && s.host == crate::hub::Host::HERE
            && matches!(self.viewer.shown, Some(Shown::Text { .. }))
        {
            let full = if p.is_absolute() {
                p
            } else {
                s.meta.folder.join(&p)
            };
            let is_html = full
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"));
            let rel_display = full
                .strip_prefix(&s.meta.folder)
                .map_or_else(|_| Desk::shown(&full), |rel| rel.display().to_string());
            (is_html && !self.is_agent_authored_html(s, &full, &rel_display)).then_some(full)
        } else {
            None
        };

        let Some(full) = active_html else {
            if let Some((_, view)) = &self.viewer.html_view
                && view.read(cx).visible()
            {
                let _ = view.read(cx).set_visible(false);
            }
            return;
        };

        if let Some((path, view)) = &self.viewer.html_view {
            if path == &full {
                if !view.read(cx).visible() {
                    let _ = view.read(cx).set_visible(true);
                }
                return;
            }
            self.viewer.html_view = None;
        }

        let desk = cx.entity();
        window.defer(cx, move |window, cx| {
            desk.update(cx, |d, cx| {
                if d.viewer.html_view.is_some() {
                    return;
                }
                let Ok(url) = url::Url::from_file_path(&full) else {
                    return;
                };
                let opened = url.as_str().to_owned();
                let opened_rule = opened.clone();
                let builder = wry::WebViewBuilder::new()
                    .with_url(&opened)
                    .with_navigation_handler(move |to| {
                        crate::aside::rules::may_go(&opened_rule, &to)
                    })
                    .with_new_window_req_handler(|_, _| wry::NewWindowResponse::Deny)
                    .with_download_started_handler(|_, _| false);
                if let Ok(view) = WebView::build(builder, window, cx) {
                    let entity = cx.new(|_| view);
                    d.viewer.html_view = Some((full, entity));
                    cx.notify();
                }
            });
        });
    }

    /// A file read: shown, its text in a dedicated editor with its syntax.
    pub(crate) fn file_read(
        &mut self,
        path: &Path,
        body: Result<Box<Body>, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.viewer.path.as_deref() != Some(path) {
            return;
        }
        let keep_editor = std::mem::take(&mut self.viewer.saving)
            && matches!(
                self.viewer.shown,
                Some(Shown::Text { .. } | Shown::Table { .. })
            );
        let wrap = self.viewer.wrap;
        let make_editor =
            |text: &str, soft_wrap: bool, window: &mut Window, cx: &mut Context<Self>| {
                let language = path
                    .extension()
                    .map_or_else(|| "text".to_owned(), |e| e.to_string_lossy().into_owned());
                let editor = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .line_number(true)
                        .searchable(true)
                        .soft_wrap(soft_wrap)
                });
                editor.update(cx, |e, cx| {
                    e.set_highlighter(language, cx);
                    e.set_value(text, window, cx);
                });
                editor
            };
        let mut next_editor = None;
        let shown = match body.map(|b| *b) {
            Ok(Body::Text {
                text,
                total_bytes,
                truncated,
                minified,
            }) => {
                next_editor =
                    (!keep_editor).then(|| make_editor(&text, wrap && !minified, window, cx));
                Shown::Text {
                    original: text,
                    total_bytes,
                    truncated,
                    minified,
                }
            }
            Ok(Body::Table {
                headers,
                rows,
                total_rows,
                raw,
            }) => {
                next_editor = (!keep_editor).then(|| make_editor(&raw, wrap, window, cx));
                Shown::Table {
                    headers,
                    rows,
                    total_rows,
                    raw,
                }
            }
            Ok(Body::Archive { bytes, entries }) => Shown::Archive { bytes, entries },
            Ok(Body::Image {
                mut width,
                mut height,
                bytes,
                mime,
                data,
            }) => {
                use crate::session::Format;
                let fmt = match Format::of(&mime) {
                    Some(Format::Jpeg) => ImageFormat::Jpeg,
                    Some(Format::Gif) => ImageFormat::Gif,
                    Some(Format::Webp) => ImageFormat::Webp,
                    Some(Format::Svg) => ImageFormat::Svg,
                    Some(Format::Bmp) => ImageFormat::Bmp,
                    Some(Format::Tiff) => ImageFormat::Tiff,
                    Some(Format::Ico) => ImageFormat::Ico,
                    Some(Format::Png) | None => {
                        ImageFormat::from_mime_type(&mime).unwrap_or(ImageFormat::Png)
                    }
                };
                if fmt == ImageFormat::Svg && (width == 0 || height == 0) {
                    let (sw, sh) = std::str::from_utf8(&data)
                        .ok()
                        .and_then(crate::figures::size)
                        .unwrap_or((512., 512.));
                    width = (sw.round().max(1.)) as u32;
                    height = (sh.round().max(1.)) as u32;
                }
                Shown::Image {
                    width,
                    height,
                    bytes,
                    image: Arc::new(gpui::Image::from_bytes(fmt, data)),
                }
            }
            Ok(Body::Media { audio, bytes }) => Shown::Media { audio, bytes },
            Ok(Body::Pdf { pages, of }) => Shown::Pages(
                pages
                    .into_iter()
                    .map(|png| Arc::new(gpui::Image::from_bytes(ImageFormat::Png, png)))
                    .collect(),
                of,
            ),
            Ok(Body::Binary(_)) => Shown::Binary,
            Err(_) if keep_editor => return,
            Err(e) => Shown::Trouble(e),
        };
        if let Some(editor) = next_editor {
            self.viewer.editor = editor;
        }
        #[cfg(target_os = "macos")]
        if self
            .viewer
            .html_view
            .as_ref()
            .is_some_and(|(p, _)| p == path)
        {
            self.viewer.html_view = None;
        }
        self.viewer.shown = Some(shown);
        cx.notify();
    }

    /// Begin a comment on the lines chosen in the file read, or cancel it.
    fn begin_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.viewer.lines.take().is_some() {
            cx.notify();
            return;
        }
        if !self.can_write_in_thread() {
            return;
        }
        let editor = self.viewer.editor.read(cx);
        let (text, range) = (editor.value(), editor.selected_range());
        self.viewer.lines = Some(selected_line_span(&text, range));
        self.viewer.note.update(cx, |i, cx| {
            i.set_value("", window, cx);
            window.focus(&gpui::Focusable::focus_handle(&*i, cx), cx);
        });
        cx.notify();
    }

    /// Attach the chosen line-range comment to the composer.
    fn comment_lines(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_write_in_thread() {
            self.viewer.lines = None;
            cx.notify();
            return;
        }
        let said = self.viewer.note.read(cx).value().trim().to_owned();
        let (Some((from, to)), Some(path)) = (self.viewer.lines.take(), self.viewer.path.clone())
        else {
            return;
        };
        let path = (self.session())
            .and_then(|s| path.strip_prefix(&s.meta.folder).ok())
            .map_or_else(|| path.clone(), Path::to_path_buf);
        let value = self.viewer.editor.read(cx).value().to_string();
        let (from, to, quoted) = quoted_line_slice(&value, from, to);
        let place = if from == to {
            format!("{}:{from}", path.display())
        } else {
            format!("{}:{from}-{to}", path.display())
        };
        let text = format!("{place} \u{2014} {said}\n\n```\n{}\n```", quoted.join("\n"));
        self.add_context(crate::session::Context::Review, &text, window, cx);
    }

    /// The `Files` tab: `u0ui::t3::workspace::FileBrowserPanel` with file-type
    /// glyphs and git status badges.
    pub(super) fn files_tab(&self, _faces: &Faces, s: &Session, cx: &mut Context<Self>) -> Div {
        let folder = crate::desk::Place::folder_of(s);
        let listed = self.files.get(&folder);
        let has_git = s.checkpoints();
        let loading = listed.is_none() && has_git;

        let mut statuses = BTreeMap::new();
        if let Some(diffs) = s.total() {
            for f in diffs {
                statuses.insert(f.path.clone(), file_status_of(f));
            }
        }
        let tree = listed
            .map(|paths| build_file_nodes(paths, &statuses))
            .unwrap_or_default();

        let selected = self
            .viewer
            .path
            .as_ref()
            .and_then(|p| p.strip_prefix(&s.meta.folder).ok())
            .map(|p| SharedString::from(p.to_string_lossy().into_owned()));

        let (d_sel, d_ref) = (cx.entity(), cx.entity());
        let texts = FileBrowserTexts {
            search: crate::tr("Search files"),
            refresh: crate::tr("Refresh files"),
            loading: crate::tr("Loading files…"),
            empty: if has_git {
                crate::tr("No matching files.")
            } else {
                crate::tr("The project's files show here in a git repository.")
            },
        };

        let mut panel = FileBrowserPanel::new(
            SharedString::from(format!("files-browser-{}-{}", s.key, usize::from(!loading))),
            tree,
        )
        .loading(loading)
        .texts(texts)
        .on_select(move |path, _, cx| {
            let p = PathBuf::from(path.as_ref());
            d_sel.update(cx, |this, cx| this.open_surface(Surface::File(p), cx));
        })
        .on_refresh(move |_, cx| {
            let f = folder.clone();
            d_ref.update(cx, |this, cx| {
                this.files.remove(&f);
                this.viewer.listed_for = None;
                cx.notify();
            });
        });
        if let Some(sel) = selected {
            panel = panel.selected(sel);
        }

        div().flex().flex_col().flex_1().min_h(px(0.)).child(panel)
    }

    /// A file's tab (`FileViewers` & `FilesDevices`): `FileBreadcrumbs` + status
    /// header, optional outside-workspace `Alert`, and type-specific native viewer.
    #[allow(
        clippy::too_many_lines,
        reason = "dispatches the header bar and each native file viewer variant in one cohesive view"
    )]
    pub(super) fn file_tab(
        &self,
        faces: &Faces,
        s: &Session,
        path: &Path,
        cx: &mut Context<Self>,
    ) -> Div {
        let full = if path.is_absolute() {
            path.to_path_buf()
        } else {
            s.meta.folder.join(path)
        };
        let outside = !full.starts_with(&s.meta.folder);
        // A file on another server is not at this path on this Mac: what
        // hands it to this Mac's apps or Finder is not offered.
        let here = s.host == crate::hub::Host::HERE;
        let rel_display = full
            .strip_prefix(&s.meta.folder)
            .map_or_else(|_| Desk::shown(&full), |p| p.display().to_string());
        let file_name = full
            .file_name()
            .map_or_else(|| rel_display.clone(), |n| n.to_string_lossy().into_owned());
        let project_name = s.meta.project.file_name().map_or_else(
            || Desk::shown(&s.meta.project),
            |n| n.to_string_lossy().into_owned(),
        );

        let ext = full
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        let mermaid = matches!(ext.as_str(), "mmd" | "mermaid");
        let markdown = mermaid || matches!(ext.as_str(), "md" | "markdown");
        let is_html = matches!(ext.as_str(), "html" | "htm");

        let guest = self.is_read_only_host(s.host);
        let readonly_editor = outside || guest;
        let value = self.viewer.editor.read(cx).value().to_string();
        let editable = if guest {
            None
        } else {
            match &self.viewer.shown {
                Some(Shown::Text {
                    original,
                    truncated: false,
                    ..
                }) if !outside => Some(original.clone()),
                Some(Shown::Table { raw, .. }) if self.viewer.raw_table && !outside => {
                    Some(raw.clone())
                }
                _ => None,
            }
        };
        let changed = editable.as_ref().is_some_and(|was| *was != value);
        let has_own_bar = matches!(&self.viewer.shown, Some(Shown::Text { .. }) if markdown || is_html)
            || matches!(
                &self.viewer.shown,
                Some(
                    Shown::Table { .. }
                        | Shown::Archive { .. }
                        | Shown::Image { .. }
                        | Shown::Pages(..)
                )
            );

        let desk = cx.entity();
        let save_host = s.host;
        let save_folder = s.meta.folder.clone();
        let (edit_p, reveal_p, saved_p) = (full.clone(), full.clone(), full.clone());
        let (d_crumb, d_comment, d_wrap, d_edit, d_save, d_dev) = (
            desk.clone(),
            desk.clone(),
            desk.clone(),
            desk.clone(),
            desk.clone(),
            desk.clone(),
        );

        let crumbs = FileBreadcrumbs::new(
            SharedString::from(format!("file-crumbs-{rel_display}")),
            rel_display.clone(),
        )
        .label(crate::tr("Path"))
        .on_select(move |_, _, cx| {
            d_crumb.update(cx, |this, cx| this.open_surface(Surface::Files, cx));
        });

        let has_text_editor = matches!(
            &self.viewer.shown,
            Some(Shown::Text {
                truncated: false,
                ..
            })
        ) || matches!(&self.viewer.shown, Some(Shown::Table { .. }) if self.viewer.raw_table);
        let showing_lines = has_text_editor && !(markdown && self.viewer.drawn);
        let save_badge = |id_prefix: &'static str| {
            let save_label = crate::tr_with("Save %{name}", &[("name", &file_name)]);
            let saved_p = saved_p.clone();
            let d_save = d_save.clone();
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .gap(px(6.))
                        .child(
                            div()
                                .size(px(8.))
                                .rounded_full()
                                .bg(theme::role(ColorRole::SupportWarning)),
                        )
                        .child(
                            ui::text(faces, crate::tr("Unsaved"))
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary)),
                        ),
                )
                .child(
                    Button::new(id_prefix, save_label)
                        .variant(ButtonVariant::Primary)
                        .size(ButtonSize::Sm)
                        .on_click({
                            let save_folder = save_folder.clone();
                            move |_, _, cx| {
                                let p = saved_p.clone();
                                let folder = Some(save_folder.clone());
                                d_save.update(cx, |this, cx| {
                                    let text = this.viewer.editor.read(cx).value().to_string();
                                    this.viewer.saving = true;
                                    this.call(
                                        save_host,
                                        Call::WriteFile {
                                            path: p,
                                            text,
                                            read_back: true,
                                            folder,
                                        },
                                    );
                                    cx.notify();
                                });
                            }
                        }),
                )
        };

        let mut more_items = Vec::new();
        if showing_lines {
            if !self.session_shut(s) {
                more_items.push(
                    MenuItem::item(crate::tr("Comment on the lines chosen"))
                        .icon(CarbonIcon::Chat)
                        .on_select(move |window, cx| {
                            d_comment.update(cx, |this, cx| this.begin_lines(window, cx));
                        }),
                );
            }
            let mut wrap_item =
                MenuItem::item(crate::tr("Wrap long lines")).icon(CarbonIcon::ArrowRight);
            if self.viewer.wrap {
                wrap_item = wrap_item.shortcut("✓");
            }
            more_items.push(wrap_item.on_select(move |window, cx| {
                d_wrap.update(cx, |this, cx| {
                    this.viewer.wrap = !this.viewer.wrap;
                    let w = this.viewer.wrap;
                    this.viewer
                        .editor
                        .update(cx, |e, cx| e.set_soft_wrap(w, window, cx));
                });
            }));
        }
        if has_text_editor {
            let copy_val = value.clone();
            more_items.push(
                MenuItem::item(crate::tr("Copy what it holds"))
                    .icon(CarbonIcon::Copy)
                    .on_select(move |_, cx| {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(copy_val.clone()));
                    }),
            );
        }
        if !more_items.is_empty() {
            more_items.push(MenuItem::divider());
        }
        more_items.push(
            MenuItem::item(crate::tr("Open in your editor"))
                .icon(CarbonIcon::Edit)
                .disabled(!here)
                .on_select(move |_, cx| {
                    let p = edit_p.clone();
                    d_edit.update(cx, |this, _| this.edit(p, None));
                }),
        );
        more_items.push(
            MenuItem::item(crate::tr("Reveal in Finder"))
                .icon(CarbonIcon::FolderOpen)
                .disabled(!here)
                .on_select(move |_, cx| cx.reveal_path(&reveal_p)),
        );
        if !guest && self.settings_on(s.host).use_devices {
            more_items.push(MenuItem::divider());
            more_items.push(
                MenuItem::item(if self.viewer.beside_device {
                    crate::tr("Close device pane")
                } else {
                    crate::tr("Show device beside file")
                })
                .icon(CarbonIcon::Mobile)
                .on_select(move |_, cx| {
                    d_dev.update(cx, |this, cx| {
                        this.viewer.beside_device = !this.viewer.beside_device;
                        if this.viewer.beside_device
                            && !this.panes.whole
                            && this.settings.right < 720
                            && !this.setting_locked_on(crate::hub::Host::HERE, &["right"])
                        {
                            this.settings.right = 740;
                            this.save_settings();
                        }
                        this.watch_device();
                        cx.notify();
                    });
                }),
            );
        }

        let more_menu = DropdownMenu::new("file-more-menu")
            .kind(DropdownMenuKind::Ghost)
            .size(DropdownMenuSize::Sm)
            .overflow_label(crate::tr("More actions"))
            .overflow_icon(CarbonIcon::OverflowMenuHorizontal)
            .items(more_items);

        // `FilesDevices`: single 36px `.fd-ed-bar` with breadcrumbs + status/save + More.
        let head = (!has_own_bar).then(|| {
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .h(px(36.))
                .pl(px(16.))
                .pr(px(4.))
                .bg(theme::role(ColorRole::Background))
                .border_b_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(div().flex_1().min_w(px(0.)).overflow_hidden().child(crumbs))
                .when(changed, |d| d.child(save_badge("file-save")))
                .when(!changed && editable.is_some() && !outside, |d| {
                    d.child(
                        ui::text(faces, crate::tr("Saved"))
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextHelper)),
                    )
                })
                .child(more_menu)
        });

        let outside_banner = outside.then(|| {
            let d_copy = desk.clone();
            let from_p = full.clone();
            let to_rel = PathBuf::from(&file_name);
            let to_p = s.meta.folder.join(&to_rel);
            let host = s.host;
            let place = crate::desk::Place::folder_of(s);
            let body_text = crate::tr_with(
                "%{path} is read only here, and the agent can read it. To let the agent edit it, copy it into the project.",
                &[("path", &rel_display)],
            );
            let mut alert = crate::ui::alert("file-outside-alert", AlertVariant::Warning)
                .title(crate::tr_with(
                    "Outside %{project}",
                    &[("project", &project_name)],
                ))
                .words(body_text);
            if !guest {
                alert = alert.action(
                    u0ui::components::alert::AlertAction::new(crate::tr_with(
                        "Copy into %{project}…",
                        &[("project", &project_name)],
                    ))
                    .on_click(move |_, cx| {
                        let (from, to, rel, place) =
                            (from_p.clone(), to_p.clone(), to_rel.clone(), place.clone());
                        d_copy.update(cx, |this, cx| {
                            let folder = Some(place.folder.clone());
                            this.viewer.active_place = Some(place);
                            this.viewer.path = Some(to.clone());
                            this.viewer.shown = None;
                            this.open_surface(Surface::File(rel), cx);
                            this.call(host, Call::CopyFile { from, to, folder });
                        });
                    }),
                );
            }
            div()
                .flex_none()
                .p(px(12.))
                .border_b_1()
                .border_color(theme::role(ColorRole::BorderSubtle01))
                .child(alert)
        });

        let body: AnyElement = match &self.viewer.shown {
            None => div()
                .p(px(16.))
                .child(
                    FileSurfaceState::new("file-reading", FileSurfaceKind::Loading)
                        .loading_title(crate::tr("Reading…")),
                )
                .into_any_element(),

            Some(Shown::Text { .. }) if markdown => {
                let d_md = desk.clone();
                let mode = if self.viewer.drawn {
                    "preview"
                } else {
                    "source"
                };
                let switcher = ToggleGroup::new("file-md-mode")
                    .size(ToggleSize::Sm)
                    .value([mode])
                    .item(ToggleGroupItem::new("preview").child(crate::tr("Rendered")))
                    .item(ToggleGroupItem::new("source").child(crate::tr("Source")))
                    .on_value_change(move |vals, window, cx| {
                        let preview = vals.first().is_some_and(|v| v.as_ref() == "preview");
                        d_md.update(cx, |this, cx| {
                            this.viewer.drawn = preview;
                            if !preview {
                                let focus =
                                    gpui::Focusable::focus_handle(this.viewer.editor.read(cx), cx);
                                window.focus(&focus, cx);
                            }
                            cx.notify();
                        });
                    });
                let bar = fv_bar(faces, CarbonIcon::Document, rel_display.clone())
                    .child(div().flex_1())
                    .when(changed, |d| d.child(save_badge("md-save")))
                    .child(div().flex_none().w(px(192.)).mr(px(4.)).child(switcher));

                let content: AnyElement = if self.viewer.drawn {
                    let rendered = if mermaid {
                        format!("```mermaid\n{value}\n```")
                    } else {
                        value
                    };
                    div()
                        .id("file-drawn")
                        .flex_1()
                        .min_h(px(0.))
                        .bg(theme::role(ColorRole::Layer01))
                        .child(
                            div()
                                .px(px(24.))
                                .pt(px(20.))
                                .pb(px(24.))
                                .child(markdown::render(faces, "file-drawn", &rendered, cx)),
                        )
                        .overflow_y_scrollbar()
                        .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .bg(theme::role(ColorRole::Background))
                        .child(
                            Editor::new(&self.viewer.editor)
                                .bordered(false)
                                .readonly(readonly_editor)
                                .h_full(),
                        )
                        .into_any_element()
                };

                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .child(bar)
                    .child(content)
                    .into_any_element()
            }

            Some(Shown::Text { total_bytes, .. }) if is_html => {
                let size_str = format_bytes(*total_bytes);
                let picked = full.clone();
                let agent_authored = self.is_agent_authored_html(s, &full, &rel_display);
                let can_render = cfg!(target_os = "macos")
                    && !self.preview_policy_disabled()
                    && !agent_authored
                    && s.host == crate::hub::Host::HERE;
                let sub = if can_render && !self.viewer.html_source {
                    crate::tr_with(
                        "HTML · %{size} · in the system’s web view",
                        &[("size", &size_str)],
                    )
                } else {
                    crate::tr_with("HTML · %{size} · shown as source", &[("size", &size_str)])
                };
                let mut bar = fv_bar(faces, CarbonIcon::Document, rel_display.clone())
                    .child(
                        ui::one_line(
                            ui::text(faces, sub)
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary)),
                        )
                        .flex_1()
                        .min_w(px(0.)),
                    )
                    .when(changed, |d| d.child(save_badge("html-save")))
                    // A page of the thread's folder only.
                    .children(
                        crate::aside::rules::within(&s.meta.folder, &picked.to_string_lossy())
                            .filter(|_| here)
                            .map(|_| {
                                Button::new("html-open-browser", crate::tr("Open in your browser"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Launch)
                                    .on_click(move |_, _, cx| {
                                        crate::aside::rules::yours(&picked, cx);
                                    })
                            }),
                    );
                if can_render {
                    let d_html = desk.clone();
                    let mode = if self.viewer.html_source {
                        "source"
                    } else {
                        "page"
                    };
                    let switcher = ToggleGroup::new("file-html-mode")
                        .size(ToggleSize::Sm)
                        .value([mode])
                        .item(ToggleGroupItem::new("page").child(crate::tr("Page")))
                        .item(ToggleGroupItem::new("source").child(crate::tr("Source")))
                        .on_value_change(move |vals, window, cx| {
                            let src = vals.first().is_some_and(|v| v.as_ref() == "source");
                            d_html.update(cx, |this, cx| {
                                this.viewer.html_source = src;
                                if src {
                                    let focus = gpui::Focusable::focus_handle(
                                        this.viewer.editor.read(cx),
                                        cx,
                                    );
                                    window.focus(&focus, cx);
                                }
                                cx.notify();
                            });
                        });
                    bar = bar.child(div().flex_none().w(px(160.)).mr(px(4.)).child(switcher));
                }

                let content: AnyElement = if can_render && !self.viewer.html_source {
                    #[cfg(target_os = "macos")]
                    let page_slot = self
                        .viewer
                        .html_view
                        .as_ref()
                        .filter(|(p, _)| p == &full)
                        .map(|(_, v)| v.clone());
                    #[cfg(not(target_os = "macos"))]
                    let page_slot: Option<Entity<EditorState>> = None;
                    let page_body = match page_slot {
                        Some(v) => div().flex_1().min_h(px(0.)).child(v).into_any_element(),
                        None => div().flex_1().min_h(px(0.)).into_any_element(),
                    };
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.))
                        .child(page_body)
                        .child(
                            div()
                                .flex_none()
                                .px(px(12.))
                                .py(px(8.))
                                .border_t_1()
                                .border_color(theme::role(ColorRole::BorderSubtle01))
                                .child(
                                    ui::text(
                                        faces,
                                        crate::tr(
                                            "Shown because you opened it. A page an agent writes, or one a tool returns, is never shown here: it stays a file, and opens in your browser.",
                                        ),
                                    )
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary)),
                                ),
                        )
                        .into_any_element()
                } else {
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .child(
                            Editor::new(&self.viewer.editor)
                                .bordered(false)
                                .readonly(readonly_editor)
                                .h_full(),
                        )
                        .into_any_element()
                };

                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .bg(theme::role(ColorRole::Background))
                    .child(bar)
                    .child(content)
                    .into_any_element()
            }

            Some(Shown::Text {
                total_bytes,
                minified,
                truncated,
                ..
            }) if *minified || *truncated => {
                let (total_bytes, minified, truncated) = (*total_bytes, *minified, *truncated);
                let size_str = format_bytes(total_bytes);
                let warn_detail = match (minified, truncated) {
                    (true, true) => crate::tr_with(
                        "%{size}, minified · showing the first 100 KB",
                        &[("size", &size_str)],
                    ),
                    (true, false) => crate::tr_with("%{size}, minified", &[("size", &size_str)]),
                    _ => {
                        crate::tr_with("%{size} · showing the first 100 KB", &[("size", &size_str)])
                    }
                };
                let (d_pretty, d_search) = (desk.clone(), desk.clone());
                let ext_owned = ext.clone();
                let load_path = full.clone();
                let host = s.host;
                let remaining = total_bytes.saturating_sub(100 * 1024);

                let warn = crate::ui::alert("file-trunc-warn", AlertVariant::Warning)
                    .title(file_name.clone())
                    .words(warn_detail);

                let foot = div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(4.))
                    .min_h(px(36.))
                    .pl(px(12.))
                    .pr(px(4.))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_t_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .when(truncated && remaining > 0, |d| {
                        d.child(
                            ui::text(
                                faces,
                                crate::tr_with(
                                    "%{size} not loaded",
                                    &[("size", &format_bytes(remaining))],
                                ),
                            )
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                        )
                    })
                    .child(div().flex_1())
                    .when(minified, |d| {
                        d.child(
                            Button::new("file-pretty", crate::tr("Pretty-print"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, window, cx| {
                                    let ext_c = ext_owned.clone();
                                    d_pretty.update(cx, |this, cx| {
                                        let cur = this.viewer.editor.read(cx).value().to_string();
                                        let pretty = crate::repo::pretty_print(&ext_c, &cur);
                                        this.viewer.editor.update(cx, |e, cx| {
                                            e.set_value(&pretty, window, cx);
                                        });
                                    });
                                }),
                        )
                    })
                    .child(
                        Button::new("file-search-all", crate::tr("Search all lines"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                let p = load_path.clone();
                                d_search.update(cx, |this, cx| {
                                    if truncated {
                                        this.read_file_full(host, p);
                                    }
                                    let focus = gpui::Focusable::focus_handle(
                                        this.viewer.editor.read(cx),
                                        cx,
                                    );
                                    window.focus(&focus, cx);
                                    window.dispatch_action(
                                        Box::new(gpui::component::input::Search),
                                        cx,
                                    );
                                });
                            }),
                    );

                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .bg(theme::role(ColorRole::Background))
                    .child(warn)
                    .child(
                        div().flex_1().min_h(px(0.)).child(
                            Editor::new(&self.viewer.editor)
                                .bordered(false)
                                .readonly(readonly_editor)
                                .h_full(),
                        ),
                    )
                    .child(foot)
                    .into_any_element()
            }

            Some(Shown::Text { .. }) => div()
                .flex_1()
                .min_h(px(0.))
                .bg(theme::role(ColorRole::Background))
                .child(
                    Editor::new(&self.viewer.editor)
                        .bordered(false)
                        .readonly(readonly_editor)
                        .h_full(),
                )
                .into_any_element(),

            Some(Shown::Table {
                headers,
                rows,
                total_rows,
                ..
            }) => {
                let d_tbl = desk.clone();
                let raw_mode = self.viewer.raw_table;
                let dim = crate::tr_with(
                    "%{rows} rows · %{cols} columns",
                    &[("rows", total_rows), ("cols", &headers.len())],
                );
                let bar = fv_bar(faces, Icon::named("table"), file_name.clone())
                    .child(
                        ui::text(faces, dim)
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    )
                    .child(div().flex_1())
                    .when(changed, |d| d.child(save_badge("csv-save")))
                    .child(
                        Button::new(
                            "csv-toggle-raw",
                            if raw_mode {
                                crate::tr("Show as table")
                            } else {
                                crate::tr("Open as text")
                            },
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, window, cx| {
                            d_tbl.update(cx, |this, cx| {
                                this.viewer.raw_table = !this.viewer.raw_table;
                                if this.viewer.raw_table {
                                    let focus = gpui::Focusable::focus_handle(
                                        this.viewer.editor.read(cx),
                                        cx,
                                    );
                                    window.focus(&focus, cx);
                                }
                                cx.notify();
                            });
                        }),
                    );

                if raw_mode {
                    div()
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.))
                        .bg(theme::role(ColorRole::Background))
                        .child(bar)
                        .child(
                            div().flex_1().min_h(px(0.)).child(
                                Editor::new(&self.viewer.editor)
                                    .bordered(false)
                                    .readonly(readonly_editor)
                                    .h_full(),
                            ),
                        )
                        .into_any_element()
                } else {
                    let faces_cell = faces.clone();
                    let cols: Vec<DataTableColumn> = headers
                        .iter()
                        .enumerate()
                        .map(|(ci, h)| {
                            let key = format!("c{ci}");
                            let f = faces_cell.clone();
                            DataTableColumn::new(key, h.clone()).render(move |val, _| {
                                let swatch = parse_hex_color(val).map(|fill| {
                                    div()
                                        .flex_none()
                                        .size(px(12.))
                                        .bg(fill)
                                        .border_1()
                                        .border_color(gpui::hsla(0., 0., 0.55, 0.6))
                                });
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .children(swatch)
                                    .child(
                                        ui::mono(&f, val.clone())
                                            .type_style(TypeStyle::Code01)
                                            .text_color(theme::role(ColorRole::TextPrimary)),
                                    )
                                    .into_any_element()
                            })
                        })
                        .collect();
                    let table_rows: Vec<DataTableRow> = rows
                        .iter()
                        .enumerate()
                        .map(|(ri, r)| {
                            let mut row = DataTableRow::new(format!("r{ri}"));
                            for (ci, cell) in r.iter().enumerate() {
                                row = row.cell(format!("c{ci}"), cell.clone());
                            }
                            row
                        })
                        .collect();
                    let table = DataTable::new("file-csv-table")
                        .columns(cols)
                        .rows(table_rows)
                        .size(TableSize::Xs)
                        .search(false)
                        .sortable(false)
                        .page_size(100);
                    div()
                        .id("file-csv-scroll")
                        .flex()
                        .flex_col()
                        .flex_1()
                        .min_h(px(0.))
                        .child(bar)
                        .child(
                            div()
                                .id("file-csv-body")
                                .flex_1()
                                .min_h(px(0.))
                                .child(table)
                                .overflow_y_scrollbar(),
                        )
                        .into_any_element()
                }
            }

            Some(Shown::Archive { bytes, entries }) => {
                let d_zip = desk.clone();
                let archive_p = full.clone();
                let stem = full.file_stem().map_or_else(
                    || "extracted".to_owned(),
                    |s| s.to_string_lossy().into_owned(),
                );
                let target_dir_p = full.parent().unwrap_or(&s.meta.folder).join(stem);
                let host = s.host;
                let folder_place = crate::desk::Place::folder_of(s);
                let file_count = entries.iter().filter(|e| !e.is_dir).count();
                let dim = crate::tr_with(
                    "%{n} files · %{size}",
                    &[("n", &file_count), ("size", &format_bytes(*bytes))],
                );
                let bar = fv_bar(faces, CarbonIcon::Archive, file_name.clone())
                    .child(
                        ui::text(faces, dim)
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary)),
                    )
                    .child(div().flex_1())
                    .when(!guest && !outside, |d| {
                        d.child(
                            Button::new("zip-extract", crate::tr("Extract…"))
                                .variant(ButtonVariant::Ghost)
                                .size(ButtonSize::Sm)
                                .icon(CarbonIcon::FolderOpen)
                                .on_click(move |_, _, cx| {
                                    let (archive, target_dir, f) = (
                                        archive_p.clone(),
                                        target_dir_p.clone(),
                                        folder_place.clone(),
                                    );
                                    d_zip.update(cx, |this, _| {
                                        this.call(
                                            host,
                                            Call::ExtractArchive {
                                                archive,
                                                dest: target_dir,
                                                folder: Some(f.folder),
                                            },
                                        );
                                    });
                                }),
                        )
                    });
                let cols = [
                    TreeTableColumn::new("name", crate::tr("Name")),
                    TreeTableColumn::new("size", crate::tr("Size"))
                        .width(6.)
                        .align(CellAlign::End),
                ];
                let tree_rows = build_zip_rows(entries);
                let tree = TreeTable::new("file-zip-tree", cols, tree_rows)
                    .label(file_name.clone())
                    .toggle_labels(crate::tr("Expand"), crate::tr("Collapse"));
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .child(bar)
                    .child(
                        div()
                            .id("file-zip-scroll")
                            .flex_1()
                            .min_h(px(0.))
                            .child(tree)
                            .overflow_y_scrollbar(),
                    )
                    .into_any_element()
            }

            Some(Shown::Image {
                width,
                height,
                bytes,
                image,
            }) => {
                let size_str = format_bytes(*bytes);
                let meta = if *width > 0 && *height > 0 {
                    format!("{width} \u{00d7} {height} \u{00b7} {size_str}")
                } else {
                    size_str
                };
                let texts = ImageViewerTexts {
                    zoom_out: crate::tr("Zoom out"),
                    zoom_in: crate::tr("Zoom in"),
                    toggle_fit: crate::tr("Toggle fit / actual size"),
                    fit: crate::tr("Fit"),
                    actual: "100%".into(),
                    background: crate::tr("Toggle background"),
                    dimensions: std::rc::Rc::new(|w, h| format!("{w}×{h}").into()),
                };
                let viewer = ImageViewer::new("file-image-viewer", file_name.clone())
                    .src(gpui::ImageSource::Image(image.clone()))
                    .dimensions(*width, *height)
                    .meta(meta)
                    .fill(true)
                    .fit_toggle(true)
                    .bare_stage(true)
                    .texts(texts);
                div()
                    .id("file-image")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .p(px(12.))
                    .child(fv_frame().flex_1().min_h(px(0.)).child(viewer))
                    .into_any_element()
            }

            Some(Shown::Media { audio, bytes }) => {
                let is_audio = *audio;
                let picked = full.clone();
                let media_meta = if ext.is_empty() {
                    format_bytes(*bytes)
                } else {
                    format!(
                        "{} \u{00b7} {}",
                        ext.to_ascii_uppercase(),
                        format_bytes(*bytes)
                    )
                };
                let can_open = here
                    && crate::aside::rules::within(&s.meta.folder, &picked.to_string_lossy())
                        .is_some();
                let card = fv_frame()
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(8.))
                            .min_h(px(36.))
                            .pl(px(12.))
                            .pr(px(4.))
                            .py(px(2.))
                            .border_b_1()
                            .border_color(theme::role(ColorRole::BorderSubtle01))
                            .child(
                                (if is_audio {
                                    Icon::named("music_note")
                                } else {
                                    Icon::carbon(CarbonIcon::Video)
                                })
                                .size_length(px(16.))
                                .color(theme::role(ColorRole::IconSecondary)),
                            )
                            .child(
                                ui::mono(faces, file_name.clone())
                                    .type_style(TypeStyle::Code01)
                                    .text_color(theme::role(ColorRole::TextPrimary)),
                            )
                            .child(
                                ui::mono(faces, media_meta)
                                    .type_style(TypeStyle::Code01)
                                    .text_color(theme::role(ColorRole::TextSecondary)),
                            )
                            .child(div().flex_1())
                            .child(
                                Button::new("media-open", crate::tr("Open with the system player"))
                                    .variant(ButtonVariant::Ghost)
                                    .size(ButtonSize::Sm)
                                    .icon(CarbonIcon::Launch)
                                    .disabled(!can_open)
                                    .on_click(move |_, _, cx| {
                                        crate::aside::rules::yours(&picked, cx);
                                    }),
                            ),
                    )
                    .child(
                        ui::text(
                            faces,
                            if is_audio {
                                crate::tr("u0 plays no audio itself.")
                            } else {
                                crate::tr("u0 plays no video itself.")
                            },
                        )
                        .px(px(12.))
                        .pt(px(8.))
                        .pb(px(10.))
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary)),
                    );
                div().p(px(12.)).child(card).into_any_element()
            }

            Some(Shown::Pages(pages, of)) => {
                let d_pdf = desk.clone();
                let pages_arc = pages.clone();
                let thumbs_arc = pages.clone();
                let (picked_bar, picked_page) = (full.clone(), full.clone());
                let can_open = here
                    && crate::aside::rules::within(&s.meta.folder, &full.to_string_lossy())
                        .is_some();
                let total = (*of).max(1) as u32;
                let cur_page = ((self.viewer.pdf_page + 1) as u32).clamp(1, total);
                let texts = PdfViewerTexts {
                    previous: crate::tr("Previous page"),
                    next: crate::tr("Next page"),
                    zoom_out: crate::tr("Zoom out"),
                    zoom_in: crate::tr("Zoom in"),
                    page: Rc::new(|n| crate::tr_with("Page %{n}", &[("n", &n)])),
                };
                let faces_pdf = faces.clone();
                let mut viewer = PdfViewer::new("file-pdf-viewer", file_name.clone(), total)
                    .page(cur_page)
                    .fill(true)
                    .bare_sheet(true)
                    .texts(texts)
                    .on_page_change(move |n, _, cx| {
                        d_pdf.update(cx, |this, cx| {
                            this.viewer.pdf_page = (n.saturating_sub(1)) as usize;
                            cx.notify();
                        });
                    })
                    .render_thumb(move |n, _, _| {
                        if let Some(page_img) = thumbs_arc.get((n.saturating_sub(1)) as usize) {
                            img(page_img.clone()).size_full().into_any_element()
                        } else {
                            div()
                                .flex()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .bg(theme::role(ColorRole::Layer02))
                                .type_style(TypeStyle::Label01)
                                .text_color(theme::role(ColorRole::TextSecondary))
                                .child(format!("{n}"))
                                .into_any_element()
                        }
                    })
                    .render_page(move |n, _, _| {
                        if let Some(page_img) = pages_arc.get((n.saturating_sub(1)) as usize) {
                            img(page_img.clone()).size_full().into_any_element()
                        } else {
                            let picked = picked_page.clone();
                            div()
                                .flex()
                                .flex_col()
                                .size_full()
                                .items_center()
                                .justify_center()
                                .gap(px(12.))
                                .p(px(16.))
                                .text_center()
                                .child(
                                    ui::text(
                                        &faces_pdf,
                                        crate::tr("Open in default app to read remaining pages."),
                                    )
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary)),
                                )
                                .when(can_open, |d| {
                                    d.child(
                                        Button::new(
                                            SharedString::from(format!("pdf-open-app-{n}")),
                                            crate::tr("Open in default app"),
                                        )
                                        .variant(ButtonVariant::Secondary)
                                        .size(ButtonSize::Sm)
                                        .icon(CarbonIcon::Launch)
                                        .on_click(
                                            move |_, _, cx| {
                                                crate::aside::rules::yours(&picked, cx);
                                            },
                                        ),
                                    )
                                })
                                .into_any_element()
                        }
                    });
                if can_open {
                    viewer = viewer.trailing(
                        Button::new("pdf-open-default", crate::tr("Open in default app"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .icon(CarbonIcon::Launch)
                            .on_click(move |_, _, cx| {
                                crate::aside::rules::yours(&picked_bar, cx);
                            }),
                    );
                }
                div()
                    .id("file-pdf-wrap")
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h(px(0.))
                    .p(px(12.))
                    .child(fv_frame().flex_1().min_h(px(0.)).child(viewer))
                    .into_any_element()
            }

            Some(Shown::Binary) => {
                let picked = full.clone();
                let d_ask = desk.clone();
                let agent_name = self.name_of(&s.meta.agent);
                let mention = format!("@{rel_display} ");
                let mut state = FileSurfaceState::new("file-binary", FileSurfaceKind::Binary)
                    .title(crate::tr_with(
                        "%{name} is a binary file",
                        &[("name", &file_name)],
                    ))
                    .body(crate::tr("u0 can’t show it here."))
                    // Shown in Finder, never opened directly when executable:
                    // a binary may be an executable an agent wrote.
                    .action(
                        Button::new("bin-reveal", crate::tr("Open in default app"))
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .disabled(!here)
                            .on_click(move |_, _, cx| {
                                if crate::aside::rules::only_shown(&picked)
                                    && crate::aside::rules::plain(&picked)
                                {
                                    crate::aside::rules::yours(&picked, cx);
                                } else {
                                    cx.reveal_path(&picked);
                                }
                            }),
                    );
                if !self.session_shut(s) {
                    state = state.action(
                        Button::new(
                            "bin-ask",
                            crate::tr_with("Ask %{name} to inspect it", &[("name", &agent_name)]),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, window, cx| {
                            let m = mention.clone();
                            d_ask.update(cx, |this, cx| {
                                if !this.can_write_in_thread() {
                                    return;
                                }
                                this.panes.whole = false;
                                this.put_line(&m, window, cx);
                                window.focus(
                                    &gpui::Focusable::focus_handle(
                                        this.composer.input.read(cx),
                                        cx,
                                    ),
                                    cx,
                                );
                            });
                        }),
                    );
                }
                div()
                    .p(px(12.))
                    .child(fv_frame().child(state))
                    .into_any_element()
            }

            Some(Shown::Trouble(e)) => {
                let deleted_turn = s.turns.iter().enumerate().rev().find_map(|(i, t)| {
                    let diffs = t.diff.as_ref()?;
                    diffs
                        .iter()
                        .find(|d| d.path == rel_display && file_status_of(d) == FileStatus::Deleted)
                        .map(|d| (i, d.patch.clone()))
                });
                let card = if let Some((turn_ix, patch)) = deleted_turn {
                    let turn_num = turn_ix + 1;
                    let agent_name = self.name_of(&s.meta.agent);
                    let (d_restore, d_diff) = (desk.clone(), desk.clone());
                    let restore_full = full.clone();
                    let restore_place = crate::desk::Place::folder_of(s);
                    let host = s.host;
                    let body_msg = crate::tr_with(
                        "%{agent} removed %{path}. Restore just this file, or see the change in the turn’s diff.",
                        &[("agent", &agent_name), ("path", &rel_display)],
                    );
                    let restored = deleted_file_text(&patch);
                    let mut del_state =
                        FileSurfaceState::new("file-deleted", FileSurfaceKind::Binary)
                            .title(crate::tr_with("Deleted in turn %{n}", &[("n", &turn_num)]))
                            .body(
                                Phrase::marking(&body_msg, &rel_display)
                                    .styled(400, theme::role(ColorRole::TextSecondary)),
                            );
                    if !guest && !outside {
                        del_state = del_state.action(
                            Button::new("del-restore", crate::tr("Restore this file"))
                                .variant(ButtonVariant::Secondary)
                                .size(ButtonSize::Sm)
                                .on_click(move |_, _, cx| {
                                    let p = restore_full.clone();
                                    let place = restore_place.clone();
                                    let text = restored.clone();
                                    d_restore.update(cx, |this, cx| {
                                        this.call(
                                            host,
                                            Call::WriteFile {
                                                path: p,
                                                text,
                                                read_back: true,
                                                folder: Some(place.folder),
                                            },
                                        );
                                        cx.notify();
                                    });
                                }),
                        );
                    }
                    del_state.action(
                        Button::new(
                            "del-diff",
                            crate::tr_with("View turn %{n} diff", &[("n", &turn_num)]),
                        )
                        .variant(ButtonVariant::Ghost)
                        .size(ButtonSize::Sm)
                        .on_click(move |_, _, cx| {
                            d_diff.update(cx, |this, cx| {
                                this.show_changes(Scope::Turn(turn_ix), cx);
                                this.open_surface(Surface::Diff, cx);
                            });
                        }),
                    )
                } else {
                    FileSurfaceState::new("file-trouble", FileSurfaceKind::Failure)
                        .title(crate::tr_with("Couldn't read it: %{e}", &[("e", e)]))
                };
                div()
                    .p(px(12.))
                    .child(fv_frame().child(card))
                    .into_any_element()
            }
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w(px(0.))
            .min_h(px(0.))
            .bg(theme::role(ColorRole::Background))
            .children(head)
            .children(outside_banner)
            .children(self.viewer.lines.map(|(from, to)| {
                div()
                    .flex()
                    .flex_none()
                    .items_center()
                    .gap(px(8.))
                    .px(px(12.))
                    .py(px(6.))
                    .bg(theme::role(ColorRole::Layer01))
                    .border_b_1()
                    .border_color(theme::role(ColorRole::BorderSubtle01))
                    .child(fine(
                        faces,
                        if from == to {
                            crate::tr_with("Line %{from}", &[("from", &from)])
                        } else {
                            crate::tr_with("Lines %{from}–%{to}", &[("from", &from), ("to", &to)])
                        },
                    ))
                    .child(
                        div().flex_1().child(
                            u0ui::components::Input::new("file-line-note", &self.viewer.note)
                                .placeholder(crate::tr("Say what of these lines"))
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        ),
                    )
            }))
            .child(body)
    }

    /// 316px right `Device` split pane beside the file editor (`FilesDevices` board):
    /// `Select` device picker + `Streaming` badge + `Close` button, rounded hardware
    /// frame with interactive touch stream, and `DeviceControlsRail`.
    pub(super) fn device_split_pane(&self, faces: &Faces, cx: &mut Context<Self>) -> Div {
        let desk = cx.entity();
        let found = self
            .sims
            .listed
            .as_ref()
            .map_or(&[][..], |(list, _)| list.as_slice());
        let active = found
            .iter()
            .find(|d| Some(&d.id) == self.sims.on.as_ref())
            .or_else(|| found.first())
            .cloned();

        let select_items: Vec<SelectItem> = if found.is_empty() {
            vec![SelectItem::labeled(
                "none",
                crate::tr("No simulator or emulator"),
            )]
        } else {
            found
                .iter()
                .map(|d| SelectItem::labeled(d.id.clone(), d.name.clone()))
                .collect()
        };
        let selected_val = active
            .as_ref()
            .map_or_else(|| "none".to_owned(), |d| d.id.clone());

        let d_pick = desk.clone();
        let picker = Select::new("fd-device-select")
            .kind(SelectType::Inline)
            .size(FieldSize::Sm)
            .layer(LayerLevel::One)
            .items(select_items)
            .value(Some(selected_val))
            .disabled(found.is_empty())
            .on_value_change(move |val, _, cx| {
                let Some(val) = val.filter(|v| v.as_ref() != "none") else {
                    return;
                };
                d_pick.update(cx, |this, cx| {
                    this.sims.on = Some(val.to_string());
                    this.sims.screen = None;
                    this.sims.screen_raw = None;
                    this.watch_device();
                    cx.notify();
                });
            });

        let streaming = active.as_ref().is_some_and(|d| d.running);
        let badge = if streaming {
            Badge::new(crate::tr("Streaming"))
                .variant(BadgeVariant::Green)
                .size(BadgeSize::Sm)
        } else {
            Badge::new(crate::tr("Shut down"))
                .variant(BadgeVariant::Gray)
                .size(BadgeSize::Sm)
        };

        let d_close = desk.clone();
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(8.))
            .h(px(36.))
            .px(px(4.))
            .border_b_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(div().flex_1().min_w(px(0.)).child(picker))
            .child(div().flex_none().child(badge))
            .child(
                Button::new("fd-device-close", crate::tr("Close device pane"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Close)
                    .icon_only(true)
                    .on_click(move |_, _, cx| {
                        d_close.update(cx, |this, cx| {
                            this.viewer.beside_device = false;
                            cx.notify();
                        });
                    }),
            );

        let screen_frame = self
            .sims
            .screen
            .as_ref()
            .zip(active.as_ref())
            .filter(|((id, ..), d)| *id == d.id && d.running);

        let landscape = screen_frame.is_some_and(|((_, _, (w, h)), _)| *w > *h);
        let (shell_w, shell_h, radius_outer, radius_inner): (f32, f32, f32, f32) = if landscape {
            let h = screen_frame.map_or(160., |((_, _, (w, h)), _)| {
                (280. * (*h as f32 / (*w).max(1) as f32)).clamp(140., 220.)
            });
            (280., h, 22., 17.)
        } else {
            (236., 500., 34., 29.)
        };

        let inner_screen: AnyElement = if let Some(((_, image, (img_w, img_h)), dev)) = screen_frame
        {
            let (img_w, img_h) = (*img_w, *img_h);
            let origin = self.sims.origin.clone();
            let (at, touched, scrolled) = (self.sims.origin.clone(), dev.clone(), dev.clone());
            let host = self.session().map_or(crate::hub::Host::HERE, |s| s.host);
            let (inner_w, inner_h) = ((shell_w - 10.).max(1.), (shell_h - 10.).max(1.));
            let pixel = move |pt: gpui::Point<gpui::Pixels>| {
                let orig = *at.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                let rel = pt - orig;
                let px_x = f32::from(rel.x) * (img_w as f32 / inner_w);
                let px_y = f32::from(rel.y) * (img_h as f32 / inner_h);
                (px_x.max(0.) as u32, px_y.max(0.) as u32)
            };
            div()
                .id("fd-live-screen")
                .relative()
                .size_full()
                .rounded(px(radius_inner))
                .overflow_hidden()
                .bg(theme::role(ColorRole::Background))
                .child(img(image.clone()).size_full())
                .child(
                    gpui::canvas(
                        move |bounds, _, _| {
                            *origin
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner) = bounds.origin;
                        },
                        |_, (), _, _| {},
                    )
                    .absolute()
                    .inset_0(),
                )
                .cursor_pointer()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|this, e: &gpui::MouseDownEvent, _, _| {
                        this.sims.pressed = Some((e.position, Instant::now()));
                    }),
                )
                .on_mouse_up(
                    gpui::MouseButton::Left,
                    cx.listener(move |this, e: &gpui::MouseUpEvent, _, _| {
                        let Some((down, started)) = this.sims.pressed.take() else {
                            return;
                        };
                        let moved = e.position - down;
                        let ((x, y), (to_x, to_y)) = (pixel(down), pixel(e.position));
                        let act = if f32::from(moved.x).hypot(f32::from(moved.y)) > 6. {
                            Act::Swipe { x, y, to_x, to_y }
                        } else if started.elapsed().as_millis() >= 500 {
                            Act::Press { x, y }
                        } else {
                            Act::Tap { x, y }
                        };
                        this.call(
                            host,
                            Call::Device {
                                device: touched.clone(),
                                act,
                            },
                        );
                    }),
                )
                .on_scroll(cx.listener(move |this, e: &gpui::ScrollEvent, _, _| {
                    this.scroll_device_on(host, scrolled.clone(), e);
                }))
                .into_any_element()
        } else {
            let (title, sub) = match &active {
                Some(d) if d.running => (d.name.clone(), crate::tr("Reading its screen…")),
                Some(d) => (d.name.clone(), crate::tr("Shut down")),
                None => (
                    crate::tr("No simulator running").into(),
                    crate::tr("Open Devices to start or install one."),
                ),
            };
            let d_act = desk.clone();
            let dev_start = active.clone().filter(|d| !d.running);
            let host = self.session().map_or(crate::hub::Host::HERE, |s| s.host);
            div()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.))
                .size_full()
                .rounded(px(radius_inner))
                .p(px(16.))
                .bg(theme::role(ColorRole::Layer02))
                .text_center()
                .child(
                    Icon::carbon(CarbonIcon::Mobile)
                        .size_length(px(24.))
                        .color(theme::role(ColorRole::IconSecondary)),
                )
                .child(
                    ui::text(faces, title)
                        .type_style(TypeStyle::HeadingCompact01)
                        .text_color(theme::role(ColorRole::TextPrimary)),
                )
                .child(
                    ui::text(faces, sub)
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextSecondary)),
                )
                .when_some(dev_start, |d, dev| {
                    d.child(
                        Button::new("fd-start-dev", crate::tr("Start"))
                            .variant(ButtonVariant::Secondary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, _, cx| {
                                let target = dev.clone();
                                d_act.update(cx, |this, cx| {
                                    this.call(
                                        host,
                                        Call::Device {
                                            device: target,
                                            act: Act::Start,
                                        },
                                    );
                                    cx.notify();
                                });
                            }),
                    )
                })
                .into_any_element()
        };

        let phone_shell = div()
            .w(px(shell_w))
            .h(px(shell_h))
            .flex_none()
            .rounded(px(radius_outer))
            .p(px(5.))
            .bg(theme::role(ColorRole::Layer03))
            // The hardware's outline, outside its shell: the screen keeps its inner area.
            .shadow(vec![
                BoxShadow {
                    color: theme::role(ColorRole::BorderStrong01),
                    offset: point(px(0.), px(0.)),
                    blur_radius: px(0.),
                    spread_radius: px(1.),
                    inset: false,
                },
                BoxShadow {
                    color: gpui::hsla(0., 0., 0., 0.15),
                    offset: point(px(0.), px(2.)),
                    blur_radius: px(6.),
                    spread_radius: px(0.),
                    inset: false,
                },
            ])
            .child(inner_screen);

        let d_rail = desk.clone();
        let rail_dev = active.clone();
        let host = self.session().map_or(crate::hub::Host::HERE, |s| s.host);
        let rail = DeviceControlsRail::new("fd-device-rail")
            .layer(LayerLevel::Two)
            .actions([
                DeviceAction::new(crate::tr("Home")).icon(CarbonIcon::Home),
                DeviceAction::new(crate::tr("Rotate")).icon(CarbonIcon::Rotate),
                DeviceAction::new(crate::tr("Screenshot")).icon(CarbonIcon::Image),
                DeviceAction::new(crate::tr("Keyboard")).icon(CarbonIcon::Keyboard),
            ])
            .on_action(move |ix, _, cx| {
                let target = rail_dev.clone();
                d_rail.update(cx, |this, cx| match (ix, target) {
                    (0, Some(device)) => {
                        this.call(
                            host,
                            Call::Device {
                                device,
                                act: Act::Key { key: Key::Home },
                            },
                        );
                    }
                    (1, Some(device)) => {
                        this.call(
                            host,
                            Call::Device {
                                device,
                                act: Act::Rotate { right: true },
                            },
                        );
                    }
                    (2, Some(_)) => {
                        this.shoot_device(cx);
                    }
                    (3, _) => {
                        this.viewer.split_keyboard = !this.viewer.split_keyboard;
                        cx.notify();
                    }
                    _ => {}
                });
            });

        let keyboard_bar = self
            .viewer
            .split_keyboard
            .then_some(active)
            .flatten()
            .map(|dev| {
                let d_type = desk;
                div()
                    .flex()
                    .flex_none()
                    .items_end()
                    .gap(px(8.))
                    .px(px(12.))
                    .pb(px(12.))
                    .child(
                        div().flex_1().min_w(px(0.)).child(
                            u0ui::components::Input::new("fd-type-input", &self.sims.typed)
                                .label(crate::tr("Type into it"))
                                .placeholder(crate::tr("Text to type"))
                                .size(FieldSize::Sm)
                                .layer(LayerLevel::Two),
                        ),
                    )
                    .child(
                        Button::new("fd-type-btn", crate::tr("Type"))
                            .variant(ButtonVariant::Tertiary)
                            .size(ButtonSize::Sm)
                            .on_click(move |_, window, cx| {
                                let target = dev.clone();
                                d_type.update(cx, |this, cx| {
                                    let text = this.sims.typed.read(cx).value().to_string();
                                    this.sims
                                        .typed
                                        .update(cx, |i, cx| i.set_value("", window, cx));
                                    this.call(
                                        host,
                                        Call::Device {
                                            device: target,
                                            act: Act::Type { text },
                                        },
                                    );
                                });
                            }),
                    )
            });

        div()
            .w(px(if landscape { 356. } else { 316. }))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme::role(ColorRole::Layer01))
            .border_l_1()
            .border_color(theme::role(ColorRole::BorderSubtle01))
            .child(bar)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .gap(px(8.))
                    .pt(px(24.))
                    .pb(px(16.))
                    .px(px(12.))
                    .items_start()
                    .justify_center()
                    .child(phone_shell)
                    .child(rail),
            )
            .children(keyboard_bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_line_span_clamps_multibyte_utf8_and_bounds() {
        let text = "αβγ\nδεζ\nηθι\n";
        // Byte offsets landing inside multi-byte Greek codepoints never panic.
        assert_eq!(selected_line_span(text, 1..5), (1, 1));
        assert_eq!(selected_line_span(text, 1..10), (1, 2));
        // Selection ending right after a newline excludes the empty next-line start.
        let second_line_end = text.find("ηθι").unwrap();
        assert_eq!(selected_line_span(text, 0..second_line_end), (1, 2));
        // Out-of-bounds or inverted ranges clamp cleanly to `>= 1` and `to >= from`.
        assert_eq!(selected_line_span("", 0..99), (1, 1));
        assert_eq!(
            quoted_line_slice("one\ntwo\nthree", 0, 0),
            (1, 1, vec!["one"])
        );
        assert_eq!(
            quoted_line_slice("one\ntwo\nthree", 3, 1),
            (3, 3, vec!["three"])
        );
    }

    #[test]
    fn saving_a_csv_table_preserves_table_view_and_reparses_rows() {
        assert!(u0ui::icons::Symbol::named("table").is_some());
        assert!(u0ui::icons::Symbol::named("music_note").is_some());
        let dir = tempfile::tempdir().expect("tempdir");
        let csv_path = dir.path().join("tokens.csv");
        crate::repo::write_file(&csv_path, "name,color\nprimary,#0f62fe\ndanger,#da1e28\n")
            .expect("write csv");
        match crate::repo::read_file(csv_path, false) {
            crate::proto::Event::FileRead {
                path: _,
                body: Ok(b),
            } => match *b {
                Body::Table {
                    headers,
                    rows,
                    total_rows,
                    raw,
                } => {
                    assert_eq!(headers, vec!["name", "color"]);
                    assert_eq!(total_rows, 2);
                    assert_eq!(rows.len(), 2);
                    assert_eq!(rows[1], vec!["danger", "#da1e28"]);
                    assert!(raw.contains("#da1e28"));
                }
                other => panic!("expected Body::Table after saving CSV, got {other:?}"),
            },
            other => panic!("expected Event::FileRead(Ok), got {other:?}"),
        }
    }

    #[test]
    fn parse_hex_color_rejects_multibyte_utf8_cells_without_panicking() {
        assert!(parse_hex_color("#中").is_none());
        assert!(parse_hex_color("#—").is_none());
        assert!(parse_hex_color("#…").is_none());
        assert!(parse_hex_color("#éa").is_none());
        assert!(parse_hex_color("#f0a").is_some());
        assert!(parse_hex_color("#ff00aa").is_some());
    }

    #[test]
    fn session_authored_html_catches_checkpoint_diffs_locations_and_shell_writes() {
        let root = std::path::PathBuf::from("/tmp/proj");
        let full = root.join("public/out.html");

        let mut by_turn = Session::new(1, "claude", root.clone());
        by_turn.turns.push(crate::session::Turn {
            diff: Some(vec![crate::git::FileDiff {
                path: "public/out.html".into(),
                patch: String::new(),
                added: 3,
                gone: 0,
            }]),
            ..Default::default()
        });
        assert!(session_authored_html(&by_turn, &full, "public/out.html"));

        let mut by_shell = Session::new(2, "claude", root.clone());
        let mut call =
            agent_client_protocol::v1::schema::ToolCall::new("c1", "`echo hi > public/out.html`")
                .kind(ToolKind::Execute);
        call.raw_input =
            Some(serde_json::json!({ "command": "echo '<h1>hi</h1>' > public/out.html" }));
        by_shell
            .items
            .push(crate::session::Item::Tool(Box::new(crate::session::Tool {
                call,
                started: None,
                took: None,
                starts: Vec::new(),
            })));
        assert!(session_authored_html(&by_shell, &full, "public/out.html"));

        let mut by_read = Session::new(3, "claude", root);
        let read_call = agent_client_protocol::v1::schema::ToolCall::new("c2", "Read")
            .kind(ToolKind::Read)
            .locations(vec![
                agent_client_protocol::v1::schema::ToolCallLocation::new(full.clone()),
            ]);
        by_read
            .items
            .push(crate::session::Item::Tool(Box::new(crate::session::Tool {
                call: read_call,
                started: None,
                took: None,
                starts: Vec::new(),
            })));
        assert!(!session_authored_html(&by_read, &full, "public/out.html"));
    }
}
