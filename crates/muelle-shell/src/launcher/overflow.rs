//! Direct UI Automation invocation of the taskbar's "Show hidden icons"
//! chevron, plus focus verification for the `Win+B` + `Space` fallback.
//!
//! Sending `Win+B` followed by `Space` races Windows 11's XAML taskbar when
//! cold: `Shell_TrayWnd` becomes foreground immediately with initial keyboard
//! focus on `StartButton`, so a blind `Space` opens the Start menu on the first
//! click (#273). Invoking the chevron button directly via UIA avoids keyboard
//! simulation altogether; when falling back to `Win+B`, UIA confirms focus has
//! left `StartButton` before sending `Space`.

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize,
        },
        UI::{
            Accessibility::{
                CUIAutomation8, IUIAutomation2, IUIAutomationElement, IUIAutomationInvokePattern,
                TreeScope_Children, TreeScope_Descendants, UIA_AutomationIdPropertyId,
                UIA_ClassNamePropertyId, UIA_InvokePatternId, UIA_IsEnabledPropertyId,
                UIA_NamePropertyId,
            },
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, EnumChildWindows, FindWindowExW, GetClassNameW,
            },
        },
    },
    core::{BOOL, w},
};

/// Segoe Fluent / MDL2 Icons glyphs used by Windows 11's system-tray overflow
/// chevron button (`InnerTextBlock`): language-independent across every locale.
const CHEVRON_GLYPHS: [char; 4] = [
    '\u{E971}', // ChevronUpSmall / ChevronUpMed
    '\u{E972}', // ChevronDownSmall
    '\u{E70E}', // ChevronUp
    '\u{E70D}', // ChevronDown
];

const UIA_TIMEOUT_MS: u32 = 400;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum FocusCheck {
    /// Keyboard focus is on a tray notification control safe to activate.
    TrayFocused,
    /// Keyboard focus is on Start, Search, or a pinned/running taskbar button:
    /// sending Space would open Start or launch an app instead of hidden icons.
    UnsafeTaskbarControl,
    /// Focus could not be classified via UIA.
    Unknown,
}

fn is_chevron_glyph(text: &str) -> bool {
    text.chars().any(|ch| CHEVRON_GLYPHS.contains(&ch))
}

fn classify_focus(automation_id: &str, class_name: &str) -> FocusCheck {
    if automation_id == "SystemTrayIcon" && class_name != "SystemTray.ShowDesktopButton" {
        return FocusCheck::TrayFocused;
    }
    if automation_id == "1502" && class_name == "Button" {
        return FocusCheck::TrayFocused;
    }
    if matches!(
        automation_id,
        "StartButton" | "SearchButton" | "SearchGleamButton" | "TaskViewButton" | "WidgetsButton"
    ) || automation_id.starts_with("Appid:")
        || class_name.starts_with("Taskbar.TaskListButton")
        || matches!(class_name, "Start" | "ToggleButton")
    {
        return FocusCheck::UnsafeTaskbarControl;
    }
    FocusCheck::Unknown
}

struct ComGuard(bool);

impl ComGuard {
    fn init_mta() -> Self {
        // SAFETY: Called on a short-lived worker thread owned by Muelle.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: Matches the successful `CoInitializeEx` on this thread.
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub(super) struct UiaSession {
    _com: ComGuard,
    automation: IUIAutomation2,
}

impl UiaSession {
    pub(super) fn new() -> Option<Self> {
        let com = ComGuard::init_mta();
        // SAFETY: MTA COM apartment initialized above; bounded timeouts keep
        // cross-process UIA queries from ever stalling the worker thread.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER).ok()?;
            let _ = automation.SetConnectionTimeout(UIA_TIMEOUT_MS);
            let _ = automation.SetTransactionTimeout(UIA_TIMEOUT_MS);
            let _ = automation.SetAutoSetFocus(false);
            Some(Self {
                _com: com,
                automation,
            })
        }
    }

    /// Invokes the taskbar's hidden-icons chevron button directly via UIA
    /// without injecting any keyboard events.
    pub(super) fn invoke_chevron(&self) -> bool {
        let Some(taskbar) = crate::taskbar::explorer_taskbar() else {
            return false;
        };
        if self.invoke_windows11_chevron(taskbar) {
            return true;
        }
        self.invoke_windows10_chevron(taskbar)
    }

    /// Classifies the element currently holding keyboard focus so the `Win+B`
    /// fallback never sends `Space` while Start or another taskbar button has focus.
    pub(super) fn focus_check(&self) -> FocusCheck {
        // SAFETY: Read-only UIA query with bounded transaction timeout.
        unsafe {
            let Ok(focused) = self.automation.GetFocusedElement() else {
                return FocusCheck::Unknown;
            };
            let auto_id = focused
                .CurrentAutomationId()
                .map(|s| s.to_string())
                .unwrap_or_default();
            let class_name = focused
                .CurrentClassName()
                .map(|s| s.to_string())
                .unwrap_or_default();
            classify_focus(&auto_id, &class_name)
        }
    }

    fn invoke_windows11_chevron(&self, taskbar: HWND) -> bool {
        unsafe extern "system" fn collect_bridges(window: HWND, data: LPARAM) -> BOOL {
            let result = unsafe { &mut *(data.0 as *mut Vec<isize>) };
            let mut class = [0u16; 128];
            // SAFETY: Fixed buffer; EnumChildWindows provides a valid child HWND.
            let len = unsafe { GetClassNameW(window, &mut class) } as usize;
            if matches!(
                String::from_utf16_lossy(&class[..len]).as_str(),
                "Windows.UI.Composition.DesktopWindowContentBridge"
                    | "Windows.UI.Input.InputSite.WindowClass"
            ) {
                result.push(window.0 as isize);
            }
            (result.len() < 8).into()
        }

        let mut bridges = Vec::<isize>::new();
        // SAFETY: Enumerates child windows of `Shell_TrayWnd` into `bridges`.
        unsafe {
            let _ = EnumChildWindows(
                Some(taskbar),
                Some(collect_bridges),
                LPARAM((&raw mut bridges) as isize),
            );
        }
        if bridges.is_empty() {
            return false;
        }

        for handle in bridges {
            if self.invoke_chevron_in_bridge(HWND(handle as *mut _)) {
                return true;
            }
        }
        false
    }

    fn invoke_chevron_in_bridge(&self, bridge: HWND) -> bool {
        // SAFETY: Read-only batched UIA traversal followed by a single standard
        // `IUIAutomationInvokePattern::Invoke` on the matched chevron button.
        unsafe {
            let Ok(root) = self.automation.ElementFromHandle(bridge) else {
                return false;
            };
            let Ok(cache) = self.automation.CreateCacheRequest() else {
                return false;
            };
            for prop in [UIA_ClassNamePropertyId, UIA_IsEnabledPropertyId] {
                if cache.AddProperty(prop).is_err() {
                    return false;
                }
            }
            let Ok(tray_cond) = self
                .automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"SystemTrayIcon".into())
            else {
                return false;
            };
            let Ok(nodes) = root.FindAllBuildCache(TreeScope_Descendants, &tray_cond, &cache)
            else {
                return false;
            };
            let Ok(count) = nodes.Length() else {
                return false;
            };
            let Ok(text_cond) = self
                .automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"InnerTextBlock".into())
            else {
                return false;
            };
            let Ok(text_cache) = self.automation.CreateCacheRequest() else {
                return false;
            };
            if text_cache.AddProperty(UIA_NamePropertyId).is_err() {
                return false;
            }
            // The button's glyph is in a text that only the raw view shows:
            // the default control view hides it, the chevron was never found
            // and every click fell back to Win+B and Space (#291).
            let Ok(raw) = self.automation.RawViewCondition() else {
                return false;
            };
            if text_cache.SetTreeFilter(&raw).is_err() {
                return false;
            }

            for index in 0..count.min(32) {
                let Ok(element) = nodes.GetElement(index) else {
                    continue;
                };
                if !element
                    .CachedIsEnabled()
                    .map(|v| v.as_bool())
                    .unwrap_or(false)
                {
                    continue;
                }
                let class_name = element
                    .CachedClassName()
                    .map(|s| s.to_string())
                    .unwrap_or_default();
                if class_name != "SystemTray.NormalButton" {
                    continue;
                }
                if !self.has_chevron_glyph(&element, &text_cond, &text_cache) {
                    continue;
                }
                return invoke_element(&element);
            }
        }
        false
    }

    fn has_chevron_glyph(
        &self,
        button: &IUIAutomationElement,
        cond: &windows::Win32::UI::Accessibility::IUIAutomationCondition,
        cache: &windows::Win32::UI::Accessibility::IUIAutomationCacheRequest,
    ) -> bool {
        // SAFETY: Read-only child text lookup on an already-validated button.
        unsafe {
            let Ok(children) = button.FindAllBuildCache(TreeScope_Children, cond, cache) else {
                return false;
            };
            let Ok(len) = children.Length() else {
                return false;
            };
            for idx in 0..len.min(8) {
                if let Ok(child) = children.GetElement(idx)
                    && let Ok(name) = child.CachedName()
                    && is_chevron_glyph(&name.to_string())
                {
                    return true;
                }
            }
        }
        false
    }

    fn invoke_windows10_chevron(&self, taskbar: HWND) -> bool {
        // SAFETY: Standard read-only child lookup for Windows 10's classic
        // `TrayNotifyWnd` chevron button, invoked via UIA `InvokePattern`.
        unsafe {
            let Ok(notify) = FindWindowExW(Some(taskbar), None, w!("TrayNotifyWnd"), None) else {
                return false;
            };
            let Ok(button) = FindWindowExW(Some(notify), None, w!("Button"), None) else {
                return false;
            };
            let Ok(element) = self.automation.ElementFromHandle(button) else {
                return false;
            };
            if !element
                .CurrentIsEnabled()
                .map(|v| v.as_bool())
                .unwrap_or(false)
            {
                return false;
            }
            invoke_element(&element)
        }
    }
}

fn invoke_element(element: &IUIAutomationElement) -> bool {
    // SAFETY: Grants Explorer permission to bring the overflow flyout forward
    // and invokes the validated button's standard UIA InvokePattern.
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        element
            .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
            .and_then(|pattern| pattern.Invoke())
            .is_ok()
    }
}

#[cfg(test)]
mod tests {
    use super::{FocusCheck, classify_focus, is_chevron_glyph};

    #[test]
    fn chevron_glyph_matches_windows_fluent_and_mdl2_chevrons_only() {
        for glyph in ["\u{E971}", "\u{E972}", "\u{E70E}", "\u{E70D}"] {
            assert!(is_chevron_glyph(glyph), "expected chevron for {glyph:?}");
        }
        for other in ["", "ESP LAA", "\u{EC3F}", "Show hidden icons", "Inicio"] {
            assert!(!is_chevron_glyph(other), "unexpected match for {other:?}");
        }
    }

    #[test]
    fn focus_classifier_blocks_start_and_task_buttons_and_allows_tray() {
        assert_eq!(
            classify_focus("SystemTrayIcon", "SystemTray.NormalButton"),
            FocusCheck::TrayFocused
        );
        assert_eq!(classify_focus("1502", "Button"), FocusCheck::TrayFocused);
        assert_eq!(
            classify_focus("StartButton", "ToggleButton"),
            FocusCheck::UnsafeTaskbarControl
        );
        assert_eq!(
            classify_focus("SearchButton", "ToggleButton"),
            FocusCheck::UnsafeTaskbarControl
        );
        assert_eq!(
            classify_focus(
                "Appid: Microsoft.Windows.Explorer",
                "Taskbar.TaskListButtonAutomationPeer"
            ),
            FocusCheck::UnsafeTaskbarControl
        );
        assert_eq!(
            classify_focus("", "Start"),
            FocusCheck::UnsafeTaskbarControl
        );
        assert_eq!(
            classify_focus("SystemTrayIcon", "SystemTray.ShowDesktopButton"),
            FocusCheck::Unknown
        );
    }
}
