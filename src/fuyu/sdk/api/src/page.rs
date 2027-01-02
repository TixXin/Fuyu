use std::path::Path;

use serde_json::Value;

use crate::{Manifest, Point, PointEntry};

/// 这一版浮屿画原生页面用的 NSH。插件打包用的 NSH 不能比它新。
pub const PAGE_NSH: &str = "0.12.0";

/// 还能打开的最旧的 NSH 版本。用更旧的版本打包的原生页面要重新打包。
pub const OLDEST_PAGE_NSH: &str = "0.12.0";

const NOT_PAGE_FOLDERS: [&str; 5] = ["assets", "dist", "node_modules", "target", "text"];

/// 原生页面打包用的 NSH 和这一版浮屿对不上。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PageMisfit {
    /// 页面太旧，或者没写是哪个版本，插件要重新打包。
    TooOld,
    /// 页面比浮屿新，浮屿要更新。
    TooNew,
}

fn is_plain(path: &str) -> bool {
    path.split('/').all(|part| !matches!(part, "" | "." | "..") && !part.contains(['\\', ':', '?', '#', '%']))
}

fn is_in_own_folder(path: &str, ending: &str) -> bool {
    is_plain(path) && path.starts_with("assets/") && path.split('/').count() >= 3 && path.ends_with(ending)
}

fn release(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.split('.').map(|part| part.parse().ok());
    let read = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(read)
}

/// 用 `version` 这版 NSH 打包的页面，这一版浮屿能不能打开。
///
/// NSH 保证旧版打包的页面在新版上照常跑，所以只看是不是太旧或者更新。
pub fn page_nsh_fits(version: &str) -> Result<(), PageMisfit> {
    let found = release(version).ok_or(PageMisfit::TooOld)?;
    if release(PAGE_NSH).is_none_or(|ours| found > ours) {
        return Err(PageMisfit::TooNew);
    }
    if release(OLDEST_PAGE_NSH).is_none_or(|oldest| found < oldest) { Err(PageMisfit::TooOld) } else { Ok(()) }
}

impl PointEntry {
    /// 这扇窗口放的是网页时，网页在包里的路径。清单里写 `page = "assets/page/index.html"`。
    ///
    /// 只有普通窗口能放网页。写错时说明原因，那扇窗口打不开。
    pub fn web_page(&self) -> Result<Option<&str>, &'static str> {
        let Some(value) = self.extra.get("page") else { return Ok(None) };
        if self.kind != Point::Window {
            return Err("只有普通窗口（plugin-window/v1）能放网页 / page requires plugin-window/v1");
        }
        let path = value.as_str().ok_or("page 要写成路径 / page must be a path")?;
        if self.extra.get("window").is_some_and(|window| window.as_str() != Some("normal")) {
            return Err("只有普通窗口能放网页，删掉 window 或写 normal / page requires window = normal");
        }
        if ["hide_from_capture", "click_through"].iter().any(|key| self.extra.contains_key(*key)) {
            return Err("网页窗口不支持防截屏和点穿 / page cannot be used with hide_from_capture or click_through");
        }
        if !is_in_own_folder(path, ".html") {
            return Err("把网页单独放一个文件夹，例如 assets/page/index.html / put the page in its own folder, like assets/page/index.html");
        }
        Ok(Some(path))
    }

    /// 这扇窗口放的是原生页面时，编好的脚本在包里的路径。
    ///
    /// 作者在清单里写 TSX 源码的路径，例如 `native_page = "page/main.tsx"`；`fuyu plugin build` 编好后，
    /// 在包里换成脚本的路径，旁边的 `nsh` 写明用的版本。
    /// 页面由 NSH 用系统控件画，跑在单独的小进程里。只有普通窗口能放，不能和 `page` 一起写。
    /// 还在试用：只有官方插件和正在开发的插件能用，别的照旧画插件的界面。
    pub fn native_page(&self) -> Result<Option<&str>, &'static str> {
        let Some(path) = self.native_page_path()? else { return Ok(None) };
        if !is_in_own_folder(path, ".js") {
            return Err("这里要写编好的脚本，用 fuyu plugin build 打包 / this must be the built script, package it with fuyu plugin build");
        }
        Ok(Some(path))
    }

    /// 清单里写的是 TSX 源码时，源码的路径。包里的清单写的是编好的脚本，没有源码。
    pub fn native_page_source(&self) -> Result<Option<&str>, &'static str> {
        let Some(path) = self.native_page_path()? else { return Ok(None) };
        if self.extra.contains_key("nsh") && is_in_own_folder(path, ".js") {
            return Ok(None);
        }
        let folder = path.split('/').next().unwrap_or_default();
        if !is_plain(path) || !path.contains('/') || !path.ends_with(".tsx") || NOT_PAGE_FOLDERS.contains(&folder) {
            return Err("写 TSX 源码的路径，单独放一个文件夹，例如 page/main.tsx / write the path of the TSX source in its own folder, like page/main.tsx");
        }
        Ok(Some(path))
    }

    /// 包里的原生页面能不能由这一版浮屿打开。
    pub fn native_page_fits(&self) -> Result<(), PageMisfit> {
        page_nsh_fits(self.extra.get("nsh").and_then(Value::as_str).unwrap_or_default())
    }

    fn native_page_path(&self) -> Result<Option<&str>, &'static str> {
        let Some(value) = self.extra.get("native_page") else { return Ok(None) };
        if self.kind != Point::Window {
            return Err("只有普通窗口（plugin-window/v1）能放原生页面 / native_page requires plugin-window/v1");
        }
        let path = value.as_str().ok_or("native_page 要写成路径 / native_page must be a path")?;
        if self.extra.contains_key("page") {
            return Err("一扇窗口只能写 page 或 native_page / use either page or native_page");
        }
        if self.extra.get("window").is_some_and(|window| window.as_str() != Some("normal")) {
            return Err("只有普通窗口能放原生页面，删掉 window 或写 normal / native_page requires window = normal");
        }
        if ["hide_from_capture", "click_through", "topmost"].iter().any(|key| self.extra.contains_key(*key)) {
            return Err("原生页面不支持防截屏、点穿和置顶 / native_page cannot be used with hide_from_capture, click_through or topmost");
        }
        Ok(Some(path))
    }

    /// 这扇网页窗口是不是由用户选。清单里写 `page_by_choice = true`。
    ///
    /// 写了就先由浮屿画插件的界面，用户在插件设置里换成网页以后才放网页。
    pub fn page_by_choice(&self) -> bool {
        self.extra.get("page_by_choice").and_then(Value::as_bool).unwrap_or_default()
    }
}

impl Manifest {
    /// 插件有没有网页窗口。市场和设置靠它提醒用户多占的内存。
    pub fn has_web_window(&self) -> bool {
        self.points.iter().any(|point| matches!(point.web_page(), Ok(Some(_))))
    }

    /// 插件的原生页面窗口，没有就是 `None`。市场和设置靠它提醒用户多占的内存。
    pub fn native_page_window(&self) -> Option<&PointEntry> {
        self.points.iter().find(|point| matches!(point.native_page(), Ok(Some(_))))
    }

    /// 插件是不是带着网页窗口和普通界面两套界面，让用户在设置里选。
    ///
    /// 原生页面的双界面开关请结合 [`Self::native_page_window`] 与 [`PointEntry::page_by_choice`] 判断。
    pub fn has_page_choice(&self) -> bool {
        self.points.iter().any(|point| point.page_by_choice() && matches!(point.web_page(), Ok(Some(_))))
    }

    /// 网页窗口写得不对的地方。`dir` 是包的文件夹。
    pub fn page_problems(&self, dir: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut pages = 0;
        for (index, point) in self.points.iter().enumerate() {
            if let Some(choice) = point.extra.get("page_by_choice")
                && (point.kind != Point::Window
                    || !choice.is_boolean()
                    || !["page", "native_page"].iter().any(|key| point.extra.contains_key(*key)))
            {
                found.push(format!("points[{index}].page_by_choice 要写在 plugin-window/v1 上，和 page 或 native_page 一起写，值是 true 或 false / page_by_choice requires plugin-window/v1 with page or native_page and a boolean"));
            }
            let native = point.native_page_source().and_then(|source| if source.is_some() { Ok(source) } else { point.native_page() });
            for (key, page) in [("page", point.web_page()), ("native_page", native)] {
                match page {
                    Ok(None) => {}
                    Ok(Some(path)) => {
                        pages += 1;
                        if !dir.join(path).is_file() {
                            found.push(format!("points[{index}].{key} 找不到页面 / page not found: {path}"));
                        }
                    }
                    Err(why) => found.push(format!("points[{index}].{key} {why}")),
                }
            }
        }
        if pages > 1 {
            found.push("一个插件最多一扇网页或原生页面窗口 / a plugin may have one window with a page".to_owned());
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::Words;

    fn point(extra: &Value) -> PointEntry {
        let mut point = PointEntry::new(Point::Window, "w".to_owned(), Words::default());
        for (key, value) in extra.as_object().unwrap() {
            point.extra.insert(key.clone(), value.clone());
        }
        point
    }

    #[test]
    fn a_page_lives_in_its_own_folder_under_assets_and_in_a_normal_window() {
        assert_eq!(point(&json!({})).web_page(), Ok(None));
        assert_eq!(point(&json!({ "page": "assets/page/index.html", "window": "normal" })).web_page(), Ok(Some("assets/page/index.html")));
        for bad in [
            json!({ "page": "assets/index.html" }), json!({ "page": "page/a/index.html" }), json!({ "page": "assets/../x/a.html" }),
            json!({ "page": "assets/page/a.js" }), json!({ "page": "assets/page/a%2e.html" }), json!({ "page": 1 }),
            json!({ "page": "assets/page/a.html", "window": "small" }), json!({ "page": "assets/page/a.html", "window": "popup" }),
            json!({ "page": "assets/page/a.html", "hide_from_capture": true }), json!({ "page": "https://example.com/a/b.html" }),
        ] {
            assert!(point(&bad).web_page().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_native_page_is_a_script_in_its_own_folder_and_never_beside_a_web_page() {
        assert_eq!(point(&json!({})).native_page(), Ok(None));
        assert_eq!(point(&json!({ "native_page": "assets/board/main.js" })).native_page(), Ok(Some("assets/board/main.js")));
        assert_eq!(point(&json!({ "native_page": "assets/board/main.js" })).web_page(), Ok(None));
        for bad in [
            json!({ "native_page": "assets/main.js" }), json!({ "native_page": "assets/board/index.html" }), json!({ "native_page": "assets/../a/b.js" }),
            json!({ "native_page": 1 }), json!({ "native_page": "page/main.tsx" }), json!({ "native_page": "assets/board/main.js", "window": "small" }),
            json!({ "native_page": "assets/board/main.js", "page": "assets/page/index.html" }), json!({ "native_page": "assets/board/main.js", "topmost": true }),
        ] {
            assert!(point(&bad).native_page().is_err(), "{bad}");
        }
    }

    #[test]
    fn an_author_names_the_source_and_the_package_names_the_script() {
        let source = |extra| point(&extra).native_page_source().map(|path| path.map(str::to_owned));
        assert_eq!(source(json!({})), Ok(None));
        assert_eq!(source(json!({ "native_page": "page/main.tsx" })), Ok(Some("page/main.tsx".to_owned())));
        assert_eq!(source(json!({ "native_page": "assets/native-page/main.js", "nsh": PAGE_NSH })), Ok(None));
        for bad in ["main.tsx", "assets/page/main.tsx", "../page/main.tsx", "page/main.ts", "assets/board/main.js", "target/page/main.tsx"] {
            assert!(source(json!({ "native_page": bad })).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_page_opens_when_its_nsh_is_neither_newer_nor_too_old() {
        assert_eq!(page_nsh_fits(PAGE_NSH), Ok(()));
        assert_eq!(page_nsh_fits(OLDEST_PAGE_NSH), Ok(()));
        assert_eq!(page_nsh_fits("0.1.0"), Err(PageMisfit::TooOld));
        assert_eq!(page_nsh_fits("99.0.0"), Err(PageMisfit::TooNew));
        assert_eq!(page_nsh_fits("nightly"), Err(PageMisfit::TooOld));
        assert_eq!(point(&json!({ "native_page": "assets/board/main.js" })).native_page_fits(), Err(PageMisfit::TooOld));
    }

    #[test]
    fn a_page_is_a_choice_only_when_the_window_says_so() {
        let choice = |extra| point(&extra).page_by_choice();
        assert!(choice(json!({ "page": "assets/page/index.html", "page_by_choice": true })));
        assert!(!choice(json!({ "page": "assets/page/index.html" })));
        assert!(!choice(json!({ "page": "assets/page/index.html", "page_by_choice": "yes" })));
    }

    #[test]
    fn non_window_points_reject_page_and_native_page_fields() {
        let make = |kind, extra: Value| {
            let mut point = PointEntry::new(kind, "main".to_owned(), Words::default());
            for (key, value) in extra.as_object().unwrap() {
                point.extra.insert(key.clone(), value.clone());
            }
            point
        };
        let web = make(Point::IslandPage, json!({ "page": "assets/page/index.html" }));
        assert!(web.web_page().is_err());
        let native = make(Point::Widget, json!({ "native_page": "page/main.tsx" }));
        assert!(native.native_page().is_err());
        assert!(native.native_page_source().is_err());
        let choice = make(Point::IslandPage, json!({ "page": "assets/page/index.html", "page_by_choice": true }));
        let mut manifest: Manifest = serde_json::from_value(json!({
            "id": "@a/demo", "version": "0.1.0", "license": "MIT",
            "title": { "zh": "演示", "en": "Demo" }, "summary": { "zh": "说", "en": "Desc" },
            "icon": "assets/icon.svg", "categories": ["tools"]
        })).unwrap();
        manifest.points = vec![web, native, choice];
        let problems = manifest.page_problems(Path::new("."));
        assert!(problems.iter().any(|p| p.contains("points[0].page")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("points[1].native_page")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("points[2].page_by_choice")), "{problems:?}");
    }
}
