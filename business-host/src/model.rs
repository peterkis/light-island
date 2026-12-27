use crate::{
    assistant::{Conversation, LocalGuide, Phase},
    business_wire::{Catalog, Command, Tool},
    reports::{Filter, Search},
};
use std::time::Duration;

pub enum Page {
    Ask(Conversation),
    Reports(Search),
}

/// One object per window, dropped when the window is closed. There is no
/// process-wide transcript, selection, search history or reader cache.
pub struct Session {
    pub id: u64,
    pub page: Page,
    pub cursor: usize,
    pub reduced: bool,
}
impl Session {
    pub fn new(tool: Tool, id: u64, reduced: bool) -> Self {
        Self {
            id,
            reduced,
            cursor: 0,
            page: match tool {
                Tool::Ask => Page::Ask(Conversation::default()),
                Tool::Reports => Page::Reports(Search::default()),
            },
        }
    }
    pub fn tool(&self) -> Tool {
        match self.page {
            Page::Ask(_) => Tool::Ask,
            Page::Reports(_) => Tool::Reports,
        }
    }
    pub fn input_limit(&self) -> usize {
        match self.page {
            Page::Ask(_) => 512,
            Page::Reports(_) => 128,
        }
    }
    pub fn query(&mut self, query: &str, filter: Option<Filter>) {
        if let Page::Reports(r) = &mut self.page {
            self.cursor = 0;
            if let Some(s) = r.filter(self.id, query, filter.unwrap_or(r.filter)) {
                crate::send(s);
            }
        }
    }
    pub fn select(&mut self, index: usize) {
        if let Page::Reports(r) = &mut self.page {
            if index >= r.visible.len() {
                return;
            }
            self.cursor = index;
            for event in r.select(self.id, index, crate::now()) {
                crate::send(event);
            }
        }
    }
    pub fn submit(&mut self, query: &str) -> bool {
        match &mut self.page {
            Page::Ask(c) => c.ask(&LocalGuide, query),
            Page::Reports(_) => {
                self.select(self.cursor);
                false
            }
        }
    }
    pub fn cancel(&mut self) -> bool {
        match &mut self.page {
            Page::Ask(c) => c.cancel(),
            Page::Reports(r) if r.loading || r.report.is_some() => {
                if let Some(s) = r.clear_detail(self.id) {
                    crate::send(s);
                }
                true
            }
            _ => false,
        }
    }
    pub fn clear(&mut self) {
        if let Page::Ask(c) = &mut self.page {
            c.clear()
        } else {
            self.query("", Some(Filter::All))
        }
    }
    pub fn accept(&mut self, cmd: Command, protect: impl FnOnce() -> bool) -> bool {
        let Page::Reports(r) = &mut self.page else {
            return false;
        };
        match cmd {
            Command::Catalog {
                window,
                generation,
                mut catalog,
            } if window == self.id && generation > r.generation => {
                if matches!(&catalog,Catalog::Online(v) if !v.is_empty()) && !protect() {
                    catalog = Catalog::Blocked;
                }
                self.cursor = 0;
                r.scope(generation, catalog);
                true
            }
            Command::Result {
                window,
                generation,
                ticket,
                report,
                expires,
            } if window == self.id => {
                r.accept(generation, ticket, report, expires, crate::now());
                false
            }
            _ => false,
        }
    }
    pub fn mask(&mut self) {
        if let Page::Reports(r) = &mut self.page {
            r.mask();
        }
    }
    pub fn interact(&mut self) {
        if let Page::Reports(r) = &mut self.page {
            r.interact(crate::now());
        }
    }
    pub fn deadline(&self) -> Option<Duration> {
        match &self.page {
            Page::Ask(c) if c.phase == Phase::Streaming => {
                Some(Duration::from_millis(if self.reduced { 60 } else { 28 }))
            }
            Page::Reports(r) => r
                .next_tick()
                .map(|t| Duration::from_millis(t.saturating_sub(crate::now()).clamp(1, 1000))),
            _ => None,
        }
    }
    pub fn step(&mut self) {
        match &mut self.page {
            Page::Ask(c) => {
                for _ in 0..if self.reduced { 4 } else { 1 } {
                    if !c.step(c.generation) {
                        break;
                    }
                }
            }
            Page::Reports(r) => {
                r.expire(self.id, crate::now());
            }
        }
    }
}

pub fn target(cmd: &Command) -> Option<Tool> {
    match cmd {
        Command::Show { tool, .. } | Command::Dismiss { tool, .. } => Some(*tool),
        Command::Result { .. } | Command::Catalog { .. } => Some(Tool::Reports),
        Command::Quit {} => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_view_owns_its_tasks_and_requires_an_exact_window() {
        let mut chat = Session::new(Tool::Ask, 1, false);
        let mut list = Session::new(Tool::Reports, 2, false);
        let data = |w| Command::Catalog {
            window: w,
            generation: 3,
            catalog: Catalog::Local,
        };
        assert!(chat.submit("请问快捷键？"));
        assert!(!chat.accept(data(1), || panic!()));
        assert!(!list.accept(data(1), || panic!()));
        assert!(list.accept(data(2), || panic!()));
        list.select(2);
        assert!(list.deadline().is_some());
        assert!(chat.cancel());
        assert!(chat.deadline().is_none());
        assert!(list.deadline().is_some());
        assert!(list.cancel());
        assert!(list.deadline().is_none());
    }

    #[test]
    fn protected_data_must_not_be_installed_before_affinity_succeeds() {
        let mut list = Session::new(Tool::Reports, 1, false);
        let row = crate::business_wire::Card {
            id: "X".into(),
            title: "合成".into(),
            site: "A".into(),
            version: 1,
            flags: 0,
        };
        let msg = Command::Catalog {
            window: 1,
            generation: 1,
            catalog: Catalog::Online(vec![row]),
        };
        list.accept(msg, || false);
        let Page::Reports(search) = list.page else {
            panic!()
        };
        assert!(search.rows.is_empty());
        assert_eq!(search.source, crate::reports::Source::Blocked);
    }
}
