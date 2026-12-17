//! The apps pinned to Windows' Start menu, in Start's order, so the launcher
//! that takes Start's place shows the same ones.
//!
//! Windows 11 keeps them in an undocumented file; the only reader is the one
//! behind PowerShell's `Export-StartLayout`, a COM object in
//! `StartTileData.dll` that writes them out as JSON. It is called directly,
//! without starting PowerShell. Where it is missing or writes another format
//! (Windows 10's tiles), there is no list and the launcher falls back to its
//! own. Windows lets no other program pin to Start, so this only reads.

use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};

use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::core::{GUID, HSTRING, PCWSTR, PWSTR};

/// `StartLayoutCmdlet`.
const START_LAYOUT: GUID = GUID::from_u128(0x75ab852c_0441_46d4_a205_ef0a33f98255);

/// The interface behind `Export-StartLayout`, with Windows' names. Only the
/// first method is called.
#[allow(non_snake_case)]
mod cmdlet {
    use windows::core::{HRESULT, IUnknown, IUnknown_Vtbl, PCWSTR};
    use windows_core::interface;

    #[interface("0bac4102-61e9-48a5-93dd-d295aba65369")]
    pub unsafe trait IStartLayoutCmdlet: IUnknown {
        pub unsafe fn ExportStartLayout(&self, path: PCWSTR) -> HRESULT;
    }

    /// The interface's methods are private to this module.
    ///
    /// # Safety
    /// `path` must point to a NUL-terminated path that outlives the call.
    pub(super) unsafe fn export(layout: &IStartLayoutCmdlet, path: PCWSTR) -> HRESULT {
        // SAFETY: Upheld by the caller.
        unsafe { layout.ExportStartLayout(path) }
    }
}

/// The apps pinned to Start, in order, each as its id in the Start menu's
/// list of apps (`shell:AppsFolder\<id>`), or as the name Start shows for a
/// shortcut that has no id. `None` where Windows gives no list. Called on a
/// thread with COM initialized; takes a few tens of milliseconds.
#[must_use]
pub fn pinned() -> Option<Vec<String>> {
    static CALLS: AtomicU32 = AtomicU32::new(0);
    let file = std::env::temp_dir().join(format!(
        "muelle-start-{}-{}.json",
        std::process::id(),
        CALLS.fetch_add(1, Ordering::Relaxed)
    ));
    let path = HSTRING::from(file.as_os_str());
    // SAFETY: The path outlives the call; the object is released on drop.
    let exported = unsafe {
        CoCreateInstance::<_, cmdlet::IStartLayoutCmdlet>(&START_LAYOUT, None, CLSCTX_INPROC_SERVER)
            .ok()
            .is_some_and(|layout| cmdlet::export(&layout, PCWSTR(path.as_ptr())).is_ok())
    };
    let text = exported
        .then(|| std::fs::read_to_string(&file).ok())
        .flatten();
    let _ = std::fs::remove_file(&file);
    parse(&text?, shortcut)
}

/// The pins in Start's JSON layout; `shortcut` names the app behind a pinned
/// shortcut.
fn parse(text: &str, shortcut: impl Fn(&str) -> Option<String>) -> Option<Vec<String>> {
    let layout: serde_json::Value = serde_json::from_str(text).ok()?;
    let pins = layout.get("pinnedList")?.as_array()?;
    Some(
        pins.iter()
            .filter_map(|pin| {
                let text = |key| pin.get(key).and_then(serde_json::Value::as_str);
                text("packagedAppId")
                    .or_else(|| text("desktopAppId"))
                    .map(str::to_owned)
                    .or_else(|| shortcut(&expand(text("desktopAppLink")?)))
            })
            .collect(),
    )
}

/// The app id Windows gives the shortcut at `path`, or else its name.
fn shortcut(path: &str) -> Option<String> {
    if !Path::new(path).is_file() {
        return None;
    }
    let take = |text: PWSTR| {
        // SAFETY: A string from the shell, copied, then freed.
        unsafe {
            let copy = text.to_string().ok();
            CoTaskMemFree(Some(text.0 as *const _));
            copy
        }
    };
    // SAFETY: A shell item for an existing file, and two of its strings.
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(path), None).ok()?;
        item.GetString(&PKEY_AppUserModel_ID)
            .ok()
            .and_then(take)
            .filter(|id| !id.is_empty())
            .or_else(|| item.GetDisplayName(SIGDN_NORMALDISPLAY).ok().and_then(take))
    }
}

/// Replaces each `%NAME%` with that environment variable, as the layout
/// writes the shortcuts' folders.
fn expand(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let known = after
            .find('%')
            .and_then(|end| Some((end, std::env::var(&after[..end]).ok()?)));
        if let Some((end, value)) = known {
            out.push_str(&value);
            rest = &after[end + 1..];
        } else {
            // Not a variable: kept as it was.
            out.push('%');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_pin_keeps_its_place() {
        let text = r#"{"pinnedList":[
            {"packagedAppId":"Microsoft.WindowsStore_8wekyb3d8bbwe!App"},
            {"desktopAppLink":"%MUELLE_TEST_START%\\Word.lnk"},
            {"desktopAppLink":"%MUELLE_TEST_START%\\Gone.lnk"},
            {"desktopAppId":"MSEdge"}
        ]}"#;
        // SAFETY: Only this test reads the variable.
        unsafe { std::env::set_var("MUELLE_TEST_START", r"C:\Start") };
        let pins = parse(text, |path| {
            (path == r"C:\Start\Word.lnk").then(|| "Microsoft.Office.WINWORD.EXE.15".to_owned())
        });
        assert_eq!(
            pins.as_deref(),
            Some(
                &[
                    "Microsoft.WindowsStore_8wekyb3d8bbwe!App".to_owned(),
                    "Microsoft.Office.WINWORD.EXE.15".to_owned(),
                    "MSEdge".to_owned(),
                ][..]
            )
        );
        // Windows 10 writes its tiles as XML.
        assert_eq!(parse("<LayoutModificationTemplate/>", |_| None), None);
    }

    #[test]
    fn only_known_variables_are_replaced() {
        // SAFETY: Only this test reads the variable.
        unsafe { std::env::set_var("MUELLE_TEST_EXPAND", r"C:\Data") };
        assert_eq!(expand(r"%MUELLE_TEST_EXPAND%\a.lnk"), r"C:\Data\a.lnk");
        assert_eq!(expand(r"100%\a.lnk"), r"100%\a.lnk");
        assert_eq!(
            expand(r"a%NO_SUCH_VARIABLE_HERE%b"),
            r"a%NO_SUCH_VARIABLE_HERE%b"
        );
    }

    #[test]
    #[ignore = "Reads this PC's Start menu"]
    fn native_reads_the_pins_of_start() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM for this test thread; never uninitialized.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        for _ in 0..3 {
            let started = std::time::Instant::now();
            let pins = pinned();
            eprintln!(
                "{:?} in {:?}",
                pins.as_ref().map(Vec::len),
                started.elapsed()
            );
            assert!(pins.is_some_and(|pins| !pins.is_empty()));
        }
    }
}
