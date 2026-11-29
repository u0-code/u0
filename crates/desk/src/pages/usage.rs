//! The Usage workspace page (`Usage` board, ⌘U): tokens, turns and
//! subscription limits strictly as each agent reported them. u0 adds no
//! figures of its own and puts no price on them.

use std::{collections::BTreeMap, fmt::Write as _, path::PathBuf, rc::Rc, time::SystemTime};

use gpui::component::scroll::ScrollableElement as _;
use gpui::{Context, Div, IntoElement, SharedString, canvas, div, prelude::*, px};
use u0ui::components::{
    Select, ToggleGroup, ToggleGroupItem, Tooltip,
    data_table::{DataTable, DataTableColumn, DataTableRow, TableSize},
    form::FieldSize,
    list_box::ListItem,
    toggle::ToggleSize,
};
use u0ui::prelude::*;
use u0ui::t3::workspace::{StatBlock, StatsGrid, UsageTexts, UsageWindowBar};

use crate::{
    desk::{Desk, Page, Place},
    pages::Tab,
    store, theme,
    usage::{Limit, Use, Used},
    when,
};

/// The periods the page reads over, in days (`None` = all history).
pub const PERIODS: [(&str, &str, Option<u64>); 5] = [
    ("24h", "24 hours", Some(1)),
    ("7d", "7 days", Some(7)),
    ("30d", "30 days", Some(30)),
    ("90d", "90 days", Some(90)),
    ("all", "All", None),
];

/// One time bucket on the `Tokens per day` chart.
struct Bucket {
    start: u64,
    label: String,
    current: bool,
}

/// Tokens reported across turns: input, output, cache read, cache write.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Took {
    input: u64,
    output: u64,
    read: u64,
    wrote: u64,
    has_read: bool,
    has_wrote: bool,
}

impl Took {
    fn add(&mut self, o: Self) {
        self.input += o.input;
        self.output += o.output;
        self.read += o.read;
        self.wrote += o.wrote;
        self.has_read |= o.has_read;
        self.has_wrote |= o.has_wrote;
    }

    fn total(self) -> u64 {
        self.input + self.output + self.read + self.wrote
    }
}

/// Format a token count cleanly: `0`, `950`, `12.4k`, `4.3M`, `1.2B`.
fn count(n: u64) -> String {
    #[allow(
        clippy::cast_precision_loss,
        reason = "token counts formatted to one decimal"
    )]
    let f = n as f64;
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", f / 1e3),
        1_000_000_000.. => format!("{:.1}B", f / 1e9),
        _ => format!("{:.1}M", f / 1e6),
    }
}

/// Format a cell value for `By model`: an em-dash where none was reported.
fn cell_count(n: u64, reported: bool) -> String {
    if !reported && n == 0 {
        "\u{2014}".into()
    } else {
        count(n)
    }
}

/// Choose a clean chart ceiling above `peak` so the top and mid ticks read cleanly.
fn nice_ceiling(peak: u64) -> u64 {
    if peak == 0 {
        return 10_000_000;
    }
    let exp = 10u64.pow(peak.ilog10());
    for mult in [1u64, 2, 5, 10] {
        let cand = mult.saturating_mul(exp);
        if cand >= peak {
            return cand;
        }
    }
    peak
}

/// Format a Y-axis tick in the same unit as `ceiling` (`0M`, `5M`, `10M`).
fn axis_count(val: u64, ceiling: u64) -> String {
    let (div, suffix) = if ceiling >= 1_000_000_000 {
        (1_000_000_000u64, "B")
    } else if ceiling >= 1_000_000 {
        (1_000_000u64, "M")
    } else if ceiling >= 1_000 {
        (1_000u64, "k")
    } else {
        return val.to_string();
    };
    if val.is_multiple_of(div) {
        format!("{}{suffix}", val / div)
    } else {
        #[allow(clippy::cast_precision_loss, reason = "half-step axis tick")]
        let scaled = val as f64 / div as f64;
        format!("{scaled:.1}{suffix}")
    }
}

/// Latest reported limit per `(agent, window)`.
fn latest_limits<'a>(
    said: impl Iterator<Item = (&'a str, &'a Used)>,
) -> BTreeMap<(String, String), (u64, Limit)> {
    let mut out: BTreeMap<(String, String), (u64, Limit)> = BTreeMap::new();
    for (agent, u) in said {
        if let Use::Limit(l) = &u.what {
            let key = (agent.to_owned(), l.window.clone());
            if out.get(&key).is_none_or(|(at, _)| u.at >= *at) {
                out.insert(key, (u.at, l.clone()));
            }
        }
    }
    out
}

/// Draw a dashed 1px rectangle around `Today`'s stacked bar.
fn dashed_frame(stroke: gpui::Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let dash = 3.0f32;
            let gap = 2.0f32;
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            let mut x = 0.0f32;
            while x < w {
                let seg = dash.min(w - x);
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(gpui::point(px(x0 + x), px(y0)), gpui::size(px(seg), px(1.))),
                    stroke,
                ));
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(
                        gpui::point(px(x0 + x), px(y0 + h - 1.)),
                        gpui::size(px(seg), px(1.)),
                    ),
                    stroke,
                ));
                x += dash + gap;
            }
            let mut y = 0.0f32;
            while y < h {
                let seg = dash.min(h - y);
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(gpui::point(px(x0), px(y0 + y)), gpui::size(px(1.), px(seg))),
                    stroke,
                ));
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(
                        gpui::point(px(x0 + w - 1.), px(y0 + y)),
                        gpui::size(px(1.), px(seg)),
                    ),
                    stroke,
                ));
                y += dash + gap;
            }
        },
    )
    .absolute()
    .top(px(-3.))
    .bottom(px(-3.))
    .left(px(-3.))
    .right(px(-3.))
}

/// Draw a horizontal dashed line for the chart's mid-tick.
fn dashed_hline(stroke: gpui::Hsla) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width);
            let mut x = 0.0f32;
            while x < w {
                let seg = 4.0f32.min(w - x);
                window.paint_quad(gpui::fill(
                    gpui::Bounds::new(gpui::point(px(x0 + x), px(y0)), gpui::size(px(seg), px(1.))),
                    stroke,
                ));
                x += 7.0;
            }
        },
    )
    .w_full()
    .h(px(1.))
}

impl Desk {
    /// ⇧⌘1 to ⇧⌘5 on the Usage workspace page select the 5 periods.
    pub(crate) fn usage_keys(&mut self, k: &gpui::Keystroke, cx: &mut Context<Self>) -> bool {
        let m = &k.modifiers;
        let n = ["1", "2", "3", "4", "5"]
            .iter()
            .zip(["!", "@", "#", "$", "%"])
            .position(|(d, s)| (k.key == *d && m.shift) || k.key == s)
            .map(|n| n + 1);
        match n {
            Some(n) if !self.pages.open && self.page == Page::Usage && m.platform => {
                self.pages.period = PERIODS[n - 1].2;
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// Top bar of the Usage workspace page (`.r2-top`).
    pub(crate) fn usage_topbar(&self, left: Div, right: Div, cx: &mut Context<Self>) -> (Div, Div) {
        let now = SystemTime::now();
        let desk = cx.entity();
        let line = div()
            .type_style(TypeStyle::Label01)
            .text_color(theme::role(ColorRole::TextSecondary))
            .child(when::header_date(now, self.settings.twelve));
        (
            left.child(line),
            right.child(
                Button::new("usage-export-csv", crate::tr("Export CSV"))
                    .variant(ButtonVariant::Ghost)
                    .size(ButtonSize::Sm)
                    .icon(CarbonIcon::Download)
                    .on_click(move |_, _, cx| {
                        desk.update(cx, |this, cx| this.export_usage_csv(cx));
                    }),
            ),
        )
    }

    fn export_usage_csv(&self, cx: &mut Context<Self>) {
        let now = SystemTime::now();
        let since = self
            .pages
            .period
            .map_or(0, |days| store::secs(now).saturating_sub(days * 86_400));
        let mut by_model: BTreeMap<(String, String), Took> = BTreeMap::new();
        for s in &self.sessions.all {
            if self.pages.usage_host.is_some_and(|h| s.host != h)
                || self
                    .pages
                    .usage_project
                    .as_ref()
                    .is_some_and(|p| &s.meta.project != p)
            {
                continue;
            }
            let Some(used) = self.used.get(&s.key) else {
                continue;
            };
            let agent = self.name_of(&s.meta.agent);
            for u in used.iter().filter(|u| u.at >= since) {
                if let Use::Tokens(t) = &u.what {
                    let model = t
                        .model
                        .clone()
                        .unwrap_or_else(|| crate::tr("Unspecified").to_string());
                    by_model
                        .entry((model, agent.clone()))
                        .or_default()
                        .add(Took {
                            input: t.usage.input_tokens,
                            output: t.usage.output_tokens,
                            read: t.usage.cached_read_tokens.unwrap_or(0),
                            wrote: t.usage.cached_write_tokens.unwrap_or(0),
                            has_read: t.usage.cached_read_tokens.is_some(),
                            has_wrote: t.usage.cached_write_tokens.is_some(),
                        });
                }
            }
        }
        let mut csv = String::from("model,agent,input,cache_write,cache_read,output\n");
        for ((model, agent), t) in by_model {
            let _ = writeln!(
                csv,
                "{:?},{:?},{},{},{},{}",
                model, agent, t.input, t.wrote, t.read, t.output
            );
        }
        let home = Self::home_path().unwrap_or_else(|| self.home.clone());
        let ask = cx.prompt_for_new_path(&home, Some("u0-usage.csv"));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = ask.await {
                let _ = this.update(cx, |d, _| d.write(path, csv));
            }
        })
        .detach();
    }

    /// Full Usage workspace page (`Usage` board) or `Settings › Usage` tab
    /// (`in_settings` = `720px` centered settings layout scoped to `self.pages.on`).
    pub(crate) fn usage_page(
        &self,
        in_settings: bool,
        query: &str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let now = SystemTime::now();
        let now_secs = store::secs(now);
        let since = self
            .pages
            .period
            .map_or(0, |days| now_secs.saturating_sub(days * 86_400));

        let host_filter = if in_settings {
            Some(self.pages.on)
        } else {
            self.pages.usage_host
        };

        let mut project_items: Vec<ListItem> =
            vec![ListItem::labeled("__all__", crate::tr("All projects"))];
        let mut seen_folders: Vec<PathBuf> = Vec::new();
        for p in self.projects() {
            if host_filter.is_some_and(|h| p.host != h)
                || p.folder.as_os_str().is_empty()
                || self.is_scratch(&p)
            {
                continue;
            }
            if !seen_folders.contains(&p.folder) {
                seen_folders.push(p.folder.clone());
                project_items.push(ListItem::labeled(
                    p.folder.to_string_lossy().into_owned(),
                    self.project_name(&Place::new(p.host, p.folder)),
                ));
            }
        }
        let active_project = self
            .pages
            .usage_project
            .as_ref()
            .filter(|pf| seen_folders.contains(pf));

        // Filter sessions by selected project & machine.
        let matching_sessions: Vec<_> = self
            .sessions
            .all
            .iter()
            .filter(|s| {
                host_filter.is_none_or(|h| s.host == h)
                    && active_project.is_none_or(|p| &s.meta.project == p)
            })
            .collect();
        let total_threads = matching_sessions.len();

        let mut total_took = Took::default();
        let mut active_threads = 0usize;
        let mut total_turns = 0usize;
        let mut limit_pauses = 0usize;
        let mut by_agent: BTreeMap<String, u64> = BTreeMap::new();
        let mut by_model: BTreeMap<(String, String), Took> = BTreeMap::new();

        // Dynamic chart buckets across the selected period.
        let today_start = store::secs(when::start_of_day(now));
        let earliest_at = matching_sessions
            .iter()
            .filter_map(|s| self.used.get(&s.key))
            .flatten()
            .filter(|u| matches!(u.what, Use::Tokens(_)) && u.at > 0)
            .map(|u| u.at)
            .min()
            .unwrap_or(today_start);
        let buckets: Vec<Bucket> = match self.pages.period {
            Some(1) => {
                let hour_start = now_secs - (now_secs % 3_600);
                (0..24)
                    .map(|i| {
                        let start =
                            hour_start.saturating_sub(u64::try_from(23 - i).unwrap_or(0) * 3_600);
                        let label = if i == 23 {
                            crate::tr("Now").to_string()
                        } else if i % 6 == 0 {
                            when::clock(store::time(start), self.settings.twelve)
                        } else {
                            String::new()
                        };
                        Bucket {
                            start,
                            label,
                            current: i == 23,
                        }
                    })
                    .collect()
            }
            Some(7) => (0..7_i32)
                .map(|i| {
                    let back = 6 - i;
                    let start = store::secs(when::at_minute(now, -back, 0));
                    let is_today = start == today_start;
                    let label = if is_today {
                        crate::tr("Today").to_string()
                    } else {
                        when::short_day(store::time(start))
                    };
                    Bucket {
                        start,
                        label,
                        current: is_today,
                    }
                })
                .collect(),
            Some(30) => (0..30_i32)
                .map(|i| {
                    let back = 29 - i;
                    let start = store::secs(when::at_minute(now, -back, 0));
                    let is_today = start == today_start;
                    let label = if is_today {
                        crate::tr("Today").to_string()
                    } else if i % 7 == 0 {
                        when::short_day(store::time(start))
                    } else {
                        String::new()
                    };
                    Bucket {
                        start,
                        label,
                        current: is_today,
                    }
                })
                .collect(),
            Some(90) => (0..13_i32)
                .map(|i| {
                    let back = (12 - i) * 7;
                    let start = store::secs(when::at_minute(now, -back, 0));
                    let current = i == 12;
                    let label = if current {
                        crate::tr("Today").to_string()
                    } else if i % 3 == 0 {
                        when::short_day(store::time(start))
                    } else {
                        String::new()
                    };
                    Bucket {
                        start,
                        label,
                        current,
                    }
                })
                .collect(),
            Some(days) => {
                let n = days.clamp(2, 14);
                let step = (days / n).max(1);
                let count = usize::try_from(n).unwrap_or(7);
                (0..count)
                    .map(|i| {
                        let back =
                            i32::try_from((count - 1 - i) * usize::try_from(step).unwrap_or(1))
                                .unwrap_or(0);
                        let start = store::secs(when::at_minute(now, -back, 0));
                        let current = i + 1 == count;
                        let label = if current {
                            crate::tr("Today").to_string()
                        } else if i % 2 == 0 {
                            when::short_day(store::time(start))
                        } else {
                            String::new()
                        };
                        Bucket {
                            start,
                            label,
                            current,
                        }
                    })
                    .collect()
            }
            None => {
                let span_days = (today_start.saturating_sub(earliest_at) / 86_400).max(6);
                let step = (span_days / 13).max(1);
                let count = usize::try_from((span_days / step) + 1)
                    .unwrap_or(7)
                    .clamp(7, 14);
                (0..count)
                    .map(|i| {
                        let back =
                            i32::try_from((count - 1 - i) * usize::try_from(step).unwrap_or(1))
                                .unwrap_or(0);
                        let start = store::secs(when::at_minute(now, -back, 0));
                        let current = i + 1 == count;
                        let label = if current {
                            crate::tr("Today").to_string()
                        } else if count <= 8 || i % 3 == 0 {
                            when::short_day(store::time(start))
                        } else {
                            String::new()
                        };
                        Bucket {
                            start,
                            label,
                            current,
                        }
                    })
                    .collect()
            }
        };
        let mut day_by_agent: Vec<BTreeMap<String, u64>> = vec![BTreeMap::new(); buckets.len()];

        for s in &matching_sessions {
            let Some(used) = self.used.get(&s.key) else {
                continue;
            };
            let agent_name = self.name_of(&s.meta.agent);
            let mut had_turn = false;
            let mut session_turns = 0usize;
            let mut token_events = 0usize;
            for u in used {
                if u.at >= since
                    && let Some(first) = buckets.first()
                    && u.at >= first.start
                    && let Use::Tokens(t) = &u.what
                {
                    let idx = buckets.iter().rposition(|b| u.at >= b.start).unwrap_or(0);
                    let sum = t.usage.input_tokens
                        + t.usage.output_tokens
                        + t.usage.cached_read_tokens.unwrap_or(0)
                        + t.usage.cached_write_tokens.unwrap_or(0);
                    *day_by_agent[idx].entry(agent_name.clone()).or_default() += sum;
                }
                if u.at < since {
                    continue;
                }
                match &u.what {
                    Use::Tokens(t) => {
                        had_turn = true;
                        token_events += 1;
                        let tk = Took {
                            input: t.usage.input_tokens,
                            output: t.usage.output_tokens,
                            read: t.usage.cached_read_tokens.unwrap_or(0),
                            wrote: t.usage.cached_write_tokens.unwrap_or(0),
                            has_read: t.usage.cached_read_tokens.is_some(),
                            has_wrote: t.usage.cached_write_tokens.is_some(),
                        };
                        total_took.add(tk);
                        *by_agent.entry(agent_name.clone()).or_default() += tk.total();
                        let model = t
                            .model
                            .clone()
                            .unwrap_or_else(|| crate::tr("Unspecified").to_string());
                        by_model
                            .entry((model, agent_name.clone()))
                            .or_default()
                            .add(tk);
                    }
                    Use::Turn => {
                        had_turn = true;
                        session_turns += 1;
                    }
                    Use::LimitPaused => {
                        limit_pauses += 1;
                    }
                    Use::Cost { .. } | Use::Limit(_) => {}
                }
            }
            if had_turn {
                active_threads += 1;
                total_turns += session_turns.max(token_events);
            }
        }

        // Top 3 agents by token share for the stacked daily chart.
        let mut agent_rank: Vec<(String, u64)> = by_agent.into_iter().collect();
        agent_rank.sort_by_key(|(_, v)| std::cmp::Reverse(*v));
        let chart_roles = [ColorRole::Charts1, ColorRole::Charts2, ColorRole::Charts3];
        let top_agents: Vec<(String, u64, ColorRole)> = agent_rank
            .iter()
            .take(3)
            .enumerate()
            .map(|(i, (name, tok))| (name.clone(), *tok, chart_roles[i]))
            .collect();

        // Period switcher + Project + Machine filters.
        let active_period = PERIODS
            .iter()
            .find(|(_, _, d)| *d == self.pages.period)
            .map_or("7d", |(k, _, _)| *k);
        let desk_p = cx.entity();
        let mut switcher = ToggleGroup::new("usage-period-sw")
            .size(ToggleSize::Sm)
            .fit_content(true)
            .value([active_period])
            .on_value_change(move |vals, _, cx| {
                if let Some(first) = vals.first()
                    && let Some((_, _, days)) =
                        PERIODS.iter().find(|(k, _, _)| *k == first.as_ref())
                {
                    desk_p.update(cx, |this, cx| {
                        this.pages.period = *days;
                        cx.notify();
                    });
                }
            });
        for (key, label, _) in PERIODS {
            switcher = switcher.item(ToggleGroupItem::new(key).child(crate::tr(label)));
        }

        let proj_val: SharedString = active_project.map_or_else(
            || "__all__".into(),
            |p| p.to_string_lossy().into_owned().into(),
        );
        let desk_proj = cx.entity();
        let project_select = Select::new("usage-project-filter")
            .size(FieldSize::Sm)
            .items(project_items)
            .value(Some(proj_val))
            .on_value_change(move |val, _, cx| {
                let picked = val
                    .map(SharedString::as_ref)
                    .filter(|v| *v != "__all__")
                    .map(PathBuf::from);
                desk_proj.update(cx, |this, cx| {
                    this.pages.usage_project = picked;
                    cx.notify();
                });
            });

        let mut machine_items: Vec<ListItem> =
            vec![ListItem::labeled("__all__", crate::tr("All machines"))];
        for (idx, m) in self.machines.iter().enumerate() {
            machine_items.push(ListItem::labeled(idx.to_string(), m.name.clone()));
        }
        let mach_val: SharedString = self
            .pages
            .usage_host
            .and_then(|h| self.machines.iter().position(|m| m.host == h))
            .map_or_else(|| "__all__".into(), |idx| idx.to_string().into());
        let desk_mach = cx.entity();
        let machine_select = Select::new("usage-machine-filter")
            .size(FieldSize::Sm)
            .items(machine_items)
            .value(Some(mach_val))
            .on_value_change(move |val, _, cx| {
                let idx = val
                    .map(SharedString::as_ref)
                    .filter(|v| *v != "__all__")
                    .and_then(|v| v.parse::<usize>().ok());
                desk_mach.update(cx, |this, cx| {
                    this.pages.usage_host = idx.and_then(|i| this.machines.get(i).map(|m| m.host));
                    cx.notify();
                });
            });

        // 4 StatBlocks.
        let grand_total = total_took.total();
        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "cache percentage rounded to whole number"
        )]
        let cache_sub = if grand_total > 0 && total_took.read > 0 {
            let pct = ((total_took.read as f64 / grand_total as f64) * 100.0).round() as i64;
            crate::tr_with("%{pct}% read from cache, as reported", &[("pct", &pct)])
        } else {
            crate::tr("No cache reads reported")
        };
        let stats = StatsGrid::new("usage-stats")
            .child(StatBlock::new(crate::tr("Tokens"), count(grand_total)).sub(cache_sub))
            .child(
                StatBlock::new(crate::tr("Threads"), active_threads.to_string()).sub(
                    crate::tr_with(
                        "of your %{total} threads had a turn",
                        &[("total", &total_threads)],
                    ),
                ),
            )
            .child(
                StatBlock::new(crate::tr("Turns"), total_turns.to_string()).sub(crate::tr_with(
                    "across %{active} of your %{total} threads",
                    &[("active", &active_threads), ("total", &total_threads)],
                )),
            )
            .child(
                StatBlock::new(crate::tr("Paused by limits"), limit_pauses.to_string()).sub(
                    if limit_pauses == 0 {
                        crate::tr("None paused in this period")
                    } else {
                        crate::tr_with(
                            "%{n} paused when a limit was reached",
                            &[("n", &limit_pauses)],
                        )
                    },
                ),
            );

        // Left card: Tokens per day stacked bar chart.
        let day_totals: Vec<u64> = day_by_agent
            .iter()
            .map(|m| m.values().copied().sum::<u64>())
            .collect();
        let max_day = day_totals.iter().copied().max().unwrap_or(0);
        let ceiling = nice_ceiling(max_day);
        let mid = ceiling / 2;
        let plot_h = 130.0f32;
        let n_bars = buckets.len();
        let bar_w = if n_bars <= 7 {
            28.0
        } else if n_bars <= 14 {
            16.0
        } else {
            8.0
        };
        let show_all_bar_labels = n_bars <= 14;
        let peak_idx = day_totals
            .iter()
            .enumerate()
            .filter(|(_, v)| **v > 0)
            .max_by_key(|(_, v)| **v)
            .map(|(i, _)| i);

        #[allow(
            clippy::cast_precision_loss,
            clippy::cast_possible_truncation,
            reason = "whole-percent legend shares"
        )]
        let legend = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(16.))
            .children(top_agents.iter().map(|(name, tok, role)| {
                let share = if grand_total > 0 {
                    ((*tok as f64 / grand_total as f64) * 100.0).round() as i64
                } else {
                    0
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(div().size(px(10.)).bg(theme::role(*role)))
                    .child(format!("{name} {share}%"))
            }));

        let tick_row = |y: f32, label: String, kind: u8| {
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(y))
                .h(px(1.))
                .when(kind == 0, |d| d.bg(theme::role(ColorRole::BorderStrong01)))
                .when(kind == 2, |d| d.bg(theme::role(ColorRole::BorderSubtle01)))
                .when(kind == 1, |d| {
                    d.child(dashed_hline(theme::role(ColorRole::BorderSubtle01)))
                })
                .child(
                    div()
                        .absolute()
                        .left(px(-44.))
                        .top(px(-8.))
                        .w(px(36.))
                        .whitespace_nowrap()
                        .text_right()
                        .type_style(TypeStyle::Label01)
                        .text_color(theme::role(ColorRole::TextHelper))
                        .child(label),
                )
        };

        let bars = buckets.iter().enumerate().map(|(i, bucket)| {
            let is_today = bucket.current;
            let label = bucket.label.clone();
            let day_sum = day_totals[i];
            #[allow(clippy::cast_precision_loss, reason = "bar height ratio")]
            let scale = |v: u64| -> f32 {
                if ceiling == 0 || v == 0 {
                    0.
                } else {
                    ((v as f64 / ceiling as f64) as f32 * plot_h).clamp(1., plot_h)
                }
            };
            let mut used_tok = 0u64;
            let mut segs: Vec<(f32, gpui::Hsla)> = Vec::new();
            for (name, _, role) in &top_agents {
                let v = day_by_agent[i].get(name).copied().unwrap_or(0);
                used_tok += v;
                if v > 0 {
                    segs.push((scale(v), theme::role(*role)));
                }
            }
            let rest = day_sum.saturating_sub(used_tok);
            if rest > 0 {
                segs.push((scale(rest), theme::role(ColorRole::Charts4)));
            }
            let stack_h: f32 = segs.iter().map(|(h, _)| *h).sum();
            let show_this_label = day_sum > 0
                && (show_all_bar_labels
                    || Some(i) == peak_idx
                    || (is_today && peak_idx.is_none_or(|p| i.abs_diff(p) >= 3)));
            let bar_stack = div()
                .relative()
                .flex()
                .flex_col_reverse()
                .w(px(bar_w))
                .children(segs.into_iter().enumerate().map(|(si, (h, fill))| {
                    div().w_full().h(px(h)).bg(fill).when(si > 0, |s| {
                        s.border_b_1().border_color(theme::role(ColorRole::Layer01))
                    })
                }))
                .when(is_today && stack_h > 0., |s| {
                    s.child(dashed_frame(theme::role(ColorRole::BorderStrong01)))
                });
            let bar_visual: gpui::AnyElement = if day_sum > 0 {
                let tip_txt = if label.is_empty() {
                    count(day_sum)
                } else {
                    format!("{label}: {}", count(day_sum))
                };
                Tooltip::new(SharedString::from(format!("usage-bar-tip-{i}")), bar_stack)
                    .content(tip_txt)
                    .into_any_element()
            } else {
                bar_stack.into_any_element()
            };
            div()
                .relative()
                .flex()
                .flex_1()
                .flex_col()
                .justify_end()
                .items_center()
                .h_full()
                .when(show_this_label, |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom(px(stack_h + 4.))
                            .whitespace_nowrap()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(ColorRole::TextSecondary))
                            .child(count(day_sum)),
                    )
                })
                .child(bar_visual)
                .when(!label.is_empty(), |d| {
                    d.child(
                        div()
                            .absolute()
                            .bottom(px(-22.))
                            .whitespace_nowrap()
                            .type_style(TypeStyle::Label01)
                            .text_color(theme::role(if is_today {
                                ColorRole::TextSecondary
                            } else {
                                ColorRole::TextHelper
                            }))
                            .child(label),
                    )
                })
        });

        let daily_card = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(12.))
            .py(px(16.))
            .px(px(20.))
            .bg(theme::role(ColorRole::Layer01))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_baseline()
                            .gap_x(px(12.))
                            .gap_y(px(4.))
                            .child(
                                div()
                                    .type_style(TypeStyle::HeadingCompact01)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(crate::tr("Tokens per day")),
                            )
                            .child(
                                div()
                                    .type_style(TypeStyle::Label01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(crate::tr(
                                        "as each agent reported them · dashed: today so far",
                                    )),
                            ),
                    )
                    .when(!top_agents.is_empty(), |d| d.child(legend)),
            )
            .child(
                div()
                    .relative()
                    .h(px(plot_h))
                    .mt(px(12.))
                    .ml(px(44.))
                    .mb(px(24.))
                    .child(tick_row(0., axis_count(0, ceiling), 0))
                    .child(tick_row(plot_h * 0.5, axis_count(mid, ceiling), 1))
                    .child(tick_row(plot_h, axis_count(ceiling, ceiling), 2))
                    .child(div().absolute().inset_0().flex().children(bars)),
            );

        // Right card: Subscription limits (480px).
        let limits = latest_limits(matching_sessions.iter().flat_map(|s| {
            self.used
                .get(&s.key)
                .into_iter()
                .flat_map(move |u| u.iter().map(move |x| (s.meta.agent.as_str(), x)))
        }));

        let usage_texts = UsageTexts {
            used: Rc::new(|n| crate::tr_with("%{n}% used", &[("n", &n)])),
            resets: Rc::new(|w| crate::tr_with("Resets %{when}", &[("when", &w)])),
            pace: [
                crate::tr("Ahead of pace"),
                crate::tr("On pace"),
                crate::tr("Under pace"),
            ],
            over: Rc::new(|t| crate::tr_with("Over pace · limit ~%{t}", &[("t", &t)])),
            tips: [
                crate::tr("Ahead of pace: spending faster than the window elapses"),
                crate::tr("On pace with the window"),
                crate::tr("Under pace: headroom left for the rest of the window"),
            ],
            line: crate::tr("The line is where even spending would be."),
        };

        let desk_accts = cx.entity();
        let mut limits_card = div()
            .flex()
            .flex_col()
            .map(|d| {
                if in_settings {
                    d.w_full()
                } else {
                    d.flex_none().w(px(480.))
                }
            })
            .gap(px(10.))
            .py(px(16.))
            .px(px(20.))
            .bg(theme::role(ColorRole::Layer01))
            .child(
                div()
                    .flex()
                    .items_baseline()
                    .child(
                        div()
                            .flex_1()
                            .type_style(TypeStyle::HeadingCompact01)
                            .text_color(theme::role(ColorRole::TextPrimary))
                            .child(crate::tr("Subscription limits")),
                    )
                    .child(
                        div()
                            .id("usage-manage-accounts")
                            .cursor_pointer()
                            .type_style(TypeStyle::BodyCompact01)
                            .text_color(theme::role(ColorRole::LinkPrimary))
                            .hover(|s| s.text_color(theme::role(ColorRole::LinkPrimaryHover)))
                            .child(crate::tr("Manage accounts"))
                            .on_click(move |_, window, cx| {
                                desk_accts.update(cx, |this, cx| {
                                    if !in_settings && let Some(h) = this.pages.usage_host {
                                        this.set_settings_host(h);
                                    }
                                    this.open_tab(Tab::Agents, window, cx);
                                });
                            }),
                    ),
            );

        if limits.is_empty() {
            limits_card = limits_card.child(
                div()
                    .py(px(12.))
                    .type_style(TypeStyle::Label01)
                    .text_color(theme::role(ColorRole::TextSecondary))
                    .child(crate::tr("No agent has reported subscription limits yet.")),
            );
        } else {
            for (idx, ((agent, _), (_, l))) in limits.iter().enumerate() {
                let reset = l.resets.map(store::time);
                let past = reset.is_some_and(|t| t <= now);
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "percentage clamped to 0..=100"
                )]
                let used_pct = if past {
                    0
                } else {
                    l.used
                        .map_or(0, |u| (u * 100.0).round().clamp(0.0, 100.0) as u32)
                };
                let elapsed = u32::from(l.elapsed_pct(now_secs).unwrap_or(50));
                let resets_label = match reset {
                    Some(t) if !past => when::until_reset(t, now, self.settings.twelve),
                    Some(_) => crate::tr("Reset since it was said").to_string(),
                    None => crate::tr("No reset time said").to_string(),
                };
                let mut bar = UsageWindowBar::new(
                    SharedString::from(format!("uwb-{idx}")),
                    format!("{} · {}", self.name_of(agent), l.name()),
                )
                .used(used_pct)
                .elapsed(elapsed)
                .resets(resets_label)
                .texts(usage_texts.clone());
                let (base_id, instance_acct) = crate::registry::instance(agent);
                let has_sibling_accounts = limits.keys().any(|(other, _)| {
                    other != agent && crate::registry::instance(other).0 == base_id
                });
                if let Some(acct) = instance_acct {
                    bar = bar.account(acct.to_owned());
                } else if has_sibling_accounts {
                    bar = bar.account(crate::tr("Default"));
                }
                limits_card = limits_card.child(bar);
            }
        }
        limits_card = limits_card.child(
            div()
                .mt_auto()
                .pt(px(2.))
                .type_style(TypeStyle::Label01)
                .text_color(theme::role(ColorRole::TextHelper))
                .child(crate::tr(
                    "The tick shows how much of each window has passed.",
                )),
        );

        // By model DataTable.
        let mut model_rows: Vec<((String, String), Took)> = by_model.into_iter().collect();
        model_rows.sort_by_key(|(_, t)| std::cmp::Reverse(t.total()));
        let rows: Vec<DataTableRow> = model_rows
            .iter()
            .enumerate()
            .map(|(i, ((model, agent), t))| {
                DataTableRow::new(format!("m-{i}"))
                    .cell("model", model.clone())
                    .cell("agent", agent.clone())
                    .cell("input", count(t.input))
                    .cell("cwrite", cell_count(t.wrote, t.has_wrote))
                    .cell("cache", cell_count(t.read, t.has_read))
                    .cell("output", count(t.output))
            })
            .collect();

        let footer = DataTableRow::new("all-models")
            .cell("model", crate::tr("All models"))
            .cell("agent", "")
            .cell("input", count(total_took.input))
            .cell("cwrite", cell_count(total_took.wrote, total_took.has_wrote))
            .cell("cache", cell_count(total_took.read, total_took.has_read))
            .cell("output", count(total_took.output));

        let empty = grand_total == 0
            && total_turns == 0
            && limit_pauses == 0
            && limits.is_empty()
            && rows.is_empty();
        let table = DataTable::new("usage-by-model")
            .size(TableSize::Xs)
            .sortable(false)
            .search(false)
            .page_size(10)
            .columns(vec![
                DataTableColumn::new("model", crate::tr("Model")),
                DataTableColumn::new("agent", crate::tr("Agent")),
                DataTableColumn::new("input", crate::tr("Input")).align_end(),
                DataTableColumn::new("cwrite", crate::tr("Cache write")).align_end(),
                DataTableColumn::new("cache", crate::tr("Cache read")).align_end(),
                DataTableColumn::new("output", crate::tr("Output")).align_end(),
            ])
            .rows(rows)
            .footer_row(footer);

        let q = query.trim();
        let parsed_q = crate::desk::rank::Query::new(q);
        let matches_q = |text: &str| crate::desk::rank::terms(&parsed_q, text, &[], true).is_some();
        let show_stats = !in_settings
            || q.is_empty()
            || matches_q("tokens turns threads cache limit pauses summary")
            || matches_q(&crate::tr("Tokens"))
            || matches_q(&crate::tr("Turns"))
            || matches_q(&crate::tr("Threads"))
            || matches_q(&crate::tr("Paused by limits"));
        let show_daily = !in_settings
            || q.is_empty()
            || matches_q("daily tokens chart graph usage")
            || matches_q(&crate::tr("Tokens per day"))
            || top_agents.iter().any(|(name, _, _)| matches_q(name));
        let show_limits = !in_settings
            || q.is_empty()
            || matches_q("subscription limits quota accounts pace")
            || matches_q(&crate::tr("Subscription limits"))
            || matches_q(&crate::tr("Manage accounts"))
            || limits
                .iter()
                .any(|((agent, label), _)| matches_q(&self.name_of(agent)) || matches_q(label));
        let show_models = !in_settings
            || q.is_empty()
            || matches_q("by model tokens input output cache")
            || matches_q(&crate::tr("By model"))
            || model_rows
                .iter()
                .any(|((m, a), _)| matches_q(m) || matches_q(a));
        let search_empty = in_settings
            && !q.is_empty()
            && !show_stats
            && !show_daily
            && !show_limits
            && !show_models;
        let settings_banner = in_settings
            .then(|| self.carbon_settings_banner(super::Tab::Usage, cx))
            .flatten();

        let page_id = if in_settings {
            self.page_id("settings-usage")
        } else {
            SharedString::from("usage-workspace")
        };
        let scroll_id = if in_settings {
            SharedString::from(format!("settings-page-scroll-{page_id}"))
        } else {
            SharedString::from("usage-workspace-scroll")
        };

        div()
            .id(page_id.clone())
            .flex_1()
            .min_h_0()
            .map(|d| {
                if in_settings {
                    d.pt(px(24.)).px(px(32.)).pb(px(48.))
                } else {
                    d
                }
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(if in_settings { 24. } else { 16. }))
                    .w_full()
                    .map(|d| {
                        if in_settings {
                            d.max_w(px(720.)).mx_auto()
                        } else {
                            d.max_w(px(1040.)).pt(px(28.)).pb(px(32.)).px(px(40.))
                        }
                    })
                    .child(if in_settings {
                        u0ui::t3::shell::WorkspacePageHeader::new(
                            (gpui::ElementId::from(page_id), "head"),
                            crate::tr("Usage"),
                        )
                        .settings(true)
                        .description(crate::tr(
                            "As each agent reported them; u0 adds no figures or prices.",
                        ))
                        .into_any_element()
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.))
                            .child(
                                div()
                                    .type_style(TypeStyle::Heading04)
                                    .text_color(theme::role(ColorRole::TextPrimary))
                                    .child(crate::tr("Usage")),
                            )
                            .child(
                                div()
                                    .type_style(TypeStyle::Body01)
                                    .text_color(theme::role(ColorRole::TextSecondary))
                                    .child(crate::tr(
                                        "As each agent reported them; u0 adds no figures or prices.",
                                    )),
                            )
                            .into_any_element()
                    })
                    .children(settings_banner)
                    .when(!search_empty, |col| {
                        col.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.))
                                .child(div().flex_none().child(switcher))
                                .child(div().w(px(168.)).flex_none().child(project_select))
                                .when(!in_settings, |d| {
                                    d.child(div().w(px(168.)).flex_none().child(machine_select))
                                }),
                        )
                    })
                    .map(|col| {
                        if search_empty {
                            use u0ui::components::empty::{
                                Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle,
                            };
                            let media = EmptyMedia::new();
                            let icon_color = media.icon_color();
                            return col.child(
                                Empty::new().child(
                                    EmptyHeader::new()
                                        .child(
                                            media.child(
                                                u0ui::icons::Icon::carbon(
                                                    u0ui::icons::CarbonIcon::Search,
                                                )
                                                .size_length(px(32.))
                                                .color(icon_color),
                                            ),
                                        )
                                        .child(EmptyTitle::new(crate::tr("No matching settings")))
                                        .child(EmptyDescription::new(crate::tr(
                                            "Try another word, or clear the search.",
                                        ))),
                                ),
                            );
                        }
                        if empty {
                            return col.child(self.usage_nothing(cx));
                        }
                        let charts_section = if in_settings {
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(16.))
                                .when(show_daily, |d| d.child(daily_card))
                                .when(show_limits, |d| d.child(limits_card))
                        } else {
                            div()
                                .flex()
                                .items_stretch()
                                .gap(px(24.))
                                .child(daily_card)
                                .child(limits_card)
                        };
                        col.when(show_stats, |d| d.child(stats))
                            .when(!in_settings || show_daily || show_limits, |d| {
                                d.child(charts_section)
                            })
                            .when(show_models, |c| {
                                c.child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.))
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .type_style(TypeStyle::HeadingCompact01)
                                                        .text_color(theme::role(
                                                            ColorRole::TextPrimary,
                                                        ))
                                                        .child(crate::tr("By model")),
                                                )
                                                .child(
                                                    div()
                                                        .type_style(TypeStyle::Label01)
                                                        .text_color(theme::role(
                                                            ColorRole::TextSecondary,
                                                        ))
                                                        .child(crate::tr(
                                                            "Tokens each agent reported; a dash where it reports none",
                                                        )),
                                                ),
                                        )
                                        .child(table),
                                )
                            })
                    }),
            )
            .overflow_y_scrollbar()
            .id(scroll_id)
    }

    /// No agent said anything in the period: said so, and from a day,
    /// the week a click away.
    fn usage_nothing(&self, cx: &mut Context<Self>) -> impl IntoElement {
        use u0ui::components::empty::{
            Empty, EmptyContent, EmptyDescription, EmptyHeader, EmptyTitle,
        };
        Empty::new()
            .child(
                EmptyHeader::new()
                    .child(EmptyTitle::new(crate::tr("Nothing said")))
                    .child(EmptyDescription::new(crate::tr(
                        "No agent said what a thread cost or took in this time. Not every agent says; u0 does not guess.",
                    ))),
            )
            .when(self.pages.period == Some(1), |e| {
                e.child(
                    EmptyContent::new().child(
                        Button::new("usage-7-days", crate::tr("Last 7 days (⇧⌘2)"))
                            .variant(ButtonVariant::Ghost)
                            .size(ButtonSize::Sm)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pages.period = Some(7);
                                cx.notify();
                            })),
                    ),
                )
            })
    }
}
