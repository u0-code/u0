//! The palette's pages, a stack over its root as t3code's: a new session
//! in a project chosen (⌘1 to ⌘9 there), the look, and adding a project:
//! a path typed and browsed (Tab goes into the folder chosen, ⌘Return
//! takes the path as typed), the folder picker, a repository cloned, a
//! new one made, or a folder the agents already worked in. ⌫ with
//! nothing typed goes back.

use std::path::{Path, PathBuf};

use gpui::{Context, Keystroke, Window};

use super::{Act, Desk, Lead, Row, rank};
use crate::settings::Look;
use crate::{github::Kind, store::Link};

/// A page of the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sub {
    NewIn,
    Look,
    Add,
    Clone,
    Make,
    /// A pull request or issue of the project, linked to the session.
    Link,
    /// Tags of the given session (`None`: the session on screen): those used
    /// anywhere, or a new one.
    Tag(Option<u64>),
    /// Switch or hand off this thread's coding agent (`Dialogs` board).
    Agent,
}

impl Sub {
    /// What the page says at its head.
    pub(super) fn title(self) -> &'static str {
        match self {
            Self::NewIn => "New thread in…",
            Self::Look => "Change appearance",
            Self::Add => "Add project",
            Self::Clone => "Clone a repository",
            Self::Make => "New project",
            Self::Link => "Link a pull request or issue",
            Self::Tag(_) => "Tag the thread",
            Self::Agent => "Switch agent",
        }
    }

    /// What its line to type in asks for.
    pub(super) fn placeholder(self) -> &'static str {
        match self {
            Self::NewIn | Self::Look | Self::Link => "Search…",
            Self::Tag(_) => "A tag, or one used before",
            Self::Add => "Enter project path (e.g. ~/projects/my-app)",
            Self::Clone => "owner/name or URL",
            Self::Make => "Project name",
            Self::Agent => "Choose an agent for this thread",
        }
    }
}

/// A path as typed (`~/a/b`), whole, `~` being `home`.
fn expand(typed: &str, home: &Path) -> PathBuf {
    match typed.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(typed),
    }
}

/// Whether what is typed is a path to browse.
fn is_path(typed: &str) -> bool {
    typed.starts_with('/') || typed.starts_with('~')
}

/// The folder a path typed is in (`~` being `home`), and the start of the
/// name typed in it.
fn split_path(typed: &str, home: &Path) -> (PathBuf, String) {
    let (dir, start) = typed.rsplit_once('/').unwrap_or((typed, ""));
    (expand(&format!("{dir}/"), home), start.to_lowercase())
}

impl Desk {
    /// Your home on `host`: on another server, the folder u0's home there
    /// is in, as the desk knows no other.
    pub(crate) fn home_dir_on(&self, host: crate::hub::Host) -> PathBuf {
        match host {
            crate::hub::Host::HERE => Desk::home_path().unwrap_or_default(),
            on => (self.home_on(on).parent())
                .map(Path::to_path_buf)
                .unwrap_or_default(),
        }
    }

    /// Expand a path typed (`~/a/b`) against `host`'s home folder.
    pub(crate) fn expand_on_host(&self, host: crate::hub::Host, typed: &str) -> PathBuf {
        let home = self.home_dir_on(host);
        if home.as_os_str().is_empty() {
            PathBuf::from(typed)
        } else {
            expand(typed, &home)
        }
    }

    fn palette_home(&self) -> PathBuf {
        self.home_dir_on(self.palette.on)
    }

    /// Open the page `sub` over what the palette shows, what was typed
    /// kept to come back to. Projects are added on the server of the
    /// session on screen, until another is chosen.
    pub(super) fn palette_page(&mut self, sub: Sub, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.palette.input.read(cx).value().to_string();
        self.palette.pages.push((sub, typed));
        if matches!(sub, Sub::Add | Sub::Clone | Sub::Make)
            && (self.palette.pages.len() == 1
                || self.setting_locked_on(self.palette.on, &["folders"]))
        {
            self.palette.on = self
                .session()
                .map(|s| s.host)
                .filter(|&h| !self.setting_locked_on(h, &["folders"]))
                .or_else(|| {
                    self.machines
                        .iter()
                        .map(|m| m.host)
                        .find(|&h| !self.setting_locked_on(h, &["folders"]))
                })
                .unwrap_or(crate::hub::Host::HERE);
        }
        if sub == Sub::Clone {
            self.ask_repos(self.palette.on);
        }
        self.set_palette_query("", window, cx);
        self.sync_palette_placeholder(window, cx);
        cx.notify();
    }

    /// Back from the page on top, to what was typed before it.
    pub(crate) fn palette_pop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((_, typed)) = self.palette.pages.pop() {
            self.set_palette_query(&typed, window, cx);
            self.sync_palette_placeholder(window, cx);
            cx.notify();
        }
    }

    /// The palette's New session in…, over what it shows.
    pub fn new_in_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.palette_page(Sub::NewIn, window, cx);
    }

    /// Add a project from the palette: open it, or open the palette at it.
    pub fn add_project_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setting_locked_on(self.palette.on, &["folders"]) {
            let Some(host) = self
                .machines
                .iter()
                .find(|m| !self.setting_locked_on(m.host, &["folders"]))
                .map(|m| m.host)
            else {
                return;
            };
            self.palette.on = host;
        }
        if !self.palette.open {
            self.toggle_palette(window, cx);
        }
        self.palette_page(Sub::Add, window, cx);
    }

    /// Clone a repository from the palette, opened at its page.
    pub fn clone_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.setting_locked_on(self.palette.on, &["folders"]) {
            let Some(host) = self
                .machines
                .iter()
                .find(|m| !self.setting_locked_on(m.host, &["folders"]))
                .map(|m| m.host)
            else {
                return;
            };
            self.palette.on = host;
        }
        if !self.palette.open {
            self.toggle_palette(window, cx);
        }
        self.palette_page(Sub::Clone, window, cx);
    }

    /// Open the Tag subpage in the command palette (`Tags…` in thread menu).
    pub(crate) fn open_tag_page(&mut self, key: u64, window: &mut Window, cx: &mut Context<Self>) {
        if !self.palette.open {
            self.toggle_palette(window, cx);
        }
        self.palette_page(Sub::Tag(Some(key)), window, cx);
    }

    /// Keys the palette takes: `↑`/`↓` move the highlight across rows,
    /// `↵` confirms, `⇧↵` opens beside, `⌫` with nothing typed goes back,
    /// and in Add project Tab completes folders / ⌘↵ adds typed path.
    pub(crate) fn palette_keys(
        &mut self,
        k: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.palette.open {
            return false;
        }
        let m = &k.modifiers;
        let groups = self.palette_groups(cx);
        let total: usize = groups.iter().map(|(_, r)| r.len()).sum();
        if !m.modified() {
            match k.key.as_str() {
                "up" | "down" if total > 0 => {
                    let cur = self.palette.selected.min(total - 1);
                    let next = if k.key == "up" {
                        (cur + total - 1) % total
                    } else {
                        (cur + 1) % total
                    };
                    self.palette.selected = next;
                    // Compute visual child index including non-empty section headings.
                    let mut visual = 0usize;
                    let mut rem = next;
                    for (heading, rows) in &groups {
                        if !heading.is_empty() {
                            visual += 1;
                        }
                        if rem < rows.len() {
                            visual += rem;
                            break;
                        }
                        visual += rows.len();
                        rem -= rows.len();
                    }
                    self.palette.scroll.scroll_to_item(visual);
                    cx.notify();
                    return true;
                }
                "enter" if total > 0 => {
                    let sel = self.palette.selected.min(total - 1);
                    self.run_flat(sel, false, window, cx);
                    return true;
                }
                _ => {}
            }
        }
        if k.key == "enter" && m.shift && !m.platform && !m.alt && !m.control && total > 0 {
            let sel = self.palette.selected.min(total - 1);
            self.run_flat(sel, true, window, cx);
            return true;
        }
        let Some(&(sub, _)) = self.palette.pages.last() else {
            return false;
        };
        let typed = self.palette.input.read(cx).value().to_string();
        match k.key.as_str() {
            "backspace" if typed.is_empty() && !m.modified() => self.palette_pop(window, cx),
            "tab" if sub == Sub::Add && is_path(&typed) && !m.modified() => {
                let chosen = self.palette.selected;
                let row = groups.into_iter().flat_map(|(_, rows)| rows).nth(chosen);
                if let Some(Row {
                    act: Act::Adopt(folder),
                    ..
                }) = row
                {
                    let shown = format!("{}/", Desk::shown(&folder.folder));
                    self.set_palette_query(&shown, window, cx);
                }
            }
            "enter" if sub == Sub::Add && m.platform && is_path(&typed) => {
                self.close_palette(window, cx);
                let at = at_on(self.palette.on, expand(&typed, &self.palette_home()));
                self.add_and_begin(&at, window, cx);
            }
            _ => return false,
        }
        true
    }

    /// What is typed changed: look in a folder typed for the folders in
    /// it, through the project's files for words, and through what was
    /// said in the threads.
    pub(super) fn palette_typed(&mut self, typed: &str, cx: &mut Context<Self>) {
        if self.palette.through == super::Through::Words {
            self.search_words(typed);
        }
        // Not on a page, nor after ">", which lists only actions.
        let root = self.palette.through == super::Through::Everything
            && self.palette.pages.is_empty()
            && !typed.trim_start().starts_with('>');
        self.look_for_said(if root { typed } else { "" }, cx);
        if self.palette.pages.last().is_some_and(|p| p.0 == Sub::Add) && is_path(typed) {
            let (dir, _) = split_path(typed, &self.palette_home());
            let at = super::super::Place::new(self.palette.on, dir);
            if !self.palette.folders.contains_key(&at) {
                self.palette.folders.insert(at.clone(), Vec::new());
                self.call(at.host, crate::proto::Call::Folders { dir: at.folder });
            }
        }
    }

    /// Make `p` a project on its server, as t3code adds one: made there
    /// where it is missing, never twice, taken out of the archive; then
    /// its latest session not done, or a new one.
    pub(crate) fn add_and_begin(
        &mut self,
        p: &super::super::Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.setting_locked_on(p.host, &["folders"]) {
            return;
        }
        let dir = p.folder.clone();
        self.call(p.host, crate::proto::Call::MakeFolder { dir });
        if self.prefs(p).archived {
            self.restore_project(p, cx);
        }
        self.adopt(p);
        self.open_project(p, window, cx);
    }

    /// A project's latest session not done, or a new one in it.
    pub(crate) fn open_project(
        &mut self,
        p: &super::super::Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let in_project = |s: &&crate::session::Session| {
            s.host == p.host && s.meta.project == p.folder && self.listed_now(s)
        };
        let latest = self
            .sessions
            .all
            .iter()
            .filter(in_project)
            .filter(|s| s.meta.flags.settled.is_none())
            .max_by_key(|s| super::lists::used(s))
            .or_else(|| {
                self.is_read_only_host(p.host).then(|| {
                    self.sessions
                        .all
                        .iter()
                        .filter(in_project)
                        .max_by_key(|s| super::lists::used(s))
                })?
            })
            .map(|s| s.key);
        match latest {
            Some(key) => self.show(key, window, cx),
            None if !self.is_read_only_host(p.host) => self.new_in(p.clone(), window, cx),
            None => {}
        }
    }

    /// The rows of the page `sub` for what is typed; none where a page
    /// that narrows its rows has none that answer, and the root's search
    /// is shown instead.
    pub(super) fn page_groups(&self, sub: Sub, typed: &str) -> Option<Vec<(String, Vec<Row>)>> {
        let rows = match sub {
            Sub::NewIn => {
                let mut rows: Vec<Row> = self
                    .projects()
                    .into_iter()
                    .filter(|p| !self.is_read_only_host(p.host))
                    .enumerate()
                    .map(|(n, p)| Row {
                        lead: Lead::Project(self.icon_of(&p)),
                        keys: (n < 9)
                            .then(|| crate::keys::numbered(n + 1))
                            .into_iter()
                            .collect(),
                        sub: self.server_chip(p.host).map(str::to_owned),
                        ..Row::new("", self.project_name(&p), Act::NewIn(p))
                    })
                    .collect();
                rows.push(Row::new(
                    "square-dashed",
                    crate::tr("No project"),
                    Act::Key("new_scratch"),
                ));
                return narrowed(rows, typed);
            }
            Sub::Tag(target_key) => {
                let target = target_key
                    .and_then(|k| self.sessions.at(k))
                    .or_else(|| self.session());
                let Some(s) = target.filter(|s| self.can_organize_session(s)) else {
                    return Some(vec![(String::new(), Vec::new())]);
                };
                let key = s.key;
                let on = s.meta.tags.clone();
                let mut all: Vec<String> = (self.sessions.all.iter())
                    .flat_map(|s| s.meta.tags.iter().cloned())
                    .collect();
                all.sort();
                all.dedup();
                let word = typed.trim().trim_start_matches('#').to_lowercase();
                let mut rows: Vec<Row> = all
                    .into_iter()
                    .map(|t| Row {
                        end: on
                            .contains(&t)
                            .then(|| (crate::tr("Tagged").to_string(), crate::theme::faint())),
                        ..Row::new("list", format!("#{t}"), Act::Tag(key, t))
                    })
                    .collect();
                if !word.is_empty() && !word.contains(char::is_whitespace) {
                    let fresh = !rows.iter().any(|r| r.title == format!("#{word}"));
                    if fresh {
                        rows.insert(
                            0,
                            Row::new(
                                "plus",
                                crate::tr_with("Tag it #%{word}", &[("word", &word)]),
                                Act::Tag(key, word),
                            ),
                        );
                    }
                }
                return narrowed(rows, typed);
            }
            Sub::Link => {
                let Some(s) = self.session().filter(|s| self.can_organize_session(s)) else {
                    return Some(vec![(String::new(), Vec::new())]);
                };
                let linked = s.meta.links.clone();
                let rows = self
                    .github_rows()
                    .into_iter()
                    .flat_map(|(_, rows)| rows)
                    .filter_map(|row| {
                        let (kind, n, title) = match &row.act {
                            Act::FromPr(_, n, t) => (Kind::Pr, *n, t.clone()),
                            Act::FromIssue(_, n, t) => (Kind::Issue, *n, t.clone()),
                            _ => return None,
                        };
                        let link = Link {
                            kind,
                            number: n,
                            title,
                        };
                        Some(Row {
                            end: linked
                                .contains(&link)
                                .then(|| (crate::tr("Linked").to_string(), crate::theme::faint())),
                            sub: None,
                            act: Act::Link(link),
                            ..row
                        })
                    })
                    .collect();
                return narrowed(rows, typed);
            }
            Sub::Look => {
                let rows = [
                    (Look::System, "System"),
                    (Look::Light, "Light"),
                    (Look::Dark, "Dark"),
                ]
                .into_iter()
                .map(|(look, word)| Row {
                    end: (self.settings.look == look)
                        .then(|| (crate::tr("Current").to_string(), crate::theme::faint())),
                    ..Row::new("sun", crate::tr(word), Act::Look(look))
                })
                .collect();
                return narrowed(rows, typed);
            }
            Sub::Agent => {
                let Some(s) = self.session().filter(|s| !self.is_read_only_host(s.host)) else {
                    return Some(vec![(String::new(), Vec::new())]);
                };
                let host = s.host;
                let is_draft = s.is_draft();
                let current_agent = Some(s.meta.agent.as_str());
                let rows = self
                    .slots
                    .iter()
                    .filter(|slot| {
                        slot.host == host
                            && slot.usable()
                            && (is_draft || current_agent != Some(slot.entry.id.as_str()))
                    })
                    .map(|slot| {
                        let id = slot.entry.id.clone();
                        let base = crate::registry::instance(&id).0;
                        let accounts = self
                            .slots
                            .iter()
                            .filter(|o| {
                                o.host == host && crate::registry::instance(&o.entry.id).0 == base
                            })
                            .count();
                        let model = slot.probe.as_ref().and_then(|p| {
                            p.options
                                .iter()
                                .find(|o| {
                                    o.category.as_ref()
                                        == Some(
                                            &agent_client_protocol::v1::schema::SessionConfigOptionCategory::Model,
                                        )
                                })
                                .and_then(|o| crate::thread::select_choices(&o.kind))
                                .map(|(cur, _)| cur)
                        });
                        let title = match model {
                            Some(m) => format!("{} · {m}", slot.entry.name),
                            None => slot.entry.name.clone(),
                        };
                        let dim = matches!(slot.stage, crate::hub::Stage::Missing(_))
                            || matches!(slot.auth, crate::hub::Auth::Needed(_));
                        let detail = match (&slot.stage, &slot.auth) {
                            (crate::hub::Stage::Missing(_), _) => {
                                crate::tr("Not installed").to_string()
                            }
                            (_, crate::hub::Auth::Needed(_)) => {
                                crate::tr("Installed · needs sign-in").to_string()
                            }
                            _ if accounts > 1 => crate::tr_with(
                                "Ready · %{n} accounts",
                                &[("n", &accounts)],
                            )
                            .to_string(),
                            _ => crate::tr("Ready").to_string(),
                        };
                        Row {
                            lead: Lead::Mark(self.mark_of(&id)),
                            end: Some((
                                detail,
                                u0ui::theme::color(u0ui::tokens::ColorRole::TextSecondary),
                            )),
                            active: current_agent == Some(id.as_str()),
                            dim,
                            ..Row::new("", title, Act::SwitchAgent(id))
                        }
                    })
                    .collect();
                return narrowed(rows, typed);
            }
            Sub::Add if is_path(typed) => {
                let on = self.palette.on;
                let home = self.palette_home();
                let (dir, start) = split_path(typed, &home);
                let at = super::super::Place::new(on, dir.clone());
                let mut rows: Vec<Row> = self
                    .palette
                    .folders
                    .get(&at)
                    .into_iter()
                    .flatten()
                    .filter(|n| n.to_lowercase().starts_with(&start))
                    .map(|n| {
                        let folder = dir.join(n);
                        let shown = Desk::shown(&folder);
                        Row::new("folder", n.clone(), Act::Adopt(at_on(on, folder))).sub(shown)
                    })
                    .collect();
                rows.push(Row {
                    keys: Keystroke::parse("cmd-enter").into_iter().collect(),
                    ..Row::new(
                        "folder-plus",
                        crate::tr_with("Add %{typed}", &[("typed", &typed)]),
                        Act::Adopt(at_on(on, expand(typed, &home))),
                    )
                });
                rows
            }
            Sub::Add => {
                let on = self.palette.on;
                let mut rows = vec![
                    Row::new(
                        "branch",
                        crate::tr("Clone a repository"),
                        Act::Sub(Sub::Clone),
                    ),
                    Row::new("folder-plus", crate::tr("New project"), Act::Sub(Sub::Make)),
                ];
                // macOS's folder picker shows this Mac's folders.
                if on == crate::hub::Host::HERE {
                    rows.insert(
                        0,
                        Row::new("folder", crate::tr("Choose a folder…"), Act::Choose),
                    );
                }
                rows.extend(self.servers_rows());
                // The folders the agents already worked in, a step from
                // being projects.
                for (folder, count, _) in self.found_elsewhere(on).into_iter().take(6) {
                    let worked = if count == 1 {
                        crate::tr("1 thread already worked here")
                    } else {
                        crate::tr_with("%{count} threads already worked here", &[("count", &count)])
                    };
                    let shown = Desk::shown(&folder);
                    rows.push(Row::new("folder", shown, Act::Adopt(at_on(on, folder))).sub(worked));
                }
                return narrowed(rows, typed);
            }
            Sub::Clone => {
                let on = self.palette.on;
                let mut rows = Vec::new();
                if let Some(c) = &self.adding.cloning {
                    let share = c.share.map(|s| format!(" · {:.0}%", s * 100.));
                    rows.push(
                        Row::new("x", crate::tr("Stop cloning"), Act::CancelClone).sub(format!(
                            "{}{}",
                            c.what,
                            share.unwrap_or_default()
                        )),
                    );
                } else {
                    if let Some(source) = crate::desk::projects::Source::read(typed) {
                        let dir =
                            source.dir(&self.projects_in(on), self.settings_on(on).host_folders);
                        rows.push(
                            Row::new(
                                "branch",
                                crate::tr_with("Clone %{url}", &[("url", &source.url)]),
                                Act::Clone(typed.to_owned()),
                            )
                            .sub(crate::tr_with(
                                "into %{dir}",
                                &[("dir", &Desk::shown(&dir))],
                            )),
                        );
                    }
                    if let Some(listed) = self.palette.repos.get(&on) {
                        let now = std::time::SystemTime::now();
                        let repo_rows: Vec<Row> = listed
                            .iter()
                            .map(|r| {
                                let vis = if r.private {
                                    crate::tr("Private")
                                } else {
                                    crate::tr("Public")
                                };
                                let age = crate::when::parse(&r.updated)
                                    .map(|t| format!(" · {}", crate::when::ago(t, now)))
                                    .unwrap_or_default();
                                let mut row =
                                    Row::new("branch", r.name.clone(), Act::Clone(r.url.clone()));
                                row.end = Some((format!("{vis}{age}"), crate::theme::muted()));
                                if !r.description.is_empty() {
                                    row.sub = Some(crate::ui::fit(&r.description, 72));
                                    row.words.push(r.description.clone());
                                }
                                row
                            })
                            .collect();
                        if let Some(found) = narrowed(repo_rows, typed) {
                            rows.extend(found.into_iter().flat_map(|(_, r)| r));
                        }
                    }
                }
                if typed.is_empty() {
                    rows.push(self.parent_row());
                    rows.extend(self.servers_rows());
                }
                rows
            }
            Sub::Make => {
                let mut rows = Vec::new();
                if !typed.is_empty() {
                    let at = Desk::shown(&self.projects_in(self.palette.on));
                    rows.push(
                        Row::new(
                            "folder-plus",
                            crate::tr_with("Make %{typed}", &[("typed", &typed)]),
                            Act::Make(typed.to_owned(), false),
                        )
                        .sub(crate::tr_with(
                            "A repository with a README, in %{at}",
                            &[("at", &at)],
                        )),
                    );
                    if self.palette.on != crate::hub::Host::HERE || self.on_path.contains(&"gh") {
                        rows.push(
                            Row::new(
                                "globe",
                                crate::tr_with(
                                    "Make %{typed}, and a private repository on GitHub",
                                    &[("typed", &typed)],
                                ),
                                Act::Make(typed.to_owned(), true),
                            )
                            .sub(crate::tr_with(
                                "In %{at}, pushed to GitHub by gh",
                                &[("at", &at)],
                            )),
                        );
                    }
                }
                rows.push(self.parent_row());
                rows.extend(self.servers_rows());
                rows
            }
        };
        Some(vec![(String::new(), rows)])
    }

    /// Ask `gh` on `on` for the repositories you can clone, once per server.
    pub(crate) fn ask_repos(&mut self, on: crate::hub::Host) {
        if let std::collections::hash_map::Entry::Vacant(e) = self.palette.repos.entry(on) {
            e.insert(Vec::new());
            self.call(on, crate::proto::Call::Repos);
        }
    }

    /// Where new and cloned projects go; on this Mac, the way to choose
    /// another (macOS's folder picker shows this Mac's).
    fn parent_row(&self) -> Row {
        let on = self.palette.on;
        let choose = if on == crate::hub::Host::HERE
            && !self.setting_locked_on(crate::hub::Host::HERE, &["projects_in"])
        {
            Act::ChooseParent
        } else {
            Act::On(on)
        };
        Row::new("folder", crate::tr("Put new projects in…"), choose)
            .sub(Desk::shown(&self.projects_in(on)))
    }

    /// Where a project is added, cloned or made: the server chosen, and a
    /// row for each other server the window holds, to choose it instead.
    fn servers_rows(&self) -> Vec<Row> {
        let writable: Vec<&crate::hub::Machine> = self
            .machines
            .iter()
            .filter(|m| m.up == crate::hub::Up::On && !self.setting_locked_on(m.host, &["folders"]))
            .collect();
        if writable.len() < 2
            && writable.first().is_none_or(|m| {
                m.host == crate::hub::Host::HERE && self.palette.on == crate::hub::Host::HERE
            })
        {
            return Vec::new();
        }
        writable
            .into_iter()
            .map(|m| {
                let chosen = m.host == self.palette.on;
                Row {
                    end: chosen
                        .then(|| (crate::tr("Adding here").to_string(), crate::theme::faint())),
                    ..Row::new(
                        "server",
                        crate::tr_with("On %{name}", &[("name", &m.name)]),
                        Act::On(m.host),
                    )
                }
            })
            .collect()
    }
}

/// The folder `folder` on the server `on`.
fn at_on(on: crate::hub::Host, folder: PathBuf) -> super::super::Place {
    super::super::Place::new(on, folder)
}

/// The rows of a page that answer what is typed, best first; none where
/// none does.
fn narrowed(rows: Vec<Row>, typed: &str) -> Option<Vec<(String, Vec<Row>)>> {
    let query = rank::Query::new(typed);
    if query.is_empty() {
        return Some(vec![(String::new(), rows)]);
    }
    let found = rank::rank(vec![((), rows)], |row, typos| {
        let words: Vec<&str> = row.words.iter().map(String::as_str).collect();
        rank::terms(&query, &row.title, &words, typos)
    });
    let rows: Vec<Row> = found
        .into_iter()
        .flat_map(|((), r)| r)
        .map(|(r, _)| r)
        .collect();
    (!rows.is_empty()).then(|| vec![(String::new(), rows)])
}
