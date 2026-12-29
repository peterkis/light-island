//! Only a current catalog slot can start a source read. The owning island
//! validates the identity and revision again before it lets a result through.
use crate::business_wire::{Card, Catalog, Detail, Finding, Signal, READ_MS};
use serde_json::Value;

pub const SAMPLE_COUNT: usize = 1200;
pub const SEARCH_HINT: &str = "搜索报告编号、标题或院区";
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Filter {
    #[default]
    All,
    Flagged,
    Normal,
}
impl Filter {
    pub const ALL: [Self; 3] = [Self::All, Self::Flagged, Self::Normal];
    pub fn title(self) -> &'static str {
        match self {
            Self::All => "全部",
            Self::Flagged => "有标记",
            Self::Normal => "无标记",
        }
    }
    fn accepts(self, n: usize) -> bool {
        match self {
            Self::All => true,
            Self::Flagged => n != 0,
            Self::Normal => n == 0,
        }
    }
}

pub struct Row {
    pub card: Card,
    pub at: String,
    search: String,
    kind: Option<usize>,
}
struct Sample {
    name: &'static str,
    rows: &'static [usize],
    normal: bool,
}
const TEMPLATES: [Sample; 6] = [
    Sample {
        name: "血常规",
        rows: &[0, 1, 3, 4],
        normal: false,
    },
    Sample {
        name: "肝功能",
        rows: &[5, 6, 7],
        normal: true,
    },
    Sample {
        name: "C 反应蛋白",
        rows: &[2],
        normal: false,
    },
    Sample {
        name: "血常规与肝功能",
        rows: &[0, 1, 3, 4, 5, 6, 7],
        normal: true,
    },
    Sample {
        name: "血常规与 CRP",
        rows: &[0, 1, 2, 3, 4],
        normal: false,
    },
    Sample {
        name: "C 反应蛋白",
        rows: &[2],
        normal: true,
    },
];

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../shared/lab-fixtures.json"))
        .expect("bundled synthetic fixture")
}
fn items<'a>(source: &'a Value, t: &Sample) -> impl Iterator<Item = &'a Value> {
    let rows = &source[if t.normal { "normal" } else { "baseline" }]["items"];
    t.rows.iter().map(move |&i| &rows[i])
}
fn samples() -> Vec<Row> {
    let all = fixture();
    let desc = TEMPLATES
        .iter()
        .map(|t| {
            let flags = items(&all, t)
                .filter(|r| matches!(r["flag"].as_str(), Some("H" | "L" | "A")))
                .count();
            let mut terms = String::new();
            for a in items(&all, t) {
                terms += &format!(" {} {}", a["name"], a["abbr"]);
            }
            (flags, terms)
        })
        .collect::<Vec<_>>();
    (0..SAMPLE_COUNT)
        .map(|i| {
            let k = i % TEMPLATES.len();
            let id = format!("DEMO-{:04}", SAMPLE_COUNT - i);
            let title = TEMPLATES[k].name.to_owned();
            let site =
                ["一院区 · 检验科", "二院区 · 检验科", "门诊 · 检验科"][(i / 5) % 3].to_owned();
            let at = format!(
                "2026-12-{:02} {:02}:{:02}",
                25 - i / 48,
                23 - (i / 2) % 24,
                if i % 2 == 0 { 30 } else { 0 }
            );
            let search = format!("{id} {title} {site} {at} {}", desc[k].1).to_lowercase();
            Row {
                card: Card {
                    id,
                    title,
                    site,
                    version: 1,
                    flags: desc[k].0,
                },
                at,
                search,
                kind: Some(k),
            }
        })
        .collect()
}
fn sample_detail(row: &Row, index: usize) -> Detail {
    let fixture = fixture();
    let text = |v: &Value| {
        v.as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| v.to_string())
    };
    let rows = items(&fixture, &TEMPLATES[index])
        .map(|v| Finding {
            name: text(&v["name"]),
            code: text(&v["abbr"]),
            unit: text(&v["unit"]),
            value: text(&v["value"]),
            flag: text(&v["flag"]),
            reference: format!("{} – {}", v["lo"], v["hi"]),
        })
        .collect();
    Detail {
        id: row.card.id.clone(),
        title: row.card.title.clone(),
        origin: row.card.site.clone(),
        version: 1,
        sample: "静脉血".into(),
        at: row.at.clone(),
        rows,
    }
}

#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    #[default]
    Waiting,
    Demo,
    Live,
    Blocked,
}
#[derive(Default)]
pub struct Search {
    pub source: Source,
    pub rows: Vec<Row>,
    pub visible: Vec<usize>,
    pub filter: Filter,
    pub query: String,
    pub selected: Option<usize>,
    pub report: Option<Detail>,
    pub notice: &'static str,
    pub expires: Option<u64>,
    pub generation: u64,
    pub ticket: u64,
    pub loading: bool,
    pub masked: bool,
    mask_at: u64,
}
impl Search {
    pub fn title(&self) -> &'static str {
        match self.source {
            Source::Waiting => "正在连接主岛",
            Source::Demo => "本机合成样例",
            Source::Live => "在线合成来源",
            Source::Blocked => "来源不可用",
        }
    }
    pub fn empty_online_catalog(&self) -> bool {
        self.source == Source::Live && self.rows.is_empty()
    }
    pub fn scope(&mut self, generation: u64, catalog: Catalog) {
        if generation <= self.generation {
            return;
        }
        let (source, rows) = match catalog {
            Catalog::Blocked => (Source::Blocked, vec![]),
            Catalog::Online(v) => (
                Source::Live,
                v.into_iter()
                    .map(|card| {
                        let search =
                            format!("{} {} {}", card.id, card.title, card.site).to_lowercase();
                        Row {
                            card,
                            search,
                            at: String::new(),
                            kind: None,
                        }
                    })
                    .collect(),
            ),
            Catalog::Local => (Source::Demo, samples()),
        };
        *self = Self {
            generation,
            ticket: self.ticket + 1,
            source,
            visible: (0..rows.len()).collect(),
            rows,
            ..Self::default()
        };
    }
    pub fn clear_detail(&mut self, window: u64) -> Option<Signal> {
        let cancel = self.loading.then_some(Signal::Cancel {
            window,
            ticket: self.ticket,
        });
        self.ticket += 1;
        self.selected = None;
        self.loading = false;
        self.report = None;
        self.masked = false;
        self.mask_at = 0;
        self.expires = None;
        self.notice = "";
        cancel
    }
    pub fn filter(&mut self, window: u64, query: &str, filter: Filter) -> Option<Signal> {
        let signal = self.clear_detail(window);
        self.query = query.chars().take(128).collect::<String>().to_lowercase();
        self.filter = filter;
        let terms = self.query.split_whitespace().collect::<Vec<_>>();
        self.visible = self
            .rows
            .iter()
            .enumerate()
            .filter_map(|(i, r)| {
                (filter.accepts(r.card.flags) && terms.iter().all(|s| r.search.contains(s)))
                    .then_some(i)
            })
            .collect();
        signal
    }
    // An explicit selection starts a read or reveals the same unexpired one.
    // A duplicate wake never calls this method.
    pub fn select(&mut self, window: u64, index: usize, now: u64) -> Vec<Signal> {
        let Some(&slot) = self.visible.get(index) else {
            return vec![];
        };
        if self.selected == Some(slot) && (self.loading || self.report.is_some()) {
            self.reveal(now);
            return vec![];
        }
        let mut out = self.clear_detail(window).into_iter().collect::<Vec<_>>();
        let row = &self.rows[slot];
        self.selected = Some(slot);
        if let Some(k) = row.kind {
            self.report = Some(sample_detail(row, k));
            self.expires = Some(now + READ_MS);
            self.mask_at = now + MASK_MS;
        } else if self.source == Source::Live {
            self.loading = true;
            out.push(Signal::Read {
                window,
                generation: self.generation,
                ticket: self.ticket,
                slot,
            });
        }
        out
    }
    pub fn accept(
        &mut self,
        generation: u64,
        ticket: u64,
        report: Option<Detail>,
        expires: u64,
        now: u64,
    ) {
        if self.source != Source::Live
            || self.generation != generation
            || self.ticket != ticket
            || !self.loading
        {
            return;
        }
        self.loading = false;
        let current = self.selected.and_then(|i| self.rows.get(i));
        if let Some(detail) = report.filter(|d| {
            now < expires
                && d.rows.len() <= 128
                && current.is_some_and(|r| d.id == r.card.id && d.version == r.card.version)
        }) {
            self.report = Some(detail);
            self.expires = Some(expires.min(now + READ_MS));
            self.mask_at = now + MASK_MS;
        } else {
            self.masked = false;
            self.notice = "报告已失效或暂时不可用，请重新选择";
        }
    }
    pub fn shown(&self) -> Option<&Detail> {
        self.report.as_ref().filter(|_| !self.masked)
    }
    pub fn mask(&mut self) {
        self.masked = self.report.is_some() || self.loading;
    }
    /// Only a direct reading gesture can extend visibility. A new focus
    /// event or a repeated global shortcut does not count as an unlock.
    pub fn reveal(&mut self, now: u64) {
        if self.expires.is_some_and(|t| now < t) && self.report.is_some() {
            self.masked = false;
            self.mask_at = now + MASK_MS;
        }
    }
    pub fn interact(&mut self, now: u64) {
        if !self.masked && now < self.mask_at {
            self.mask_at = now + MASK_MS;
        }
    }
    pub fn next_tick(&self) -> Option<u64> {
        self.expires
            .map(|t| if self.masked { t } else { t.min(self.mask_at) })
    }
    pub fn expire(&mut self, window: u64, now: u64) -> bool {
        if self.expires.is_some_and(|t| now >= t) {
            self.clear_detail(window);
            self.notice = "阅读已结束，详情已清除";
            return true;
        }
        if self.report.is_some() && now >= self.mask_at {
            self.mask();
        }
        false
    }
}

const MASK_MS: u64 = 8000;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn empty_online_catalog_never_falls_back_to_local_samples() {
        let mut m = Search::default();
        m.scope(1, Catalog::Local);
        m.select(1, 0, 10);
        assert!(m.shown().is_some());
        m.scope(2, Catalog::Online(vec![]));
        assert_eq!(m.source, Source::Live);
        assert!(m.rows.is_empty() && m.visible.is_empty() && m.shown().is_none());
        assert!(m.select(1, 0, 20).is_empty() && m.selected.is_none());
        m.scope(3, Catalog::Online(vec![card()]));
        m.select(1, 0, 30);
        let ticket = m.ticket;
        m.scope(4, Catalog::Online(vec![]));
        m.accept(3, ticket, Some(reply()), 200, 40);
        m.scope(1, Catalog::Local);
        assert_eq!(m.source, Source::Live);
        assert!(m.rows.is_empty() && !m.loading && m.report.is_none());
    }

    #[test]
    fn an_empty_source_is_distinct_from_a_filter_miss_and_a_blocked_source() {
        let mut m = Search::default();
        m.scope(1, Catalog::Online(vec![]));
        assert!(m.empty_online_catalog());
        m.scope(2, Catalog::Online(vec![card()]));
        m.filter(1, "WBC", Filter::All);
        assert!(m.visible.is_empty() && !m.empty_online_catalog());
        m.filter(1, "L-77 检验 甲", Filter::All);
        assert_eq!(m.visible, vec![0]);
        m.scope(3, Catalog::Blocked);
        assert!(!m.empty_online_catalog());
    }

    #[test]
    fn background_reply_is_masked_and_visibility_never_extends_the_deadline() {
        let mut m = Search::default();
        m.scope(4, Catalog::Online(vec![card()]));
        m.select(1, 0, 100);
        m.mask();
        m.accept(4, m.ticket, Some(reply()), 60100, 200);
        assert!(m.report.is_some() && m.shown().is_none());
        m.reveal(300);
        assert!(m.shown().is_some());
        m.interact(8000);
        assert_eq!(m.next_tick(), Some(16000));
        assert!(!m.expire(1, 16000));
        assert!(m.shown().is_none());
        m.interact(19000);
        assert!(m.masked);
        m.select(1, 0, 25000);
        assert!(m.shown().is_some());
        m.mask();
        m.reveal(60100);
        assert!(m.masked);
        assert!(m.expire(1, 60100));
        assert!(m.report.is_none() && !m.masked);
    }
    fn card() -> Card {
        Card {
            id: "L-77".into(),
            title: "检验样例".into(),
            site: "甲".into(),
            version: 1,
            flags: 0,
        }
    }
    fn reply() -> Detail {
        Detail {
            id: "L-77".into(),
            title: String::new(),
            origin: String::new(),
            version: 1,
            sample: String::new(),
            at: String::new(),
            rows: vec![],
        }
    }
    #[test]
    fn local_search_filter_and_deadline_do_not_depend_on_keepalive() {
        let mut m = Search::default();
        m.scope(1, Catalog::Local);
        assert_eq!(m.rows.len(), SAMPLE_COUNT);
        m.filter(3, " WbC 一院 ", Filter::Flagged);
        assert!(!m.visible.is_empty());
        assert!(m.visible.iter().all(|&i| m.rows[i].card.flags > 0));
        assert!(m.select(3, 0, 100).is_empty());
        assert!(m.report.is_some());
        m.select(3, 0, 1200);
        assert_eq!(m.expires, Some(100 + READ_MS));
        assert!(m.expire(3, 100 + READ_MS));
        assert!(m.report.is_none());
        m.filter(3, "不存在的记录", Filter::All);
        assert!(m.visible.is_empty());
    }
    #[test]
    fn changes_drop_pending_and_old_replies_never_restore_a_read() {
        let mut m = Search::default();
        m.scope(1, Catalog::Online(vec![card()]));
        let events = m.select(2, 0, 10);
        let id = m.ticket;
        assert!(matches!(events[0], Signal::Read { window: 2, .. }));
        assert!(matches!(
            m.filter(2, "", Filter::All),
            Some(Signal::Cancel { .. })
        ));
        m.select(2, 0, 100);
        m.accept(1, id, Some(reply()), 202, 101);
        assert!(m.report.is_none());
        m.accept(1, m.ticket, Some(reply()), 202, 101);
        assert!(m.report.is_some());
        m.scope(2, Catalog::Blocked);
        assert!(m.report.is_none() && m.rows.is_empty() && m.query.is_empty());
        m.scope(1, Catalog::Local);
        assert!(m.rows.is_empty());
    }
    #[test]
    fn late_wrong_version_or_replaced_selection_is_rejected() {
        let mut m = Search::default();
        m.scope(5, Catalog::Online(vec![card()]));
        m.select(4, 0, 10);
        m.accept(5, m.ticket, Some(reply()), 500, 500);
        assert!(m.report.is_none());
        m.select(4, 0, 1000);
        let mut wrong = reply();
        wrong.version += 1;
        m.accept(5, m.ticket, Some(wrong), 2200, 1100);
        assert!(m.report.is_none() && !m.loading);
    }
}
