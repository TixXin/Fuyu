#[cfg(windows)]
mod probe {
    use std::{
        ffi::c_void,
        fmt::Write as _,
        sync::{Mutex, PoisonError},
        thread,
        time::Instant,
    };
    use windows::{
        core::{w, PCWSTR},
        Win32::{
            Foundation::{HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, WPARAM},
            System::{
                DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW, SetClipboardData},
                LibraryLoader::GetModuleHandleW,
                Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
            },
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, PostMessageW, PostQuitMessage, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG,
                WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_RENDERFORMAT, WNDCLASSW,
            },
        },
    };

    const CF_UNICODETEXT: u32 = 13;
    const CF_DIB: u32 = 8;

    struct Sheet {
        rows: usize,
        cols: usize,
        html: u32,
        biff: u32,
    }

    static SHEET: Mutex<Option<Sheet>> = Mutex::new(None);
    static RENDERED: Mutex<Vec<(String, usize, f64)>> = Mutex::new(Vec::new());

    fn text_of(sheet: &Sheet) -> String {
        let mut text = String::with_capacity(sheet.rows * sheet.cols * 10);
        for row in 0..sheet.rows {
            for col in 0..sheet.cols {
                let _ = write!(text, "{}r{row}c{col}", if col == 0 { "" } else { "\t" });
            }
            text.push_str("\r\n");
        }
        text
    }

    fn html_of(sheet: &Sheet) -> Vec<u8> {
        let mut body = String::from("<html><body><table border=0 cellpadding=0 cellspacing=0 style='border-collapse:collapse'>\r\n<!--StartFragment-->");
        for row in 0..sheet.rows {
            body.push_str("<tr height=19 style='height:14.4pt'>");
            for col in 0..sheet.cols {
                let _ = write!(body, "<td class=xl65 style='font-size:11.0pt;font-family:\"Microsoft YaHei\";mso-number-format:General;border:.5pt solid windowtext'>r{row}c{col}</td>");
            }
            body.push_str("</tr>\r\n");
        }
        body.push_str("<!--EndFragment-->\r\n</table></body></html>");
        let header_len = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n".len();
        let start_fragment = header_len + body.find("<!--StartFragment-->").unwrap_or(0) + "<!--StartFragment-->".len();
        let end_fragment = header_len + body.find("<!--EndFragment-->").unwrap_or(0);
        let end = header_len + body.len();
        format!("Version:0.9\r\nStartHTML:{header_len:010}\r\nEndHTML:{end:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n{body}").into_bytes()
    }

    fn global_of(bytes: &[u8]) -> Option<HGLOBAL> {
        let global = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes.len() + 2) }.ok()?;
        let target = unsafe { GlobalLock(global) } as *mut u8;
        if target.is_null() {
            return None;
        }
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), target, bytes.len());
            *target.add(bytes.len()) = 0;
            *target.add(bytes.len() + 1) = 0;
            let _ = GlobalUnlock(global);
        }
        Some(global)
    }

    fn render(format: u32) {
        let started = Instant::now();
        let guard = SHEET.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(sheet) = guard.as_ref() else { return };
        let (name, bytes) = match format {
            CF_UNICODETEXT => ("CF_UNICODETEXT", text_of(sheet).encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>()),
            CF_DIB => ("CF_DIB", vec![0u8; 40 + 1920 * 1080 * 4]),
            format if format == sheet.html => ("HTML Format", html_of(sheet)),
            format if format == sheet.biff => ("Biff12", vec![0u8; sheet.rows * sheet.cols * 12]),
            _ => ("other", Vec::new()),
        };
        if let Some(global) = global_of(&bytes) {
            let _ = unsafe { SetClipboardData(format, Some(HANDLE(global.0))) };
        }
        RENDERED.lock().unwrap_or_else(PoisonError::into_inner).push((name.to_string(), bytes.len(), started.elapsed().as_secs_f64() * 1000.0));
    }

    unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match message {
            WM_RENDERFORMAT => {
                render(wparam.0 as u32);
                LRESULT(0)
            }
            WM_APP => {
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
        }
    }

    fn offer(window: HWND, formats: &[u32]) -> Result<(), String> {
        unsafe { OpenClipboard(Some(window)) }.map_err(|error| error.to_string())?;
        let result = unsafe { EmptyClipboard() }.map_err(|error| error.to_string()).map(|()| {
            for format in formats {
                let _ = unsafe { SetClipboardData(*format, None) };
            }
        });
        let _ = unsafe { CloseClipboard() };
        result
    }

    fn read_like_fuyu(reads_html: impl Fn(usize) -> bool) -> (f64, usize, usize) {
        let started = Instant::now();
        let Ok(mut clipboard) = arboard::Clipboard::new() else { return (0.0, 0, 0) };
        let _ = clipboard.get().file_list();
        let text = clipboard.get_text().unwrap_or_default();
        let html = if reads_html(text.len()) { clipboard.get().html().unwrap_or_default() } else { String::new() };
        (started.elapsed().as_secs_f64() * 1000.0, text.len(), html.len())
    }

    pub fn run() -> Result<(), String> {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let rows: usize = args.first().and_then(|value| value.parse().ok()).unwrap_or(20_000);
        let cols: usize = args.get(1).and_then(|value| value.parse().ok()).unwrap_or(10);
        let limit_kb: usize = args.get(2).and_then(|value| value.parse().ok()).unwrap_or(1024);
        let repeats: usize = args.get(3).and_then(|value| value.parse().ok()).unwrap_or(3);
        let html = unsafe { RegisterClipboardFormatW(w!("HTML Format")) };
        let biff = unsafe { RegisterClipboardFormatW(w!("Biff12")) };
        *SHEET.lock().unwrap_or_else(PoisonError::into_inner) = Some(Sheet { rows, cols, html, biff });
        let instance = unsafe { GetModuleHandleW(PCWSTR::null()) }.map_err(|error| error.to_string())?;
        let class = WNDCLASSW { lpfnWndProc: Some(window_proc), hInstance: instance.into(), lpszClassName: w!("FuyuClipboardDelayedProbe"), ..Default::default() };
        unsafe { RegisterClassW(&class) };
        let window = unsafe {
            CreateWindowExW(WINDOW_EX_STYLE(0), w!("FuyuClipboardDelayedProbe"), w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(instance.into()), None)
        }
        .map_err(|error| error.to_string())?;
        let limit = limit_kb * 1024;
        for (label, before) in [("before", true), ("after", false)] {
            for round in 0..repeats {
                RENDERED.lock().unwrap_or_else(PoisonError::into_inner).clear();
                offer(window, &[CF_UNICODETEXT, html, biff, CF_DIB])?;
                let handle = window.0 as isize;
                let reader = thread::spawn(move || {
                    let outcome = read_like_fuyu(|text| before || limit == 0 || text <= limit);
                    let _ = unsafe { PostMessageW(Some(HWND(handle as *mut c_void)), WM_APP, WPARAM(0), LPARAM(0)) };
                    outcome
                });
                let mut message = MSG::default();
                while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
                    unsafe {
                        let _ = TranslateMessage(&message);
                        DispatchMessageW(&message);
                    }
                }
                let (read_ms, text_bytes, html_bytes) = reader.join().map_err(|_| "the reader thread panicked".to_string())?;
                let rendered = RENDERED.lock().unwrap_or_else(PoisonError::into_inner).clone();
                let rendered: Vec<String> = rendered.iter().map(|(name, bytes, ms)| format!("{{\"format\":\"{name}\",\"bytes\":{bytes},\"ms\":{ms:.1}}}")).collect();
                println!(
                    "{{\"code\":\"{label}\",\"round\":{round},\"rows\":{rows},\"cols\":{cols},\"limitKb\":{limit_kb},\"readMs\":{read_ms:.1},\"textBytes\":{text_bytes},\"htmlBytes\":{html_bytes},\"rendered\":[{}]}}",
                    rendered.join(",")
                );
            }
        }
        Ok(())
    }
}

#[cfg(windows)]
fn main() {
    if let Err(error) = probe::run() {
        eprintln!("clipboard_delayed_probe failed: {error}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("clipboard_delayed_probe only runs on Windows");
}
