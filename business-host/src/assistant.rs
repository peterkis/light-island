//! Local help is a replaceable, self-contained answer source. Its only
//! argument is the user's question. It has no report or workbench handle.
pub(crate) trait AnswerSource {
    fn search(&self, question: &str) -> Answer;
}

pub struct Answer {
    pub references: Vec<&'static str>,
    pub chunks: Box<dyn Iterator<Item = String>>,
}

struct Topic {
    title: &'static str,
    terms: &'static [&'static str],
    text: &'static str,
}
const TOPICS: &[Topic] = &[
    Topic {
        title: "液态拖放",
        terms: &["拖", "拖出", "拖动", "拖开", "拖近", "脱离", "合为一体", "悬浮", "停放", "独立圆环", "液桥", "液态", "合并", "归位", "拆分", "drag"],
        text: "开始计时后收起主岛，按住时间读数向外拖。松手后计时器会停在主屏工作区。\n\n再次拖近主岛，看到液桥后松手即可合并。减弱动效时没有液桥，拖回主岛松手即可。拖动中按 Esc 可以取消，也可以从托盘菜单选择“悬浮单元归位”。",
    },
    Topic {
        title: "个人番茄钟",
        terms: &["计时","专注","番茄","暂停","继续","倒计时","timer","pomodoro"],
        text: "点击空闲的主岛，按播放键开始 25 分钟专注。收起后，剩余时间会出现在主岛上。点时间可以再次展开，暂停或结束本轮。\n\n关闭问答、检索窗口或工作台都不会重置这只个人计时器。",
    },
    Topic {
        title: "快捷键与工具入口",
        terms: &["快捷","热键","入口","唤醒","打开","冲突","键盘","ctrl","alt","键","工具"],
        text: "Ctrl + Alt + Space 展开灵动岛。Ctrl + Alt + Q 打开问答，Ctrl + Alt + L 打开检验报告检索。\n\n重复按快捷键会定位到已打开的窗口。若快捷键被其他程序占用，可以中键点击主岛，或右键点击托盘图标选择工具。",
    },
    Topic {
        title: "只读报告检索",
        terms: &["检验","搜索","报告","检索","筛选","lab","异常","编号"],
        text: "按 Ctrl + Alt + L，输入报告编号、标题或院区，按标记筛选。用方向键定位后按回车，也可以直接点击一行。\n\n尚未接入来源时，本机合成样例还支持按检验项目、缩写和日期搜索。接入后只查来源目录，空目录保持零条。只读详情最多显示 60 秒，重新唤醒不会续期。标记沿用来源，不提供诊疗建议。",
    },
    Topic {
        title: "动效设置",
        terms: &["动效","动画","减弱","悬停","光效","高光","系统设置"],
        text: "右键点击主岛进入设置，选择跟随系统、完整动效或减弱动效。开启减弱动效后仍能拖放和归并，但不会播放弹簧和液桥。\n\n托盘菜单还可以切换内缘高光与紧凑阴影。调整这些选项不会改写 Windows 系统设置。",
    },
    Topic {
        title: "隐私与阅读",
        terms: &["权限","隐私","清除","撤回","断开","关闭","阅读","版本","离线","保温"],
        text: "详情只在当前授权和版本下可见。关闭窗口时结束本窗口的任务和阅读会话。只读来源撤回、断开或版本变化时，旧内容会失效。\n\n工具短暂保温只为了更快启动下次使用，不保留上次的对话和报告。",
    },
    Topic {
        title:"渲染方式",
        terms:&["显卡","gpu","cpu","渲染","内存","性能","gpui"],
        text:"主岛通常使用 CPU 常驻。首次打开问答或报告检索时才启动图形宿主，两扇窗口可以共用它。\n\n最后一扇工具窗口关闭后，默认保温 30 秒再退出。显卡不可用时，工具可切换到软件兼容模式。",
    },
];

pub const SUGGESTIONS: [&str; 3] = ["如何拖出计时器？", "如何检索报告？", "有哪些快捷键？"];

pub struct LocalGuide;
impl AnswerSource for LocalGuide {
    fn search(&self, question: &str) -> Answer {
        let lower = question.to_lowercase();
        let mut hits = TOPICS
            .iter()
            .filter_map(|topic| {
                let score = topic
                    .terms
                    .iter()
                    .filter(|s| lower.contains(**s))
                    .map(|s| s.chars().count())
                    .sum::<usize>();
                (score > 0).then_some((score, topic))
            })
            .collect::<Vec<_>>();
        hits.sort_by_key(|a| std::cmp::Reverse(a.0));
        let mut references = Vec::new();
        let body = if hits.is_empty() {
            "本地使用说明里没有匹配内容。可以试试“如何拖出计时器”“如何检索报告”或“有哪些快捷键”。\n\n这是离线检索演示，不连接模型、网络或报告数据。".to_string()
        } else {
            let topics = if ["以及", "同时", "和", "并", "、", "，", "还有"]
                .iter()
                .any(|t| lower.contains(t))
            {
                2
            } else {
                1
            };
            hits.iter()
                .take(topics)
                .map(|(_, topic)| {
                    references.push(topic.title);
                    if topics == 1 {
                        topic.text.to_owned()
                    } else {
                        format!("{}\n{}", topic.title, topic.text)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        };
        let chars = body.chars().collect::<Vec<_>>();
        let chunks = chars
            .chunks(2)
            .map(|p| p.iter().collect::<String>())
            .collect::<Vec<_>>();
        Answer {
            references,
            chunks: Box::new(chunks.into_iter()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Phase {
    #[default]
    Empty,
    Streaming,
    Complete,
    Stopped,
}

#[derive(Default)]
pub struct Conversation {
    pub question: String,
    pub text: String,
    pub references: Vec<&'static str>,
    pub phase: Phase,
    pub generation: u64,
    source: Option<Box<dyn Iterator<Item = String>>>,
}
impl Conversation {
    pub fn ask(&mut self, source: &dyn AnswerSource, input: &str) -> bool {
        let query = input.trim();
        if query.is_empty() || query.chars().count() > 512 {
            return false;
        }
        let Answer { chunks, references } = source.search(query);
        self.generation += 1;
        self.text.clear();
        self.question = query.to_string();
        self.references = references;
        self.phase = Phase::Streaming;
        self.source = Some(chunks);
        true
    }
    pub fn step(&mut self, generation: u64) -> bool {
        if self.generation != generation || self.phase != Phase::Streaming {
            return false;
        }
        if let Some(piece) = self.source.as_mut().and_then(|s| s.next()) {
            self.text.push_str(&piece);
            true
        } else {
            self.source = None;
            self.phase = Phase::Complete;
            false
        }
    }
    pub fn cancel(&mut self) -> bool {
        if self.phase != Phase::Streaming {
            return false;
        }
        self.generation += 1;
        self.phase = Phase::Stopped;
        self.source = None;
        true
    }
    pub fn clear(&mut self) {
        *self = Self {
            generation: self.generation + 1,
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn questions_are_local_and_cancelled_tokens_cannot_affect_another_question() {
        let mut c = Conversation::default();
        assert!(!c.ask(&LocalGuide, "　 "));
        assert!(!c.ask(&LocalGuide, &"字".repeat(513)));
        assert!(c.ask(&LocalGuide, "如何拖出计时器？"));
        let n = c.generation;
        assert!(c.step(n));
        assert!(c.cancel());
        assert!(!c.step(n));
        assert!(c.ask(&LocalGuide, "报告"));
        assert!(!c.step(n));
        while c.step(c.generation) {}
        assert!(c.text.contains("Ctrl + Alt + L"));
        assert!(!c.text.contains("液桥"));
        assert_eq!(c.phase, Phase::Complete);
        c.clear();
        assert!(c.question.is_empty() && c.references.is_empty() && c.text.is_empty());
    }
    #[test]
    fn a_specific_drag_question_leads_with_drag_instructions() {
        let answer = LocalGuide.search("如何拖出计时器？");
        assert_eq!(answer.references, vec!["液态拖放"]);
        let answer = LocalGuide.search("如何拖出计时器以及暂停和恢复计时");
        assert_eq!(answer.references.len(), 2);
    }
    #[test]
    fn unknown_query_does_not_echo_user_material() {
        let mut c = Conversation::default();
        c.ask(&LocalGuide, "XYZ-7349");
        while c.step(c.generation) {}
        assert!(!c.text.contains("XYZ-7349"));
        assert!(c.references.is_empty());
    }
}
