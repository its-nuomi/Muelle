//! UI Automation stays on its owning MTA thread, including actions and teardown.
//!
//! Only structure changes are watched. A property change subscription on the
//! taskbar crashed Muelle with heap corruption (issue #114): every crash was
//! UI Automation freeing the event's value right after our handler returned,
//! and the handler frees nothing. The tray needs no property events anyway:
//! icons are added and removed as structure changes. The separate tray proxy
//! supplies live images; the registry still supplies the startup/fallback image.
use super::Signal;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, SAFEARRAY},
        UI::{
            Accessibility::*,
            WindowsAndMessaging::{
                ASFW_ANY, AllowSetForegroundWindow, EnumChildWindows, GetClassNameW,
            },
        },
    },
    core::{BOOL, Interface, Ref, implement},
};

#[implement(IUIAutomationStructureChangedEventHandler)]
struct Changed(Signal);
impl IUIAutomationStructureChangedEventHandler_Impl for Changed_Impl {
    fn HandleStructureChangedEvent(
        &self,
        _: Ref<IUIAutomationElement>,
        _: StructureChangeType,
        _: *const SAFEARRAY,
    ) -> windows::core::Result<()> {
        self.0.refresh();
        Ok(())
    }
}

pub(super) struct Client {
    automation: IUIAutomation2,
    root: Option<IUIAutomationElement>,
    event_root: Option<IUIAutomationElement>,
    handler: IUIAutomationStructureChangedEventHandler,
}
#[derive(Clone)]
pub(super) struct Button {
    pub element: IUIAutomationElement,
    pub rect: RECT,
    pub name: String,
}

impl Client {
    pub fn new(sender: Signal) -> windows::core::Result<Self> {
        // SAFETY: Caller owns an initialized MTA; all objects remain on it.
        unsafe {
            let automation: IUIAutomation2 =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)?;
            automation.SetConnectionTimeout(800)?;
            automation.SetTransactionTimeout(800)?;
            automation.SetAutoSetFocus(false)?;
            Ok(Self {
                automation,
                root: None,
                event_root: None,
                handler: Changed(sender).into(),
            })
        }
    }

    fn connect(&mut self) -> windows::core::Result<IUIAutomationElement> {
        if let Some(root) = &self.root {
            return Ok(root.clone());
        }
        unsafe extern "system" fn child(window: HWND, data: LPARAM) -> BOOL {
            let result = unsafe { &mut *(data.0 as *mut Vec<isize>) };
            let mut class = [0u16; 128];
            // SAFETY: Fixed capacity class-name buffer; EnumChildWindows supplies HWND.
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
        // SAFETY: Read-only traversal. The bridge exposes the real tray buttons even
        // when Shell_TrayWnd itself exposes only its legacy, empty accessibility tree.
        unsafe {
            let taskbar = muelle_shell::taskbar::explorer_taskbar().ok_or_else(|| {
                windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL)
            })?;
            let mut bridges = Vec::<isize>::new();
            let _ = EnumChildWindows(
                Some(taskbar),
                Some(child),
                LPARAM((&raw mut bridges) as isize),
            );
            if bridges.is_empty() {
                bridges.push(taskbar.0 as isize);
            }
            let condition = self.automation.CreateOrCondition(
                &self.automation.CreatePropertyCondition(
                    UIA_AutomationIdPropertyId,
                    &"SystemTrayIcon".into(),
                )?,
                &self.automation.CreatePropertyCondition(
                    UIA_AutomationIdPropertyId,
                    &"NotifyItemIcon".into(),
                )?,
            )?;
            // Shell builds can have several XAML bridges. Attach to the tray's
            // actual provider rather than keeping an empty search/task-list root.
            let root = bridges
                .into_iter()
                .find_map(|handle| {
                    let root = self.automation.ElementFromHandle(HWND(handle as _)).ok()?;
                    root.FindFirst(TreeScope_Descendants, &condition).ok()?;
                    Some(root)
                })
                .ok_or_else(|| {
                    windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL)
                })?;
            // The XAML bridge is a query fragment, not the event tree's owner.
            // Subscribe through Shell's HWND root so removal events are in scope.
            let event_root = self.automation.ElementFromHandle(taskbar)?;
            self.automation.AddStructureChangedEventHandler(
                &event_root,
                TreeScope_Subtree,
                None,
                &self.handler,
            )?;
            self.event_root = Some(event_root);
            self.root = Some(root.clone());
            Ok(root)
        }
    }

    pub fn buttons(&mut self) -> windows::core::Result<Vec<Button>> {
        let root = self.connect()?;
        // SAFETY: Batched property cache avoids one cross-process call per property.
        let result = (|| unsafe {
            let cache = self.automation.CreateCacheRequest()?;
            for property in [
                UIA_AutomationIdPropertyId,
                UIA_NamePropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsEnabledPropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            let condition = self
                .automation
                .CreatePropertyCondition(UIA_AutomationIdPropertyId, &"NotifyItemIcon".into())?;
            let nodes = root.FindAllBuildCache(TreeScope_Descendants, &condition, &cache)?;
            let mut buttons = Vec::new();
            for index in 0..nodes.Length()?.min(32) {
                let element = nodes.GetElement(index)?;
                if !element.CachedIsEnabled()?.as_bool() {
                    continue;
                }
                // An image alone is not an actionable notification icon.
                if element
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)
                    .is_err()
                {
                    continue;
                }
                buttons.push(Button {
                    rect: element.CachedBoundingRectangle()?,
                    name: element.CachedName()?.to_string(),
                    element,
                });
            }
            Ok(buttons)
        })();
        if result.is_err() {
            self.disconnect();
        }
        result
    }

    pub fn connected(&self) -> bool {
        self.root.is_some()
    }

    pub fn same_element(&self, a: &IUIAutomationElement, b: &IUIAutomationElement) -> bool {
        // SAFETY: Both elements belong to this client's MTA. UIA compares
        // their runtime identities, which survive a change of screen bounds.
        unsafe { self.automation.CompareElements(a, b) }.is_ok_and(|same| same.as_bool())
    }

    pub fn invoke(button: &Button, context: bool) -> windows::core::Result<()> {
        // SAFETY: Only the real, currently bound button is invoked. No fabricated
        // callback message, keyboard focus changes or Explorer memory access.
        unsafe {
            // The click belongs to Muelle, not the tray app. UIA invokes
            // through Explorer, so let Shell hand the user's temporary
            // foreground right to the actual callback owner. Without it, an
            // app that lives in the tray (closed to it) restores its window
            // behind others or not at all (#206), and Electron abandons its
            // menu when SetForegroundWindow is refused (#122).
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            if context {
                button
                    .element
                    .cast::<IUIAutomationElement3>()?
                    .ShowContextMenu()
            } else {
                button
                    .element
                    .GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId)?
                    .Invoke()
            }
        }
    }

    fn disconnect(&mut self) {
        // SAFETY: Registrations and COM objects belong to this MTA.
        unsafe {
            if let Some(root) = self.event_root.take() {
                let _ = self
                    .automation
                    .RemoveStructureChangedEventHandler(&root, &self.handler);
            }
        }
        self.root = None;
    }
}
impl Drop for Client {
    fn drop(&mut self) {
        self.disconnect();
    }
}

/// Native icon bounds must match exactly one current tray button, tolerating
/// small rounding/layout shifts (e.g., Windows 11 26H2 Build 26300 reports
/// `Shell_NotifyIconGetRect` shifted 1 px left of UIA's `NotifyItemIcon`).
pub(super) fn contains(button: RECT, icon: RECT) -> bool {
    const SLOP: i64 = 4;
    if icon.right <= icon.left
        || icon.bottom <= icon.top
        || button.right <= button.left
        || button.bottom <= button.top
    {
        return false;
    }
    let bl = i64::from(button.left);
    let bt = i64::from(button.top);
    let br = i64::from(button.right);
    let bb = i64::from(button.bottom);
    let il = i64::from(icon.left);
    let it = i64::from(icon.top);
    let ir = i64::from(icon.right);
    let ib = i64::from(icon.bottom);
    let cx = il + (ir - il) / 2;
    let cy = it + (ib - it) / 2;
    bl <= cx
        && cx < br
        && bt <= cy
        && cy < bb
        && il >= bl - SLOP
        && it >= bt - SLOP
        && ir <= br + SLOP
        && ib <= bb + SLOP
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_zero_bounds_never_match_a_live_button() {
        let button = RECT {
            left: -40,
            top: -20,
            right: 20,
            bottom: 20,
        };
        assert!(!contains(button, RECT::default()));
    }
    #[test]
    fn nearby_icon_cannot_activate_another_button() {
        let button = RECT {
            left: 100,
            top: 800,
            right: 140,
            bottom: 840,
        };
        let neighbor = RECT {
            left: 140,
            top: 800,
            right: 180,
            bottom: 840,
        };
        assert!(!contains(button, neighbor));
    }
    #[test]
    fn supports_negative_monitor_coordinates_and_scaled_bounds() {
        let button = RECT {
            left: -120,
            top: -60,
            right: -80,
            bottom: 0,
        };
        let icon = RECT {
            left: -110,
            top: -40,
            right: -90,
            bottom: -20,
        };
        assert!(contains(button, icon));
    }
    #[test]
    fn tolerates_one_pixel_offset_without_matching_neighbor() {
        let first_button = RECT {
            left: 2089,
            top: 1598,
            right: 2137,
            bottom: 1670,
        };
        let second_button = RECT {
            left: 2137,
            top: 1598,
            right: 2185,
            bottom: 1670,
        };
        let first_icon = RECT {
            left: 2088,
            top: 1598,
            right: 2136,
            bottom: 1670,
        };
        let second_icon = RECT {
            left: 2136,
            top: 1598,
            right: 2184,
            bottom: 1670,
        };
        let overflow_icon = RECT {
            left: 2040,
            top: 1598,
            right: 2088,
            bottom: 1670,
        };
        let oversized_icon = RECT {
            left: 0,
            top: 1598,
            right: 2560,
            bottom: 1670,
        };
        assert!(contains(first_button, first_icon));
        assert!(!contains(second_button, first_icon));
        assert!(contains(second_button, second_icon));
        assert!(!contains(first_button, second_icon));
        assert!(!contains(first_button, overflow_icon));
        assert!(!contains(first_button, oversized_icon));
    }
}
