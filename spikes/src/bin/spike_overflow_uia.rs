//! Times each step of opening the hidden-icons flyout through UI Automation,
//! as `launcher::overflow::UiaSession::invoke_chevron` does on Windows 11,
//! on a fresh thread each round like the menu bar. Reports what `Invoke`
//! returned and whether the flyout showed, then closes it with the menu
//! bar's own toggle. Only Windows' own flyout is opened and closed.
//!
//! cargo run -p spikes --bin spike_overflow_uia [rounds]

use std::time::{Duration, Instant};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
        },
        UI::{
            Accessibility::{
                CUIAutomation8, IUIAutomation2, IUIAutomationInvokePattern, TreeScope_Children,
                TreeScope_Descendants, UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId,
                UIA_InvokePatternId, UIA_IsEnabledPropertyId, UIA_NamePropertyId,
            },
            WindowsAndMessaging::{
                EnumChildWindows, EnumWindows, FindWindowW, GetClassNameW, IsWindowVisible,
            },
        },
    },
    core::{BOOL, w},
};

fn class(window: HWND) -> String {
    let mut name = [0u16; 128];
    let len = unsafe { GetClassNameW(window, &mut name) } as usize;
    String::from_utf16_lossy(&name[..len])
}

unsafe extern "system" fn find(window: HWND, data: LPARAM) -> BOOL {
    let c = class(window);
    if (c == "TopLevelWindowForOverflowXamlIsland" || c == "NotifyIconOverflowWindow")
        && unsafe { IsWindowVisible(window) }.as_bool()
    {
        unsafe { *(data.0 as *mut bool) = true };
        return BOOL(0);
    }
    BOOL(1)
}

fn open() -> bool {
    let mut found = false;
    let _ = unsafe { EnumWindows(Some(find), LPARAM((&raw mut found) as isize)) };
    found
}

unsafe extern "system" fn bridges(window: HWND, data: LPARAM) -> BOOL {
    let list = unsafe { &mut *(data.0 as *mut Vec<isize>) };
    if matches!(
        class(window).as_str(),
        "Windows.UI.Composition.DesktopWindowContentBridge"
            | "Windows.UI.Input.InputSite.WindowClass"
    ) {
        list.push(window.0 as isize);
    }
    BOOL(1)
}

fn round(timeout: u32) -> String {
    let t = Instant::now();
    let mut log = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(automation) =
            CoCreateInstance::<_, IUIAutomation2>(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
        else {
            return "no UIA".into();
        };
        let _ = automation.SetConnectionTimeout(timeout);
        let _ = automation.SetTransactionTimeout(timeout);
        let _ = automation.SetAutoSetFocus(false);
        log.push(format!("uia {}ms", t.elapsed().as_millis()));
        let Ok(taskbar) = FindWindowW(w!("Shell_TrayWnd"), None) else {
            return "no taskbar".into();
        };
        let mut list = Vec::<isize>::new();
        let _ = EnumChildWindows(
            Some(taskbar),
            Some(bridges),
            LPARAM((&raw mut list) as isize),
        );
        log.push(format!(
            "bridges={} {}ms",
            list.len(),
            t.elapsed().as_millis()
        ));
        for bridge in list {
            let s = Instant::now();
            let Ok(root) = automation.ElementFromHandle(HWND(bridge as *mut _)) else {
                log.push("root failed".into());
                continue;
            };
            let cache = automation
                .CreateCacheRequest()
                .unwrap_or_else(|_| unreachable!());
            let _ = cache.AddProperty(UIA_ClassNamePropertyId);
            let _ = cache.AddProperty(UIA_IsEnabledPropertyId);
            let cond = automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"SystemTrayIcon".into())
                .unwrap_or_else(|_| unreachable!());
            let nodes = root.FindAllBuildCache(TreeScope_Descendants, &cond, &cache);
            match nodes {
                Err(e) => log.push(format!(
                    "find err {:?} {}ms",
                    e.code(),
                    s.elapsed().as_millis()
                )),
                Ok(nodes) => {
                    let n = nodes.Length().unwrap_or(-1);
                    log.push(format!("found {n} in {}ms", s.elapsed().as_millis()));
                    for i in 0..n {
                        let Ok(e) = nodes.GetElement(i) else { continue };
                        let name = e
                            .CachedClassName()
                            .map(|s| s.to_string())
                            .unwrap_or_default();
                        log.push(format!(
                            "cls{i}={name} en={:?}",
                            e.CachedIsEnabled().map(|b| b.as_bool())
                        ));
                        if name != "SystemTray.NormalButton" {
                            continue;
                        }
                        let text = automation
                            .CreatePropertyCondition(
                                UIA_AutomationIdPropertyId,
                                &"InnerTextBlock".into(),
                            )
                            .unwrap_or_else(|_| unreachable!());
                        let raw_cache = automation
                            .CreateCacheRequest()
                            .unwrap_or_else(|_| unreachable!());
                        let _ = raw_cache.AddProperty(UIA_NamePropertyId);
                        let _ = raw_cache.SetTreeFilter(
                            &automation
                                .RawViewCondition()
                                .unwrap_or_else(|_| unreachable!()),
                        );
                        let glyph = e
                            .FindAllBuildCache(TreeScope_Children, &text, &raw_cache)
                            .ok()
                            .map(|kids| {
                                (0..kids.Length().unwrap_or(0))
                                    .filter_map(|k| kids.GetElement(k).ok())
                                    .filter_map(|kid| kid.CachedName().ok())
                                    .map(|n| n.to_string())
                                    .collect::<String>()
                            })
                            .unwrap_or_default();
                        let own = e.CurrentName().map(|n| n.to_string()).unwrap_or_default();
                        let id = e
                            .CurrentAutomationId()
                            .map(|n| n.to_string())
                            .unwrap_or_default();
                        log.push(format!("name{i}={own:?} id={id:?}"));
                        if let Ok(all) = e.FindAll(
                            TreeScope_Descendants,
                            &automation
                                .CreateTrueCondition()
                                .unwrap_or_else(|_| unreachable!()),
                        ) {
                            for k in 0..all.Length().unwrap_or(0) {
                                if let Ok(kid) = all.GetElement(k) {
                                    let kn = kid
                                        .CurrentName()
                                        .map(|n| n.to_string())
                                        .unwrap_or_default();
                                    log.push(format!(
                                        "  kid id={:?} cls={:?} name={:X?}",
                                        kid.CurrentAutomationId()
                                            .map(|n| n.to_string())
                                            .unwrap_or_default(),
                                        kid.CurrentClassName()
                                            .map(|n| n.to_string())
                                            .unwrap_or_default(),
                                        kn.chars().take(6).map(|c| c as u32).collect::<Vec<_>>()
                                    ));
                                }
                            }
                        }
                        if let Ok(walker) = automation.RawViewWalker() {
                            let mut kid = walker.GetFirstChildElement(&e).ok();
                            while let Some(k) = kid {
                                log.push(format!(
                                    "  raw id={:?} cls={:?} name={:X?} type={:?}",
                                    k.CurrentAutomationId()
                                        .map(|n| n.to_string())
                                        .unwrap_or_default(),
                                    k.CurrentClassName()
                                        .map(|n| n.to_string())
                                        .unwrap_or_default(),
                                    k.CurrentName()
                                        .map(|n| n.to_string())
                                        .unwrap_or_default()
                                        .chars()
                                        .take(6)
                                        .map(|c| c as u32)
                                        .collect::<Vec<_>>(),
                                    k.CurrentControlType().map(|t| t.0)
                                ));
                                kid = walker.GetNextSiblingElement(&k).ok();
                            }
                        }
                        log.push(format!(
                            "glyph{i}={:X?}",
                            glyph.chars().map(|c| c as u32).collect::<Vec<_>>()
                        ));
                        if !glyph
                            .chars()
                            .any(|c| matches!(c, '\u{E971}' | '\u{E972}' | '\u{E70E}' | '\u{E70D}'))
                        {
                            continue;
                        }
                        let auto = format!("{:04X}", glyph.chars().next().map_or(0, |c| c as u32));
                        let s = Instant::now();
                        let r = e
                            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                            .and_then(|p| p.Invoke());
                        log.push(format!(
                            "invoke[{i} '{auto}'] {:?} {}ms",
                            r.map_err(|e| e.code()),
                            s.elapsed().as_millis()
                        ));
                        break;
                    }
                }
            }
        }
    }
    let s = Instant::now();
    while s.elapsed() < Duration::from_millis(1200) && !open() {
        std::thread::sleep(Duration::from_millis(5));
    }
    log.push(if open() {
        format!("shown +{}ms", s.elapsed().as_millis())
    } else {
        "NOT shown".into()
    });
    log.join(" | ")
}

fn main() {
    let rounds: usize = std::env::args()
        .nth(1)
        .and_then(|n| n.parse().ok())
        .unwrap_or(3);
    for r in 0..rounds {
        let line = std::thread::spawn(|| round(400)).join().unwrap_or_default();
        println!("round {r}: {line}");
        std::thread::sleep(Duration::from_millis(300));
        if open() {
            muelle_shell::launcher::toggle_hidden_icons((1500, 34));
            std::thread::sleep(Duration::from_millis(400));
        }
        println!("  closed: {}", !open());
        std::thread::sleep(Duration::from_millis(600));
    }
}
