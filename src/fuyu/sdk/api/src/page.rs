use std::path::Path;

use serde_json::Value;

use crate::{Manifest, Point, PointEntry};

fn is_in_own_folder(path: &str, ending: &str) -> bool {
    let parts: Vec<_> = path.split('/').collect();
    let plain = parts.iter().all(|part| !matches!(*part, "" | "." | "..") && !part.contains(['\\', ':', '?', '#', '%']));
    plain && parts.len() >= 3 && parts[0] == "assets" && path.ends_with(ending)
}

impl PointEntry {
    /// 这扇窗口放的是网页时，网页在包里的路径。清单里写 `page = "assets/page/index.html"`。
    ///
    /// 只有普通窗口能放网页。写错时说明原因，那扇窗口打不开。
    pub fn web_page(&self) -> Result<Option<&str>, &'static str> {
        let Some(value) = self.extra.get("page").filter(|_| self.kind == Point::Window) else { return Ok(None) };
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

    /// 这扇窗口放的是原生页面时，编好的脚本在包里的路径。清单里写 `native_page = "assets/board/main.js"`。
    ///
    /// 页面用 TSX 写，由 NSH 用系统控件画，跑在单独的小进程里。只有普通窗口能放，不能和 `page` 一起写。
    /// 还在试用：正式版不认它，照旧画插件的界面。
    pub fn native_page(&self) -> Result<Option<&str>, &'static str> {
        let Some(value) = self.extra.get("native_page").filter(|_| self.kind == Point::Window) else { return Ok(None) };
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
        if !is_in_own_folder(path, ".js") {
            return Err("把页面单独放一个文件夹，例如 assets/board/main.js / put the page in its own folder, like assets/board/main.js");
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

    /// 插件是不是带着两套界面，让用户在设置里选。
    pub fn has_page_choice(&self) -> bool {
        self.points.iter().any(|point| point.page_by_choice() && matches!(point.web_page(), Ok(Some(_))))
    }

    /// 插件是不是带着浮屿画的和原生页面两套界面，让用户在设置里选。
    pub fn has_native_page_choice(&self) -> bool {
        self.points.iter().any(|point| point.page_by_choice() && matches!(point.native_page(), Ok(Some(_))))
    }

    /// 网页窗口写得不对的地方。`dir` 是包的文件夹。
    pub fn page_problems(&self, dir: &Path) -> Vec<String> {
        let mut found = Vec::new();
        let mut pages = 0;
        for (index, point) in self.points.iter().enumerate() {
            if let Some(choice) = point.extra.get("page_by_choice")
                && (!choice.is_boolean() || !["page", "native_page"].iter().any(|key| point.extra.contains_key(*key)))
            {
                found.push(format!("points[{index}].page_by_choice 要和 page 或 native_page 一起写，值是 true 或 false / page_by_choice needs page or native_page and a boolean"));
            }
            for (key, page) in [("page", point.web_page()), ("native_page", point.native_page())] {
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
            json!({ "native_page": 1 }), json!({ "native_page": "assets/board/main.js", "window": "small" }),
            json!({ "native_page": "assets/board/main.js", "page": "assets/page/index.html" }), json!({ "native_page": "assets/board/main.js", "topmost": true }),
        ] {
            assert!(point(&bad).native_page().is_err(), "{bad}");
        }
    }

    #[test]
    fn a_page_is_a_choice_only_when_the_window_says_so() {
        let choice = |extra| point(&extra).page_by_choice();
        assert!(choice(json!({ "page": "assets/page/index.html", "page_by_choice": true })));
        assert!(!choice(json!({ "page": "assets/page/index.html" })));
        assert!(!choice(json!({ "page": "assets/page/index.html", "page_by_choice": "yes" })));
    }
}
