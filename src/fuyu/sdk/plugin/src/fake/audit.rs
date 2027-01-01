mod copy;
mod width;

use std::collections::{BTreeMap, BTreeSet};

use fuyu_api::{Frame, Inbound, Point, Surface};
use fuyu_view::{
    BadgeKind, Broken, Button, CanvasOp, Control, Figure, List, Menu, MenuGroup, Node, OpenOn, Opt, Row, Rows, Section,
    Selection, Span, Sung, check, check_rows,
};

use self::copy::{check_copy, sections_of};
use self::width::{NARROW_CONTENT_PX, button_title, icon_desc, is_unwrapped_row, row_estimated_width};
use super::Fake;
use super::find::{Found, walk};
use crate::Plugin;

const VIRTUAL_SAMPLE_ROWS: u32 = 50;

/// 插件界面支持的两种语言：简体中文与英文。测试里可循环调用 [`Fake::audit`] 逐一检查。
pub const LOCALES: [&str; 2] = ["zh-CN", "en"];

impl<P: Plugin> Fake<P> {
    /// 检查当前语言下指定界面的四类常见问题，把整页发现的问题全部收齐后一次 panic 列出：
    ///
    /// 1. 文案：看得见或读得出的文字里残留未翻出的 `段.键`、未填上的 `{占位}`，以及 `en` 语言下出现的汉字。
    /// 2. 读屏名字：只有图标的按钮缺少非空 `name`，或标签页、选项、下拉项、菜单项及其他可交互元素缺少名字。
    /// 3. 只靠键盘：悬停或按住才打开的弹层里放了交互控件，或触发件本身能点。拖入、拖出文件和悬停卡上的按钮当作快捷方式，不查：同一件事能不能用键盘做完，要插件自己写测试。
    /// 4. 窄窗口：不换行的横排（`row` 且未开 `wrap`）在 440 像素内容区下是否溢出；注意宽度按字符数和固定内边距做粗略估算（英文字符 7 像素、汉字和全角 13 像素、按钮左右内边距 24 像素、图标 20 像素、默认间隔 8 像素），并非真实字体排版宽度。
    ///
    /// 虚拟列表（`total` 大于树内已有行数）会自动通过 [`Fake::rows`] 取前 50 行一并检查。
    pub fn audit(&mut self, surface: &Surface) {
        let mut auditor = Auditor {
            sections: sections_of(P::TEXT),
            english: self.locale == "en" || self.locale.starts_with("en-"),
            fetched: BTreeMap::new(),
            issues: Vec::new(),
            in_preview: false,
        };
        match surface.point {
            Point::Banner => {
                let banner = self.banner(&surface.id).unwrap_or_else(|| panic!("没有叫 {} 的横幅", surface.id));
                if let Some(c) = &banner.content
                    && let Err(e) = check(c)
                    && !matches!(e, Broken::Unnamed(_))
                {
                    panic!("{e}");
                }
                let place = format!("横幅 \"{}\"", surface.id);
                auditor.require_named(&place, &banner.title, "横幅标题不能为空");
                auditor.copy_at(&place, "标题", &banner.title);
                auditor.copy_at(&place, "正文", &banner.body);
                for (i, b) in banner.buttons.iter().enumerate() {
                    auditor.audit_button(&format!("{place} -> 按钮#{i}"), b);
                }
                if let Some(c) = &banner.content {
                    auditor.audit_node(&place, c);
                }
                auditor.finish(surface, &self.locale);
                return;
            }
            Point::Collapsed => {
                let trail = self.trail(&surface.id).unwrap_or_else(|| panic!("没有叫 {} 的收起条", surface.id));
                let place = auditor.named_spot("", "收起条", &surface.id, &trail.name);
                auditor.copy_at(&place, "文字", &trail.text);
                if let Some(sung) = &trail.sung {
                    auditor.audit_sung(&place, &trail.text, sung);
                }
                auditor.finish(surface, &self.locale);
                return;
            }
            Point::Line => {
                let line = self.line(&surface.id).unwrap_or_else(|| panic!("没有叫 {} 的浮条", surface.id));
                auditor.check_spans(&format!("浮条 \"{}\"", surface.id), &line.spans);
                auditor.finish(surface, &self.locale);
                return;
            }
            Point::Hover => {
                let hover = self.hover(&surface.id).unwrap_or_else(|| panic!("没有叫 {} 的悬停卡", surface.id));
                let place = format!("悬停卡 \"{}\"", surface.id);
                auditor.require_named(&place, &hover.title, "悬停卡标题不能为空");
                auditor.copy_at(&place, "标题", &hover.title);
                auditor.copy_at(&place, "说明", &hover.body);
                auditor.copy_at(&place, "小标签", &hover.badge);
                for (i, b) in hover.buttons.iter().enumerate() {
                    auditor.audit_button(&format!("{place} -> 按钮#{i}"), b);
                }
                auditor.finish(surface, &self.locale);
                return;
            }
            _ => {}
        }

        let frame = Frame::new(640, 360, true);
        let tree: Node = self.ask(|id| Inbound::Render { id, surface: surface.clone(), frame });
        self.forget_gone(surface, &tree);
        let tree_check = check(&tree);
        if let Err(e) = &tree_check
            && !matches!(e, Broken::Unnamed(_))
        {
            panic!("{e}");
        }

        let mut virtual_lists = Vec::new();
        walk(&tree, None, &mut |found| {
            if let Found::Other(Node::List(l)) = found
                && (l.total as usize) > l.rows.len()
            {
                virtual_lists.push((l.id.clone(), l.total, l.rows.clone()));
            }
        });
        for (id, total, mut all) in virtual_lists {
            let rows = if tree_check.is_ok() {
                self.rows(surface, &id, 0, VIRTUAL_SAMPLE_ROWS)
            } else {
                let (from, to) = (u32::try_from(all.len()).unwrap_or(u32::MAX), VIRTUAL_SAMPLE_ROWS.min(total));
                if from < to {
                    let asked: Rows = self.ask(|req| Inbound::Rows {
                        id: req,
                        surface: surface.clone(),
                        list: id.clone(),
                        from,
                        to,
                    });
                    if let Err(e) = check_rows(&asked.rows)
                        && !matches!(e, Broken::Unnamed(_))
                    {
                        panic!("{e}");
                    }
                    assert!(!asked.rows.is_empty(), "列表 {id} 报了 {total} 行，rows 却没给第 {from} 到 {to} 行");
                    all.extend(asked.rows);
                }
                all
            };
            auditor.fetched.insert(id, rows);
        }

        auditor.audit_node("根", &tree);
        auditor.finish(surface, &self.locale);
    }
}

fn first_interactive(node: &Node) -> Option<String> {
    match node {
        Node::Button(b) => Some(format!("按钮 \"{}\"", button_title(b))),
        Node::Toggle(t) => Some(format!("开关 \"{}\"", t.label)),
        Node::Choice(c) => Some(format!("选项组 \"{}\"", c.name)),
        Node::Select(s) => Some(format!("下拉 \"{}\"", s.name)),
        Node::Slider(s) => Some(format!("滑条 \"{}\"", s.name)),
        Node::Tabs(t) => Some(format!("标签条 \"{}\"", t.name)),
        Node::Input(i) => Some(format!("输入框 \"{}\"", i.key)),
        Node::Textarea(a) => Some(format!("多行输入框 \"{}\"", a.key)),
        Node::Form(_) => Some("表单".into()),
        Node::List(l) => Some(format!("列表 \"{}\"", l.id)),
        Node::Menu(m) => Some(format!("菜单 \"{}\"", if m.label.is_empty() { &m.name } else { &m.label })),
        Node::Table(t) => Some(format!("表格 \"{}\"", t.id)),
        Node::Timeline(t) => Some(format!("时间线 \"{}\"", t.id)),
        Node::Calendar(c) => Some(format!("月历 \"{}\"", c.name)),
        Node::Viewer(v) => Some(format!("看图框 \"{}\"", v.name)),
        Node::Popover(p) => Some(format!("弹层 \"{}\"", p.name)),
        Node::Code(_) => Some("代码块".into()),
        Node::Diff(d) if d.lines > 0 => Some(format!("改动块 \"{}\"", d.name)),
        Node::Markdown(m) if m.lines > 0 || ["http://", "https://", "mailto:"].iter().any(|p| m.source.contains(p)) => {
            Some("Markdown".into())
        }
        Node::Image(img) if !img.on.is_empty() => Some(format!("可点击图片 \"{}\"", img.name)),
        Node::Chart(c) if !c.on_pick.is_empty() => Some(format!("可点击图表 \"{}\"", c.name)),
        Node::TimedText(t) if !t.on_pick.is_empty() && t.rows > 0 => Some(format!("可点击走字 \"{}\"", t.name)),
        Node::Text(t) if t.spans.iter().any(|s| !s.link.is_empty()) => Some("带链接文字".into()),
        Node::Empty(e) => e.action.as_deref().map(|b| format!("按钮 \"{}\"", button_title(b))),
        Node::Stack(s) if !s.on.is_empty() => Some(format!("可点击区块 \"{}\"", s.name)),
        Node::Stack(s) if s.open.is_some() => Some(format!("可折叠区块 \"{}\"", s.title)),
        Node::Stack(s) => s.children.iter().find_map(first_interactive),
        _ => None,
    }
}

struct Auditor {
    sections: BTreeSet<String>,
    english: bool,
    fetched: BTreeMap<String, Vec<Row>>,
    issues: Vec<String>,
    in_preview: bool,
}

impl Auditor {
    fn copy(&mut self, place: &str, text: &str) {
        check_copy(place, text, &self.sections, self.english, &mut self.issues);
    }

    fn copy_at(&mut self, place: &str, field: &str, text: &str) {
        if !text.is_empty() {
            self.copy(&format!("{place} {field}"), text);
        }
    }

    fn audit_sung(&mut self, place: &str, trail_text: &str, sung: &Sung) {
        let words: String = if !sung.line.text.is_empty() {
            sung.line.text.clone()
        } else {
            sung.line.words.iter().map(|w| w.text.as_str()).collect()
        };
        if !words.is_empty() && words != trail_text {
            self.copy_at(place, "唱词", &words);
        }
        let trans = sung.line.translation.as_str();
        if !trans.is_empty() && trans != trail_text && trans != words.as_str() {
            self.copy_at(place, "唱词译文", trans);
        }
    }

    fn require_named(&mut self, place: &str, value: &str, detail: &str) {
        if value.trim().is_empty() {
            self.unnamed(place, detail);
        }
    }

    fn named_spot(&mut self, place: &str, kind: &str, tag: &str, name: &str) -> String {
        let where_ = if place.is_empty() {
            format!("{kind} \"{tag}\"")
        } else {
            format!("{place} -> {kind} \"{tag}\"")
        };
        self.require_named(&where_, name, &format!("{kind}缺少读屏名字"));
        self.copy_at(&where_, "读屏名", name);
        where_
    }

    fn check_spans(&mut self, place: &str, spans: &[Span]) -> String {
        for span in spans {
            if !span.link.is_empty() && span.text.trim().is_empty() {
                self.unnamed(place, &format!("链接 \"{}\" 的文字不能为空", span.link));
            }
        }
        let plain: String = spans.iter().map(|s| s.text.as_str()).collect();
        self.copy(place, &plain);
        plain
    }

    fn audit_nodes(&mut self, place: &str, label: &str, nodes: &[Node]) {
        for (i, n) in nodes.iter().enumerate() {
            self.audit_node(&format!("{place} {label}#{i}"), n);
        }
    }

    fn unnamed(&mut self, place: &str, detail: &str) {
        self.issues.push(format!("[读屏名字] {place}: {detail}"));
    }

    fn keyboard(&mut self, place: &str, detail: &str) {
        if !self.in_preview {
            self.issues.push(format!("[只靠键盘] {place}: {detail}"));
        }
    }

    fn finish(self, surface: &Surface, locale: &str) {
        assert!(
            self.issues.is_empty(),
            "界面检查发现 {} 个问题（{} {}，locale={locale}）：\n- {}",
            self.issues.len(),
            surface.point.name(),
            surface.id,
            self.issues.join("\n- ")
        );
    }

    fn audit_button(&mut self, place: &str, button: &Button) {
        let where_ = format!("{place}（按钮 \"{}\"）", button_title(button));
        if button.label.trim().is_empty() && button.name.trim().is_empty() {
            let msg = if button.icon.is_some() {
                "只有图标的按钮必须有非空读屏名字（name）"
            } else {
                "按钮缺少标签和读屏名字"
            };
            self.unnamed(&where_, msg);
        } else if !button.name.is_empty() && button.name.trim().is_empty() {
            self.unnamed(&where_, "按钮的读屏名字（name）不能只填空白");
        }
        self.copy_at(&where_, "标签", &button.label);
        self.copy_at(&where_, "读屏名", &button.name);
        self.copy_at(&where_, "确认语", &button.confirm);
    }

    fn audit_options(&mut self, place: &str, kind: &str, options: &[Opt]) {
        for opt in options {
            let ip = format!("{place} -> {kind} \"{}\"", opt.id);
            self.require_named(&ip, &opt.label, &format!("{kind}名字不能为空"));
            self.copy(&ip, &opt.label);
            self.copy_at(&ip, "提示", &opt.hint);
            self.copy_at(&ip, "分组", &opt.group);
        }
    }

    fn audit_menu(&mut self, place: &str, menu: &Menu) {
        let tag = [menu.label.as_str(), menu.name.as_str(), "更多"]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or("更多");
        let where_ = format!("{place} -> 菜单 \"{tag}\"");
        if !menu.name.is_empty() && menu.name.trim().is_empty() {
            self.unnamed(&where_, "菜单读屏名字不能只填空白");
        }
        if !menu.label.is_empty() && menu.label.trim().is_empty() {
            self.unnamed(&where_, "菜单按钮标签不能只填空白");
        }
        self.copy_at(&where_, "读屏名", &menu.name);
        self.copy_at(&where_, "标签", &menu.label);
        self.audit_menu_groups(&where_, &menu.groups);
    }

    fn audit_menu_groups(&mut self, place: &str, groups: &[MenuGroup]) {
        for group in groups {
            self.copy_at(place, "组标题", &group.title);
            for item in &group.items {
                let ip = format!("{place} -> 菜单项 \"{}\"", item.id);
                self.require_named(&ip, &item.label, "菜单项名字不能为空");
                self.copy(&ip, &item.label);
                self.copy_at(&ip, "提示", &item.hint);
                self.audit_menu_groups(&ip, &item.inside);
            }
        }
    }

    fn audit_list(&mut self, place: &str, list: &List) {
        let where_ = format!("{place} -> 列表 \"{}\"", list.id);
        self.copy_at(&where_, "读屏名", &list.name);
        for group in &list.groups {
            let gp = format!("{where_} -> 分组 \"{}\"", group.id);
            self.require_named(&gp, &group.title, "列表分组标题不能为空");
            self.copy(&gp, &group.title);
            if let Some(b) = &group.badge {
                self.copy_at(&gp, "徽标", b);
            }
        }
        let rows: Vec<Row> = self.fetched.get(&list.id).cloned().unwrap_or_else(|| list.rows.clone());
        let selectable = list.selection != Selection::None;
        rows.iter().for_each(|row| self.audit_row(&where_, &list.id, row, selectable));
        if let Some(e) = &list.empty {
            self.audit_node(&format!("{where_} 空态"), e);
        }
    }

    fn audit_row(&mut self, place: &str, list_id: &str, row: &Row, selectable: bool) {
        let where_ = format!("{place} -> 行 \"{}\"", row.id);
        let title = self.check_spans(&format!("{where_} 标题"), &row.title);
        if (!row.on.is_empty() || !row.on_double.is_empty() || selectable || !row.children.is_empty()) && title.trim().is_empty() {
            self.unnamed(&where_, &format!("列表 \"{list_id}\" 的可交互行 \"{}\" 标题不能为空", row.id));
        }
        if let Some(n) = &row.lead {
            self.audit_node(&format!("{where_} 左侧"), n);
        }
        self.audit_nodes(&where_, "副标题", &row.meta);
        if let Some(n) = &row.extra {
            self.audit_node(&format!("{where_} 附加块"), n);
        }
        self.audit_nodes(&where_, "右侧", &row.trail);
        self.audit_nodes(&where_, "右侧第二行", &row.below);
        for (i, b) in row.buttons.iter().enumerate() {
            self.audit_button(&format!("{where_} 悬停按钮#{i}"), b);
        }
        if let Some(m) = &row.menu {
            self.audit_menu(&where_, m);
        }
        self.audit_nodes(&where_, "展开块", &row.children);
    }

    fn audit_form(&mut self, place: &str, sections: &[Section]) {
        let where_ = format!("{place} -> 表单");
        for (i, sec) in sections.iter().enumerate() {
            let sp = if sec.title.is_empty() {
                format!("{where_} 分组#{i}")
            } else {
                format!("{where_} 分组 \"{}\"", sec.title)
            };
            self.copy_at(&sp, "标题", &sec.title);
            self.copy_at(&sp, "提示", &sec.hint);
            for field in &sec.rows {
                let fp = format!("{sp} -> 字段 \"{}\"", field.key);
                self.require_named(&fp, &field.title, "表单字段缺少标签名字");
                for (k, v) in [("标签", &field.title), ("帮助", &field.help), ("禁用说明", &field.disabled)] {
                    self.copy_at(&fp, k, v);
                }
                match &field.control {
                    Control::Choice { options, .. }
                    | Control::Multi { options, .. }
                    | Control::Switches { options, .. } => self.audit_options(&fp, "选项", options),
                    Control::Select { options, .. } => self.audit_options(&fp, "下拉项", options),
                    Control::Text { placeholder, .. }
                    | Control::List { placeholder, .. }
                    | Control::Long { placeholder, .. }
                    | Control::Secret { placeholder, .. } => self.copy_at(&fp, "占位", placeholder),
                    Control::Status { text, .. } => self.copy_at(&fp, "状态", text),
                    Control::Button { label, .. } => {
                        self.require_named(&fp, label, "表单按钮名字不能为空");
                        self.copy_at(&fp, "按钮", label);
                    }
                    Control::Shortcut { trouble, .. } => self.copy_at(&fp, "冲突提示", trouble),
                    _ => {}
                }
            }
        }
    }

    fn audit_node(&mut self, place: &str, node: &Node) {
        match node {
            Node::Stack(stack) => {
                let kind = if stack.across { "横排" } else { "竖排" };
                let label = [&stack.title, &stack.key].into_iter().find(|s| !s.is_empty());
                let where_ = label.map_or_else(|| format!("{place} -> {kind}"), |s| format!("{place} -> {kind} \"{s}\""));
                if !stack.on.is_empty() {
                    self.require_named(&where_, &stack.name, "可点击区块缺少读屏名字（name）");
                }
                if stack.open.is_some() {
                    self.require_named(&where_, &stack.title, "可折叠区块缺少标题（title）");
                }
                self.copy_at(&where_, "标题", &stack.title);
                self.copy_at(&where_, "读屏名", &stack.name);
                if !self.in_preview && is_unwrapped_row(stack) {
                    let inner_overflows = stack.children.iter().any(|c| {
                        matches!(c, Node::Stack(inner) if is_unwrapped_row(inner) && row_estimated_width(inner).0 > NARROW_CONTENT_PX)
                    });
                    if !inner_overflows {
                        let (width, parts) = row_estimated_width(stack);
                        if width > NARROW_CONTENT_PX {
                            self.issues.push(format!(
                                "[窄窗口] {where_}: 不换行横排估算宽 {width}px > {NARROW_CONTENT_PX}px（{}）",
                                parts.join(" + ")
                            ));
                        }
                    }
                }
                stack.children.iter().for_each(|c| self.audit_node(&where_, c));
            }
            Node::Text(text) => {
                self.check_spans(&format!("{place} -> 文字"), &text.spans);
            }
            Node::Icon(icon) => {
                let where_ = format!("{place} -> 图标({})", icon_desc(&icon.source));
                self.copy_at(&where_, "读屏名", &icon.name);
                if let Some(BadgeKind::Text(b)) = &icon.badge {
                    self.copy_at(&where_, "徽标", b);
                }
            }
            Node::Badge(b) => {
                if let BadgeKind::Text(text) = &b.kind {
                    self.copy(&format!("{place} -> 徽标"), text);
                }
            }
            Node::Empty(e) => {
                let where_ = format!("{place} -> 空态");
                self.copy_at(&where_, "标题", &e.title);
                self.copy_at(&where_, "提示", &e.hint);
                if let Some(b) = &e.action {
                    self.audit_button(&where_, b);
                }
            }
            Node::Button(b) => self.audit_button(place, b),
            Node::Toggle(t) => {
                let where_ = format!("{place} -> 开关 \"{}\"", t.label);
                self.require_named(&where_, &t.label, "开关名字不能为空");
                self.copy(&where_, &t.label);
                self.copy_at(&where_, "提示", &t.hint);
            }
            Node::Choice(c) => {
                let where_ = self.named_spot(place, "选项组", &c.name, &c.name);
                self.audit_options(&where_, "选项", &c.options);
            }
            Node::Select(s) => {
                let where_ = self.named_spot(place, "下拉", &s.name, &s.name);
                self.copy_at(&where_, "占位", &s.placeholder);
                self.audit_options(&where_, "下拉项", &s.options);
            }
            Node::Slider(s) => {
                self.named_spot(place, "滑条", &s.name, &s.name);
            }
            Node::Input(input) => {
                let where_ = self.named_spot(place, "输入框", &input.key, &input.name);
                self.copy_at(&where_, "占位", &input.placeholder);
                if let Some(n) = &input.before {
                    self.audit_node(&format!("{where_} 前置"), n);
                }
                if let Some(n) = &input.after {
                    self.audit_node(&format!("{where_} 后置"), n);
                }
            }
            Node::Textarea(area) => {
                let where_ = self.named_spot(place, "多行输入框", &area.key, &area.name);
                self.copy_at(&where_, "占位", &area.placeholder);
            }
            Node::Tabs(tabs) => {
                let where_ = format!("{place} -> 标签条");
                if !tabs.name.is_empty() && tabs.name.trim().is_empty() {
                    self.unnamed(&where_, "标签条读屏名字不能只填空白");
                }
                self.copy_at(&where_, "读屏名", &tabs.name);
                for tab in &tabs.items {
                    let tp = format!("{where_} -> 标签页 \"{}\"", tab.id);
                    self.require_named(&tp, &tab.label, "标签页名字不能为空");
                    self.copy(&tp, &tab.label);
                }
            }
            Node::Form(form) => self.audit_form(place, &form.sections),
            Node::List(list) => self.audit_list(place, list),
            Node::Metric(m) => {
                let where_ = format!("{place} -> 指标");
                if let Figure::Text(v) = &m.value {
                    self.copy_at(&where_, "数值", v);
                }
                self.copy_at(&where_, "单位", &m.unit);
                self.copy_at(&where_, "说明", &m.caption);
                if let Some(d) = &m.delta {
                    self.copy_at(&where_, "变化", &d.text);
                }
            }
            Node::Progress(p) => {
                let where_ = format!("{place} -> 进度 \"{}\"", p.name);
                self.copy_at(&where_, "读屏名", &p.name);
                if let Some(Figure::Text(c)) = &p.center {
                    self.copy_at(&where_, "中心文字", c);
                }
            }
            Node::Image(img) => {
                self.named_spot(place, "图片", &img.asset, &img.name);
            }
            Node::Menu(m) => self.audit_menu(place, m),
            Node::Popover(pop) => {
                let where_ = self.named_spot(place, "弹层", &pop.name, &pop.name);
                if pop.how != OpenOn::Click {
                    let how = if pop.how == OpenOn::Hover { "悬停（hover）" } else { "按住（hold）" };
                    if let Some(ctrl) = first_interactive(&pop.trigger) {
                        self.keyboard(
                            &where_,
                            &format!("弹层 \"{}\" 为{how}打开，触发件里的 {ctrl} 会拦截键盘焦点与点击", pop.name),
                        );
                    }
                    if let Some(ctrl) = first_interactive(&pop.content) {
                        self.keyboard(
                            &where_,
                            &format!("弹层 \"{}\" 为{how}打开，里面的交互控件（{ctrl}）拿不到键盘焦点或松键即关", pop.name),
                        );
                    }
                }
                self.audit_node(&format!("{where_} 触发件"), &pop.trigger);
                self.audit_node(&format!("{where_} 内容"), &pop.content);
            }
            Node::Toast(toast) => {
                let where_ = format!("{place} -> 提示条 \"{}\"", toast.id);
                self.require_named(&where_, &toast.text, "提示条文字不能为空");
                if !toast.label.is_empty() && toast.label.trim().is_empty() {
                    self.unnamed(&where_, "提示条撤销按钮名字不能只填空白");
                }
                self.copy_at(&where_, "文字", &toast.text);
                self.copy_at(&where_, "按钮", &toast.label);
            }
            Node::Viewer(v) => {
                let where_ = self.named_spot(place, "看图框", &v.asset, &v.name);
                for (i, w) in v.words.iter().enumerate() {
                    self.copy_at(&where_, &format!("叠字#{i}"), &w.text);
                }
            }
            Node::Table(table) => {
                let where_ = format!("{place} -> 表格 \"{}\"", table.id);
                self.copy_at(&where_, "读屏名", &table.name);
                for col in &table.columns {
                    let cp = format!("{where_} -> 表头 \"{}\"", col.id);
                    self.require_named(&cp, &col.title, "表头名字不能为空");
                    self.copy(&cp, &col.title);
                }
                let selectable = !table.on_pick.is_empty();
                for row in &table.rows {
                    let rp = format!("{where_} -> 行 \"{}\"", row.id);
                    if (!row.on.is_empty() || selectable) && row.cells.first().is_none_or(|c| c.text.trim().is_empty()) {
                        self.unnamed(&rp, "可交互表格行的首格读屏文字不能为空");
                    }
                    for (i, cell) in row.cells.iter().enumerate() {
                        let cp = format!("{rp} 格#{i}");
                        self.copy(&cp, &cell.text);
                        if let Some(n) = &cell.node {
                            self.audit_node(&cp, n);
                        }
                    }
                }
                for (i, cell) in table.totals.iter().enumerate() {
                    let cp = format!("{where_} -> 合计格#{i}");
                    self.copy(&cp, &cell.text);
                    if let Some(n) = &cell.node {
                        self.audit_node(&cp, n);
                    }
                }
                if let Some(e) = &table.empty {
                    self.audit_node(&format!("{where_} 空态"), e);
                }
            }
            Node::Timeline(tl) => {
                let where_ = format!("{place} -> 时间线 \"{}\"", tl.id);
                self.copy_at(&where_, "读屏名", &tl.name);
                for m in &tl.moments {
                    let mp = format!("{where_} -> 时刻 \"{}\"", m.id);
                    let title = self.check_spans(&format!("{mp} 标题"), &m.title);
                    if (!m.on.is_empty() || !m.inside.is_empty()) && title.trim().is_empty() {
                        self.unnamed(&mp, "可交互时刻的标题不能为空");
                    }
                    self.audit_nodes(&mp, "副标题", &m.meta);
                    for (i, b) in m.buttons.iter().enumerate() {
                        self.audit_button(&format!("{mp} 按钮#{i}"), b);
                    }
                    self.audit_nodes(&mp, "展开块", &m.inside);
                }
                if let Some(e) = &tl.empty {
                    self.audit_node(&format!("{where_} 空态"), e);
                }
            }
            Node::Calendar(cal) => {
                let where_ = self.named_spot(place, "月历", &cal.name, &cal.name);
                for note in &cal.notes {
                    let np = format!("{where_} 日期 {}", note.day);
                    self.copy(&np, &note.text);
                    self.copy_at(&np, "提示", &note.hint);
                }
            }
            Node::Canvas(canvas) => {
                let where_ = self.named_spot(place, "画布", &canvas.name, &canvas.name);
                for (i, op) in canvas.ops.iter().enumerate() {
                    if let CanvasOp::Text { text, .. } = op {
                        self.copy_at(&where_, &format!("文字#{i}"), text);
                    }
                }
            }
            Node::Chat(chat) => {
                self.named_spot(place, "对话", &chat.id, &chat.name);
            }
            Node::Sprite(sprite) => {
                self.named_spot(place, "雪碧图", &sprite.atlas, &sprite.name);
            }
            Node::Chart(chart) => {
                let where_ = self.named_spot(place, "图表", &chart.name, &chart.name);
                for (k, v) in [("总结", &chart.summary), ("前缀", &chart.prefix), ("单位", &chart.unit)] {
                    self.copy_at(&where_, k, v);
                }
                chart.labels.iter().enumerate().for_each(|(i, s)| self.copy_at(&where_, &format!("横轴#{i}"), s));
                chart.notes.iter().enumerate().for_each(|(i, s)| self.copy_at(&where_, &format!("备注#{i}"), s));
                chart.series.iter().enumerate().for_each(|(i, s)| self.copy_at(&where_, &format!("系列#{i}"), &s.name));
                chart.refs.iter().enumerate().for_each(|(i, r)| self.copy_at(&where_, &format!("参考线#{i}"), &r.label));
            }
            Node::Waveform(w) => self.copy_at(&format!("{place} -> 波形"), "读屏名", &w.name),
            Node::TimedText(t) => {
                let where_ = self.named_spot(place, "走字", &t.name, &t.name);
                self.copy_at(&where_, "前导词", &t.lead);
                for (i, line) in t.lines.iter().enumerate() {
                    self.copy_at(&where_, &format!("第{i}行"), &line.text);
                    self.copy_at(&where_, &format!("第{i}行译文"), &line.translation);
                }
            }
            Node::Preview(p) => {
                let where_ = self.named_spot(place, "预览", &p.name, &p.name);
                let before = std::mem::replace(&mut self.in_preview, true);
                self.audit_node(&where_, &p.content);
                self.in_preview = before;
            }
            _ => {}
        }
    }
}
