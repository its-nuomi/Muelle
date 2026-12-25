use std::{
    collections::HashMap,
    env,
    ffi::c_void,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
    time::SystemTime,
};

use windows::{
    Win32::{
        Storage::{
            EnhancedStorage::{
                PKEY_AppUserModel_ID, PKEY_Link_Arguments, PKEY_Link_TargetParsingPath,
            },
            FileSystem::GetDriveTypeW,
            Packaging::Appx::GetPackagesByPackageFamily,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ},
            Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW},
        },
        UI::{
            Shell::{
                BHID_SFUIObject, CMF_NORMAL, CMINVOKECOMMANDINFO, GCS_VERBW, IContextMenu,
                IShellItem, IShellItem2, IShellLinkW, PropertiesSystem::IPropertyStore,
                SHCreateItemFromParsingName, ShellLink,
            },
            WindowsAndMessaging::{
                CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID, SW_SHOWNORMAL,
            },
        },
    },
    core::{HSTRING, Interface, PCSTR, PCWSTR, PSTR, PWSTR, w},
};

const TASKBAND: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Taskband");
/// File Explorer's identity, which its shortcuts and jump list carry but its
/// windows do not: the dock tracks it as `explorer.exe`.
pub const EXPLORER_APP_ID: &str = "Microsoft.Windows.Explorer";

use crate::{
    tracker::{APPS_FOLDER, is_program, normalize_id},
    watch::RegistryWatch,
};

/// The apps pinned to the Windows taskbar, in the taskbar's order: desktop
/// apps by the program their shortcut opens, Store apps (Media Player, Phone
/// Link, WhatsApp...) as `shell:AppsFolder\<AppUserModelID>`.
///
/// Desktop pins are the shortcuts in `User Pinned\TaskBar`. The order, and
/// the Store apps, which have no shortcut there, come from
/// `Taskband\Favorites`, an undocumented binary list. It is only searched
/// for those shortcut names and for AppUserModelIDs, so if its format
/// changes the desktop pins still come, in alphabetical order.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn taskbar_pins() -> Vec<String> {
    taskbar_pins_if_readable().unwrap_or_default()
}

/// Like [`taskbar_pins`], but `None` when Windows' pinned list cannot be
/// read at all, so a failed read is never mistaken for "everything was
/// unpinned".
#[must_use]
pub fn taskbar_pins_if_readable() -> Option<Vec<String>> {
    let appdata = env::var("APPDATA").ok()?;
    let folder = PathBuf::from(appdata)
        .join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    let links = fs::read_dir(folder).map(|entries| {
        entries
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"))
            })
            .collect::<Vec<PathBuf>>()
    });
    // Either source alone still gives pins: Windows 10 may have shortcuts
    // and no `Favorites` value yet, if the taskbar was never edited.
    let (favorites, mut links) = match (favorites(), links) {
        (None, Err(_)) => return None,
        (favorites, links) => (favorites.unwrap_or_default(), links.unwrap_or_default()),
    };
    links.sort();

    // (position in Favorites, id); shortcuts it does not mention go last.
    let mut found: Vec<(usize, String)> = Vec::new();
    for link in &links {
        let Some(id) = shortcut_id(link) else {
            continue;
        };
        let position = link
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| find_utf16(&favorites, name))
            .unwrap_or(usize::MAX);
        found.push((position, id));
    }
    found.extend(
        app_user_model_ids(&favorites)
            .into_iter()
            .map(|(position, aumid)| (position, format!("shell:AppsFolder\\{aumid}"))),
    );
    // Stable: shortcuts with the same (unknown) position keep their alphabetical order.
    found.sort_by_key(|(position, _)| *position);

    let mut pins: Vec<String> = Vec::new();
    for (_, id) in found {
        if !pins.contains(&id) {
            pins.push(id);
        }
    }
    Some(pins)
}

/// Tells a window, by posting it `message`, when apps are pinned to or
/// unpinned from the Windows taskbar (from Start, Explorer or an app's own
/// menu): Explorer rewrites `Taskband` for every pin and unpin.
#[must_use]
pub fn watch(hwnd: isize, message: u32) -> Option<RegistryWatch> {
    RegistryWatch::new(TASKBAND, false, hwnd, message)
}

/// The taskbar's pinned list as Explorer stores it.
fn favorites() -> Option<Vec<u8>> {
    let key = TASKBAND;
    let mut size = 0u32;
    // SAFETY: First call only asks for the size; the second fills a buffer of that size.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut size),
        )
        .ok()
        .ok()?;
        let mut blob = vec![0u8; size as usize];
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("Favorites"),
            RRF_RT_REG_BINARY,
            None,
            Some(blob.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        blob.truncate(size as usize);
        Some(blob)
    }
}

/// Byte offset of `text`, as UTF-16, inside `blob`, ignoring ASCII case.
fn find_utf16(blob: &[u8], text: &str) -> Option<usize> {
    let needle: Vec<u8> = text
        .to_ascii_lowercase()
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect();
    if needle.is_empty() {
        return None;
    }
    let lowered: Vec<u8> = blob.iter().map(u8::to_ascii_lowercase).collect();
    lowered
        .windows(needle.len())
        .position(|window| window == needle.as_slice())
}

/// AppUserModelIDs of Store apps (`Name_publisherid!App`) found in `blob`,
/// with their byte offsets, in order. Strings may start at any byte, so
/// both alignments are read.
fn app_user_model_ids(blob: &[u8]) -> Vec<(usize, String)> {
    let mut found: Vec<(usize, String)> = Vec::new();
    for start in 0..2 {
        let units: Vec<u16> = blob[start.min(blob.len())..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&pair| u16::from_le_bytes(pair))
            .collect();
        let allowed = |unit: u16| {
            char::from_u32(u32::from(unit))
                .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '!'))
        };
        let mut index = 0;
        while index < units.len() {
            if !allowed(units[index]) {
                index += 1;
                continue;
            }
            let begin = index;
            while index < units.len() && allowed(units[index]) {
                index += 1;
            }
            let word = String::from_utf16_lossy(&units[begin..index]);
            if is_app_user_model_id(&word) {
                found.push((start + begin * 2, word));
            }
        }
    }
    found.sort_by_key(|(position, _)| *position);
    found
}

/// `Package.Name_publisherid!AppId`, where the publisher id is 13 lowercase
/// letters and digits.
fn is_app_user_model_id(word: &str) -> bool {
    let Some((family, app)) = word.split_once('!') else {
        return false;
    };
    let Some((name, publisher)) = family.rsplit_once('_') else {
        return false;
    };
    !app.is_empty()
        && !app.contains('!')
        && !name.is_empty()
        && publisher.len() == 13
        && publisher
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// Unpins `id` from the Windows taskbar with the shell's own "Unpin from
/// taskbar" command, so unpinning in the dock unpins there too. Windows lets
/// programs unpin but not pin, so the reverse is not possible. `false` if it
/// is not pinned there or the command is missing.
///
/// Requires COM on the calling thread; it may load shell extensions, so call
/// it off the UI thread.
#[must_use]
pub fn unpin_from_taskbar(id: &str) -> bool {
    let Some(item) = pinned_item(id) else {
        return false;
    };
    invoke_verb(&item, "taskbarunpin")
}

/// What Explorer pinned for `id`: the Store app itself, or the shortcut in
/// `User Pinned\TaskBar` that opens the program.
fn pinned_item(id: &str) -> Option<String> {
    if id.starts_with("shell:AppsFolder\\") || crate::tracker::is_shortcut(id) {
        return Some(id.to_owned());
    }
    let folder = PathBuf::from(env::var("APPDATA").ok()?)
        .join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar");
    fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()))
        .find(|link| {
            if crate::browser_profiles::is_profile(id) {
                shortcut_id(link).as_deref() == Some(id)
            } else {
                link_target(link).is_some_and(|target| normalize_id(&target) == id)
            }
        })
        .map(|link| link.to_string_lossy().into_owned())
}

/// Runs the context menu command `verb` (canonical name) on the shell item
/// at `path`, as clicking it in Explorer would.
fn invoke_verb(path: &str, verb: &str) -> bool {
    // SAFETY: COM objects and the popup menu live for the block; the menu is
    // destroyed before returning.
    unsafe {
        let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None)
        else {
            return false;
        };
        let Ok(menu) = item.BindToHandler::<_, IContextMenu>(None, &BHID_SFUIObject) else {
            return false;
        };
        let Ok(popup) = CreatePopupMenu() else {
            return false;
        };
        let mut done = false;
        if menu
            .QueryContextMenu(popup, 0, 1, 0x7FFF, CMF_NORMAL)
            .is_ok()
        {
            for position in 0..GetMenuItemCount(Some(popup)).max(0) {
                let command = GetMenuItemID(popup, position);
                if command == u32::MAX || command == 0 {
                    continue;
                }
                let offset = (command - 1) as usize;
                let mut name = [0u16; 64];
                let named = menu
                    .GetCommandString(
                        offset,
                        GCS_VERBW,
                        None,
                        PSTR(name.as_mut_ptr().cast()),
                        name.len() as u32,
                    )
                    .is_ok();
                let len = name.iter().position(|&unit| unit == 0).unwrap_or(0);
                if !named || !String::from_utf16_lossy(&name[..len]).eq_ignore_ascii_case(verb) {
                    continue;
                }
                let info = CMINVOKECOMMANDINFO {
                    cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32,
                    // A command offset passed where a verb name would go.
                    lpVerb: PCSTR(offset as *const u8),
                    nShow: SW_SHOWNORMAL.0,
                    ..Default::default()
                };
                done = menu.InvokeCommand(&info).is_ok();
                break;
            }
        }
        let _ = DestroyMenu(popup);
        done
    }
}

/// `false` only when `id` certainly no longer exists: a program removed from
/// a fixed drive, or a Store app that was uninstalled. Programs on removable
/// or network drives count as present; they may just be unplugged.
///
/// Requires COM on the calling thread.
#[must_use]
pub fn app_exists(id: &str) -> bool {
    if crate::browser_profiles::is_profile(id) {
        return crate::browser_profiles::Profile::parse(id)
            .is_some_and(|profile| app_exists(&profile.executable));
    }
    if id.starts_with("shell:AppsFolder\\") {
        if package_family(id).is_some_and(package_installed) {
            return true;
        }
        // Not a package, or none found: the shell decides, as before. It can
        // take seconds at sign-in, while it builds its list of apps.
        // SAFETY: Only asks the shell whether it can resolve the item.
        return unsafe {
            SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(id), None)
        }
        .is_ok();
    }
    let path = Path::new(id);
    let Some(root) = id.get(..3).filter(|root| root.ends_with(":\\")) else {
        return true;
    };
    const DRIVE_FIXED: u32 = 3;
    // SAFETY: Read-only query on a drive root.
    let fixed = unsafe { GetDriveTypeW(&HSTRING::from(root)) } == DRIVE_FIXED;
    !fixed || path.exists()
}

/// The package family of a Store app's `shell:AppsFolder\\Family!App`:
/// `Name_PublisherId`, the publisher id being 13 base-32 characters. None for
/// other apps listed there (desktop programs with an id of their own).
fn package_family(id: &str) -> Option<&str> {
    let (family, _) = id.strip_prefix(APPS_FOLDER)?.split_once('!')?;
    let (name, publisher) = family.rsplit_once('_')?;
    (!name.is_empty()
        && publisher.len() == 13
        && publisher.bytes().all(|byte| byte.is_ascii_alphanumeric()))
    .then_some(family)
}

/// Whether Windows has a package of `family` installed for this user: a
/// lookup in its package list, microseconds, with no shell involved.
fn package_installed(family: &str) -> bool {
    let (mut count, mut length) = (0u32, 0u32);
    // With packages the empty buffers are "too small" and the counts are set
    // all the same; without, it succeeds with none: the count says which.
    // SAFETY: Null buffers with zero lengths only ask for the counts.
    let _ = unsafe {
        GetPackagesByPackageFamily(&HSTRING::from(family), &mut count, None, &mut length, None)
    };
    count > 0
}

pub fn link_target(link: &Path) -> Option<String> {
    read_link(link)?.0
}

/// What the dock pins for the shortcut `link`, as the Windows taskbar does:
/// the program it opens, whatever its arguments, so the program's windows
/// gather under one icon (the arguments still apply when it is opened, see
/// [`launch_target`]); a web app's own identity, under which its windows
/// gather instead (see [`is_separate_app`]); or the shortcut itself when it
/// opens something that is not a program (a script, a document). `None` for
/// shortcuts to no file (File Explorer, Control Panel items) or to a file
/// that no longer exists.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn shortcut_id(link: &Path) -> Option<String> {
    shortcut_id_with(link, false)
}

/// Like [`shortcut_id`], for a shortcut dragged onto the dock: shortcuts that
/// pass arguments to a program (and are neither a browser profile nor a
/// registered web app) keep their own `.lnk` identity so multiple entries for
/// the same program with different parameters and icons can coexist.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn dropped_shortcut_id(link: &Path) -> Option<String> {
    shortcut_id_with(link, true)
}

fn targetless_shortcut_id(aumid: Option<String>, exists: impl Fn(&str) -> bool) -> Option<String> {
    // Store/MSIX shortcuts have no file target; they carry only an AUMID.
    // File Explorer is a built-in pin tracked as `explorer.exe`, because its
    // windows carry no AUMID.
    aumid
        .filter(|app| !app.eq_ignore_ascii_case(EXPLORER_APP_ID))
        .filter(|app| exists(&format!("{APPS_FOLDER}{app}")))
        .map(|app| format!("{APPS_FOLDER}{app}"))
}

fn shortcut_id_with(link: &Path, keep_argument_links: bool) -> Option<String> {
    let (target, arguments) = read_link(link)?;
    let aumid = link_app_id(link);
    let Some(target) = target.filter(|target| Path::new(target).exists()) else {
        return targetless_shortcut_id(aumid, app_exists);
    };
    if let Some(aumid) = aumid.as_deref()
        && let Some(id) = crate::browser_profiles::shortcut_id(link, &target, &arguments, aumid)
    {
        return Some(id);
    }
    // A web app's shortcut opens a launcher (`msedge_proxy.exe`), but the
    // app's windows carry its own identity: pinned by it, they gather under
    // the pin, as on the taskbar.
    if let Some(app) = aumid
        .filter(|app| {
            crate::browser_profiles::web_app_arguments(&arguments) || is_separate_app(app, &target)
        })
        .filter(|app| app_exists(&format!("{APPS_FOLDER}{app}")))
    {
        return Some(format!("{APPS_FOLDER}{app}"));
    }
    let collapse_to_program = is_program(&target) && (!keep_argument_links || arguments.is_empty());
    Some(if collapse_to_program {
        normalize_id(&target)
    } else {
        normalize_id(&link.to_string_lossy())
    })
}

/// `true` when Windows lists `app_id` as an app of its own rather than as a
/// shortcut to `program`, the program that runs it: a web app inside a
/// browser. The browser's own identity (`MSEdge`, `Chrome`) is a shortcut to
/// the browser and stays with it.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn is_separate_app(app_id: &str, program: &str) -> bool {
    // SAFETY: Resolves only the registered app's existing shell item.
    let item = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(
            &HSTRING::from(format!("{APPS_FOLDER}{app_id}")),
            None,
        )
    };
    item.is_ok_and(|item| separate_item(&item, program))
}

fn separate_item(item: &IShellItem2, program: &str) -> bool {
    // SAFETY: Reads an existing shell item without resolving or launching it.
    let target = unsafe {
        item.GetString(&PKEY_Link_TargetParsingPath)
            .ok()
            .and_then(|target| take_string(target))
    };
    if target.is_none_or(|target| normalize_id(&target) != normalize_id(program)) {
        return true;
    }
    // Firefox web apps open firefox.exe itself too, with `-taskbar-tab`
    // (issue #72). Its own shortcut, private browsing's (a separate
    // `private_browsing.exe`) and its tabs keep their usual grouping.
    if crate::browser_profiles::is_gecko(program) {
        // SAFETY: Reads one property of an existing shell item.
        return unsafe {
            item.GetString(&PKEY_Link_Arguments)
                .ok()
                .and_then(|args| take_string(args))
        }
        .is_some_and(|args| crate::browser_profiles::taskbar_tab_arguments(&args));
    }
    // Chrome web apps can use chrome.exe itself, unlike proxy-based launchers.
    // Compare the registered shortcut's app argument as well as its executable.
    // Browser profiles and ordinary tabs must still group with the browser.
    crate::browser_profiles::browser_name(program).is_some()
        && unsafe {
            item.GetString(&PKEY_Link_Arguments)
                .ok()
                .and_then(|args| take_string(args))
        }
        .is_some_and(|args| crate::browser_profiles::web_app_arguments(&args))
}

/// The identity a shortcut gives the app it opens (`AppUserModelID`), when
/// it sets one.
fn link_app_id(link: &Path) -> Option<String> {
    // SAFETY: The shortcut is loaded into an object that lives through the read.
    let value = unsafe {
        let shell_link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        shell_link
            .cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(link.as_os_str()), STGM_READ)
            .ok()?;
        shell_link
            .cast::<IPropertyStore>()
            .ok()?
            .GetValue(&PKEY_AppUserModel_ID)
            .ok()?
    };
    Some(value.to_string()).filter(|app_id| !app_id.is_empty())
}

/// `true` when `link` opens the dock item `id`: the program it targets, or,
/// for a web app pinned by its identity, the app it names.
fn opens(link: &Path, id: &str) -> bool {
    match id.strip_prefix(APPS_FOLDER) {
        Some(app_id) => link_app_id(link).is_some_and(|linked| linked == app_id),
        None => read_link(link)
            .and_then(|(target, _)| target)
            .is_some_and(|target| normalize_id(&target) == id),
    }
}

/// Reads and frees a string the shell allocated.
///
/// # Safety
/// `text` must be null or a string allocated with `CoTaskMemAlloc`.
unsafe fn take_string(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: Guaranteed by the caller.
    unsafe {
        let value = text.to_string().ok();
        CoTaskMemFree(Some(text.0 as *const c_void));
        value.filter(|value| !value.is_empty())
    }
}

/// The shortcut to open `id` with, when one carries more than the program:
/// `wscript.exe "script.vbs"`, a browser profile, a web app. Searched among
/// the shortcuts Muelle keeps and those pinned to the Windows taskbar, only
/// when the app is opened, never on the dock's thread.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn launch_target(id: &str) -> Option<String> {
    if crate::tracker::is_shortcut(id)
        || id.starts_with("shell:")
        || crate::browser_profiles::is_profile(id)
    {
        return None;
    }
    [kept_folder(), taskbar_folder()]
        .into_iter()
        .flatten()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|link| crate::tracker::is_shortcut(&link.to_string_lossy()))
        .find(|link| {
            read_link(link).is_some_and(|(target, arguments)| {
                !arguments.is_empty() && target.is_some_and(|target| normalize_id(&target) == id)
            })
        })
        .map(|link| link.to_string_lossy().into_owned())
}

/// The shortcut that asks `id`, open in the notification area, for its window
/// back. A plain launch makes some apps start a second copy, such as WeChat,
/// whose own shortcuts say with an argument where they are opened from.
///
/// The taskbar's shortcut goes first, then the Start menu's: only if all those
/// of the program agree on the arguments, so none of them (a safe mode, an
/// uninstaller) is opened by mistake.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn reopen_target(id: &str) -> Option<String> {
    let shortcuts = |roots: [Option<PathBuf>; 2], depth: usize| {
        let mut links = Vec::new();
        for root in roots.into_iter().flatten() {
            collect_links_in_dir(&root, depth, &mut Vec::new(), &mut links);
        }
        links
            .into_iter()
            .filter_map(|link| {
                let (target, arguments) = read_link(&link)?;
                (normalize_id(&target?) == id)
                    .then(|| (link.to_string_lossy().into_owned(), arguments))
            })
            .collect::<Vec<_>>()
    };
    agreed_shortcut(shortcuts([taskbar_folder(), None], 0)).or_else(|| {
        agreed_shortcut(shortcuts(
            [user_start_menu_programs(), common_start_menu_programs()],
            1,
        ))
    })
}

/// The first of a program's `(shortcut, arguments)` when all carry the same
/// arguments, and there are any.
fn agreed_shortcut(shortcuts: Vec<(String, String)>) -> Option<String> {
    let (_, arguments) = shortcuts.first()?;
    if arguments.is_empty() || shortcuts.iter().any(|(_, other)| other != arguments) {
        return None;
    }
    shortcuts.into_iter().next().map(|(link, _)| link)
}

/// Any shortcut, kept by Muelle or pinned to the Windows taskbar, that opens
/// the program `id`, with or without arguments. It carries the identity
/// Windows gives the program's jump list (`AppUserModelID`).
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn shortcut_for_program(id: &str) -> Option<String> {
    if crate::tracker::is_shortcut(id)
        || id.starts_with("shell:")
        || crate::browser_profiles::is_profile(id)
    {
        return None;
    }
    [kept_folder(), taskbar_folder()]
        .into_iter()
        .flatten()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|link| crate::tracker::is_shortcut(&link.to_string_lossy()))
        .find(|link| {
            read_link(link)
                .and_then(|(target, _)| target)
                .is_some_and(|target| normalize_id(&target) == id)
        })
        .map(|link| link.to_string_lossy().into_owned())
}

/// The shortcut Muelle keeps for the program `id` (see [`keep_shortcut`]),
/// which gives its pin its name and icon. Only Muelle's own folder, which
/// is usually empty: cheap enough for every icon lookup. A web app pinned by
/// its identity also takes its shortcut on the taskbar, which holds the name
/// and icon the user gave it.
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn kept_shortcut_for(id: &str) -> Option<String> {
    if crate::tracker::is_shortcut(id) || crate::browser_profiles::is_profile(id) {
        return None;
    }
    let folders = if id.starts_with(APPS_FOLDER) {
        [kept_folder(), taskbar_folder()]
    } else if id.starts_with("shell:") {
        return None;
    } else {
        [kept_folder(), None]
    };
    folders
        .into_iter()
        .flatten()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|link| crate::tracker::is_shortcut(&link.to_string_lossy()))
        .find(|link| opens(link, id))
        .map(|link| link.to_string_lossy().into_owned())
}

/// The folder where Muelle keeps its own copy of shortcuts pinned from
/// elsewhere (the desktop, Downloads), as the taskbar keeps `User Pinned`:
/// the pin keeps working if the original is moved or deleted.
fn kept_folder() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("APPDATA")?).join("Muelle\\Pins"))
}

/// Subfolder of [`kept_folder`] for standalone `.lnk` pins (scripts, documents,
/// and shortcuts that launch a program with custom arguments). Kept separate
/// from top-level `Pins` so program-level lookups (`launch_target`,
/// `kept_shortcut_for`, `forget_shortcut`) never hijack or delete them.
fn kept_shortcuts_folder() -> Option<PathBuf> {
    Some(kept_folder()?.join("Shortcuts"))
}

fn taskbar_folder() -> Option<PathBuf> {
    Some(
        PathBuf::from(env::var_os("APPDATA")?)
            .join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar"),
    )
}

fn user_start_menu_programs() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("APPDATA")?).join("Microsoft\\Windows\\Start Menu\\Programs"))
}

fn common_start_menu_programs() -> Option<PathBuf> {
    Some(
        PathBuf::from(env::var_os("PROGRAMDATA")?).join("Microsoft\\Windows\\Start Menu\\Programs"),
    )
}

#[derive(Clone, Debug)]
struct ShortcutLinkEntry {
    path: PathBuf,
    mtime: Option<SystemTime>,
    custom_icon: Option<(String, i32)>,
}

#[derive(Default)]
struct ShortcutIconIndex {
    initialized: bool,
    dir_stamps: Vec<(PathBuf, Option<SystemTime>)>,
    /// Normalized executable path -> plain (no-argument) shortcuts targeting it,
    /// ordered by priority (Muelle pins > Taskbar pins > user Start Menu > common Start Menu).
    by_target: HashMap<String, Vec<ShortcutLinkEntry>>,
}

static SHORTCUT_ICON_INDEX: OnceLock<Mutex<ShortcutIconIndex>> = OnceLock::new();

fn dir_mtime(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}

fn collect_links_in_dir(
    dir: &Path,
    depth: usize,
    dirs: &mut Vec<PathBuf>,
    links: &mut Vec<PathBuf>,
) {
    dirs.push(dir.to_path_buf());
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut subdirs = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if depth > 0 {
                subdirs.push(path);
            }
        } else if crate::tracker::is_shortcut(&path.to_string_lossy()) {
            links.push(path);
        }
    }
    subdirs.sort();
    for subdir in subdirs {
        collect_links_in_dir(&subdir, depth - 1, dirs, links);
    }
}

impl ShortcutIconIndex {
    fn dirs_changed(&self) -> bool {
        if !self.initialized {
            return true;
        }
        self.dir_stamps
            .iter()
            .any(|(dir, stamp)| dir_mtime(dir) != *stamp)
    }

    fn rebuild(&mut self) {
        let roots: [(Option<PathBuf>, usize); 4] = [
            (kept_folder(), 0),
            (taskbar_folder(), 0),
            (user_start_menu_programs(), 1),
            (common_start_menu_programs(), 1),
        ];
        let mut dirs = Vec::new();
        let mut links = Vec::new();
        for (root, depth) in roots {
            if let Some(root) = root {
                collect_links_in_dir(&root, depth, &mut dirs, &mut links);
            }
        }
        self.dir_stamps = dirs
            .into_iter()
            .map(|dir| {
                let mtime = dir_mtime(&dir);
                (dir, mtime)
            })
            .collect();
        self.by_target.clear();
        for link in links {
            let Some(info) = read_link_with_icon(&link) else {
                continue;
            };
            let Some(target) = info.target else {
                continue;
            };
            if !info.arguments.is_empty() || !is_program(&target) {
                continue;
            }
            let normalized = normalize_id(&target);
            let custom_icon = info.icon.and_then(|(path, index)| {
                custom_icon_from_location(&target, &info.arguments, &path, index, |p| p.is_file())
            });
            let mtime = dir_mtime(&link);
            self.by_target
                .entry(normalized)
                .or_default()
                .push(ShortcutLinkEntry {
                    path: link,
                    mtime,
                    custom_icon,
                });
        }
        self.initialized = true;
    }

    fn lookup(&mut self, normalized_exe: &str) -> Option<(String, i32)> {
        if self.dirs_changed() {
            self.rebuild();
        }
        let entries = self.by_target.get_mut(normalized_exe)?;
        for entry in entries.iter_mut() {
            let current_mtime = dir_mtime(&entry.path);
            if current_mtime != entry.mtime {
                entry.mtime = current_mtime;
                entry.custom_icon = read_link_with_icon(&entry.path).and_then(|info| {
                    let target = info.target?;
                    if normalize_id(&target) != normalized_exe {
                        return None;
                    }
                    let (path, index) = info.icon?;
                    custom_icon_from_location(&target, &info.arguments, &path, index, |p| {
                        p.is_file()
                    })
                });
            }
            if let Some(custom) = &entry.custom_icon {
                return Some(custom.clone());
            }
        }
        None
    }
}

/// Custom icon location (`(file, index)`) configured on a plain Start Menu,
/// Taskbar, or Muelle-kept shortcut for desktop program `id` (e.g. Firefox's
/// built-in "Browser icon" switcher or a user-customized `.lnk` icon, issue #253).
///
/// Returns `None` when no shortcut sets a custom icon (leaving the executable's
/// own index-0 icon), and ignores shortcuts with launch arguments (such as
/// private browsing, profiles, or web apps).
///
/// Requires COM to be initialized on the calling thread.
#[must_use]
pub fn program_custom_icon(id: &str) -> Option<(String, i32)> {
    if !is_program(id) || id.starts_with("shell:") || crate::browser_profiles::is_profile(id) {
        return None;
    }
    let normalized = normalize_id(id);
    let mut index = SHORTCUT_ICON_INDEX
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    index.lookup(&normalized)
}

fn expand_env_vars(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        if !name.is_empty()
            && let Ok(value) = env::var(name)
        {
            out.push_str(&value);
        } else {
            out.push('%');
            out.push_str(name);
            out.push('%');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn custom_icon_from_location(
    target_exe: &str,
    arguments: &str,
    icon_path: &str,
    icon_index: i32,
    exists: impl Fn(&Path) -> bool,
) -> Option<(String, i32)> {
    if !arguments.trim().is_empty() {
        return None;
    }
    let raw = icon_path.trim();
    if raw.is_empty() {
        return None;
    }
    let expanded = expand_env_vars(raw);
    let same_exe = expanded
        .replace('/', "\\")
        .eq_ignore_ascii_case(&target_exe.replace('/', "\\"));
    if same_exe && icon_index == 0 {
        return None;
    }
    exists(Path::new(&expanded)).then_some((expanded, icon_index))
}

/// Pins the shortcut `link`, dropped on the dock, and returns the pin id
/// ([`dropped_shortcut_id`]). When the shortcut is needed to open it (it is
/// the pin itself, including program shortcuts with custom arguments, or a web
/// app shortcut), Muelle keeps a copy so the pin keeps working if the original
/// is moved or deleted.
#[must_use]
pub fn keep_shortcut(link: &Path) -> Option<String> {
    let folder = kept_folder()?;
    let shortcuts_folder = kept_shortcuts_folder()?;
    keep_shortcut_in(
        link,
        &folder,
        &shortcuts_folder,
        taskbar_folder().as_deref(),
    )
}

fn keep_shortcut_in(
    link: &Path,
    folder: &Path,
    shortcuts_folder: &Path,
    taskbar: Option<&Path>,
) -> Option<String> {
    let id = dropped_shortcut_id(link)?;
    if crate::browser_profiles::is_profile(&id) {
        return Some(id);
    }
    let (_, arguments) = read_link(link)?;
    let is_link = crate::tracker::is_shortcut(&id);
    if !is_link && arguments.is_empty() {
        return Some(id);
    }
    let parent = link.parent()?;
    if [Some(folder), Some(shortcuts_folder), taskbar]
        .into_iter()
        .flatten()
        .any(|managed| same_path(parent, managed))
    {
        return Some(id);
    }
    let contents = fs::read(link).ok()?;
    let destination = if is_link { shortcuts_folder } else { folder };
    fs::create_dir_all(destination).ok()?;
    if !is_link {
        forget_shortcut_in(&id, folder, shortcuts_folder);
    }
    let stem = link.file_stem()?.to_string_lossy().into_owned();
    for attempt in 1..100 {
        let name = if attempt == 1 {
            format!("{stem}.lnk")
        } else {
            format!("{stem} ({attempt}).lnk")
        };
        let kept = destination.join(name);
        match fs::read(&kept) {
            Ok(existing) if existing == contents => {}
            Ok(_) => continue,
            Err(_) => fs::write(&kept, &contents).ok()?,
        }
        return Some(if is_link {
            normalize_id(&kept.to_string_lossy())
        } else {
            id
        });
    }
    None
}

/// Deletes what Muelle kept to open `id` once it is no longer pinned: the
/// kept shortcut itself, or the kept shortcuts that open that program. The
/// taskbar's and the user's own shortcuts are never touched.
///
/// Requires COM to be initialized on the calling thread.
pub fn forget_shortcut(id: &str) {
    let (Some(folder), Some(shortcuts_folder)) = (kept_folder(), kept_shortcuts_folder()) else {
        return;
    };
    forget_shortcut_in(id, &folder, &shortcuts_folder);
}

fn forget_shortcut_in(id: &str, folder: &Path, shortcuts_folder: &Path) {
    if crate::tracker::is_shortcut(id) {
        let path = Path::new(id);
        if path
            .parent()
            .is_some_and(|parent| same_path(parent, folder) || same_path(parent, shortcuts_folder))
        {
            let _ = fs::remove_file(path);
        }
        return;
    }
    for link in fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| crate::tracker::is_shortcut(&path.to_string_lossy()))
    {
        if opens(&link, id) {
            let _ = fs::remove_file(link);
        }
    }
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

struct ShortcutInfo {
    target: Option<String>,
    arguments: String,
    icon: Option<(String, i32)>,
}

/// The program a shortcut opens (`None` when it points at no file, such as
/// a Control Panel item) and its arguments.
fn read_link(link: &Path) -> Option<(Option<String>, String)> {
    let info = read_link_with_icon(link)?;
    Some((info.target, info.arguments))
}

/// Like [`read_link`], also returning the shortcut's explicit icon location
/// (`IShellLinkW::GetIconLocation`) when non-empty.
fn read_link_with_icon(link: &Path) -> Option<ShortcutInfo> {
    // SAFETY: COM calls use buffers and strings that remain alive for the duration of each call.
    unsafe {
        let shell_link: IShellLinkW =
            CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        shell_link
            .cast::<IPersistFile>()
            .ok()?
            .Load(&HSTRING::from(link.as_os_str()), STGM_READ)
            .ok()?;
        let text = |buffer: &[u16]| {
            let len = buffer.iter().position(|&unit| unit == 0).unwrap_or(0);
            String::from_utf16_lossy(&buffer[..len])
        };
        let mut path = [0u16; 1024];
        let target = shell_link
            .GetPath(&mut path, std::ptr::null_mut(), 0)
            .ok()
            .map(|()| text(&path))
            .filter(|target| !target.is_empty());
        // Up to 32 767 characters, the longest command line Windows takes.
        let mut arguments = vec![0u16; 32_768];
        let arguments = shell_link
            .GetArguments(&mut arguments)
            .map_or_else(|_| String::new(), |()| text(&arguments));
        let mut icon_buf = [0u16; 1024];
        let mut icon_index = 0i32;
        let icon = shell_link
            .GetIconLocation(&mut icon_buf, &mut icon_index)
            .ok()
            .map(|()| text(&icon_buf))
            .filter(|icon_path| !icon_path.trim().is_empty())
            .map(|icon_path| (icon_path, icon_index));
        Some(ShortcutInfo {
            target,
            arguments: arguments.trim().to_owned(),
            icon,
        })
    }
}

#[cfg(test)]
#[path = "pins/web_app_tests.rs"]
mod web_app_tests;

#[cfg(test)]
#[path = "pins/firefox_web_app_tests.rs"]
mod firefox_web_app_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_asked_for_its_window_only_through_shortcuts_that_agree() {
        let links = |all: &[(&str, &str)]| {
            agreed_shortcut(
                all.iter()
                    .map(|&(link, arguments)| (link.to_owned(), arguments.to_owned()))
                    .collect(),
            )
        };
        assert_eq!(links(&[]), None);
        // Nothing to add to a plain launch.
        assert_eq!(links(&[("a.lnk", "")]), None);
        assert_eq!(
            links(&[("a.lnk", "--scene=1"), ("b.lnk", "--scene=1")]).as_deref(),
            Some("a.lnk")
        );
        assert_eq!(
            links(&[("a.lnk", "--scene=1"), ("b.lnk", "/uninstall")]),
            None
        );
        assert_eq!(links(&[("a.lnk", "--safe"), ("b.lnk", "")]), None);
    }

    #[test]
    fn package_family_is_read_only_from_store_app_ids() {
        assert_eq!(
            package_family(r"shell:AppsFolder\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"),
            Some("Microsoft.WindowsNotepad_8wekyb3d8bbwe")
        );
        assert_eq!(
            package_family(
                r"shell:AppsFolder\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel"
            ),
            Some("windows.immersivecontrolpanel_cw5n1h2txyewy")
        );
        // Desktop programs listed in the apps folder have no package.
        assert_eq!(package_family(r"shell:AppsFolder\Chrome"), None);
        assert_eq!(
            package_family(r"shell:AppsFolder\{6D809377-6AF0-444B-8957-A3773F02200E}\app.exe"),
            None
        );
        assert_eq!(package_family(r"shell:AppsFolder\Some_App!Main"), None);
        assert_eq!(package_family(r"shell:AppsFolder\_8wekyb3d8bbwe!App"), None);
        assert_eq!(package_family(r"c:\windows\notepad.exe"), None);
    }

    #[test]
    fn an_unknown_package_family_is_left_to_the_shell() {
        // Never "missing" from the package list alone: the shell decides.
        assert!(!package_installed("Muelle.NoSuchPackage_0000000000000"));
    }

    fn utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_le_bytes).collect()
    }

    #[test]
    fn favorites_should_give_store_apps_and_shortcuts_in_taskbar_order() {
        // Shaped like the real blob: binary noise around UTF-16 names, one of
        // them at an odd offset.
        let mut blob = vec![0x14, 0x00, 0x1f, 0x80];
        blob.extend(utf16("File Explorer.lnk"));
        blob.extend([0x00, 0x00, 0x07]);
        blob.extend(utf16(
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
        ));
        blob.extend([0x00, 0x00, 0x49]);
        blob.extend(utf16("Brave.lnk"));

        let explorer = find_utf16(&blob, "file explorer.lnk");
        let brave = find_utf16(&blob, "Brave.lnk");
        let store = app_user_model_ids(&blob);
        assert_eq!(store.len(), 1);
        assert_eq!(
            store[0].1,
            "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"
        );
        assert!(explorer < Some(store[0].0) && Some(store[0].0) < brave);
    }

    #[test]
    fn app_user_model_id_should_need_a_publisher_id_and_an_app() {
        assert!(is_app_user_model_id(
            "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"
        ));
        assert!(!is_app_user_model_id("Microsoft.Windows.Explorer"));
        assert!(!is_app_user_model_id(
            "Microsoft.ZuneMusic_11.2312.8.0_x64__8wekyb3d8bbwe"
        ));
        assert!(!is_app_user_model_id("Name_8wekyb3d8bbwe!"));
    }

    #[test]
    fn targetless_shortcut_id_should_exclude_file_explorer() {
        assert_eq!(
            targetless_shortcut_id(Some(EXPLORER_APP_ID.to_owned()), |_| true),
            None
        );
        assert_eq!(
            targetless_shortcut_id(Some("microsoft.windows.explorer".to_owned()), |_| true),
            None
        );
        assert_eq!(targetless_shortcut_id(None, |_| true), None);
        assert_eq!(
            targetless_shortcut_id(
                Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_owned()),
                |_| true
            ),
            Some("shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_owned())
        );
        assert_eq!(
            targetless_shortcut_id(
                Some("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App".to_owned()),
                |_| false
            ),
            None
        );
    }

    #[test]
    fn custom_shortcut_icon_accepts_custom_files_and_alternate_exe_indices_only() {
        let exe = r"C:\Program Files\Mozilla Firefox\firefox.exe";
        let always_exists = |_: &Path| true;

        // Default index 0 of the same executable is NOT a custom icon.
        assert_eq!(
            custom_icon_from_location(exe, "", exe, 0, always_exists),
            None
        );
        assert_eq!(
            custom_icon_from_location(exe, "", "", 0, always_exists),
            None
        );

        // Alternate resource index in firefox.exe (e.g. Firefox Browser Icon switcher) IS custom.
        assert_eq!(
            custom_icon_from_location(exe, "", exe, 3, always_exists),
            Some((exe.to_owned(), 3))
        );
        // Separate .ico file IS custom.
        let ico = r"C:\Users\demo\AppData\Roaming\Mozilla\Firefox\retro.ico";
        assert_eq!(
            custom_icon_from_location(exe, "", ico, 0, always_exists),
            Some((ico.to_owned(), 0))
        );
        // Shortcuts with arguments (private browsing, web apps, profiles) must NOT override the main icon.
        assert_eq!(
            custom_icon_from_location(exe, "-private-window", ico, 0, always_exists),
            None
        );
        assert_eq!(
            custom_icon_from_location(exe, "-taskbar-tab abc", ico, 0, always_exists),
            None
        );
        // Missing icon file is ignored cleanly.
        assert_eq!(custom_icon_from_location(exe, "", ico, 0, |_| false), None);
    }

    #[test]
    fn dropped_shortcuts_with_different_arguments_keep_distinct_pins_and_icons()
    -> Result<(), Box<dyn std::error::Error>> {
        use std::time::UNIX_EPOCH;
        use windows::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize,
        };

        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                // SAFETY: Balances successful initialization on this test thread.
                unsafe { CoUninitialize() };
            }
        }
        struct Folder(PathBuf);
        impl Drop for Folder {
            fn drop(&mut self) {
                let _ = fs::remove_dir_all(&self.0);
            }
        }

        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        }
        let _apartment = Apartment;
        let unique = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let root =
            env::temp_dir().join(format!("muelle-multi-lnk-{}-{unique}", std::process::id()));
        let desktop = root.join("desktop");
        let extra = root.join("extra");
        let pins_dir = root.join("pins");
        let shortcuts_dir = pins_dir.join("Shortcuts");
        fs::create_dir_all(&desktop)?;
        fs::create_dir_all(&extra)?;
        let _cleanup = Folder(root);

        let exe = desktop.join("editor.exe");
        fs::write(&exe, [])?;
        let make_link = |path: &Path, args: &str, icon_index: i32| -> windows::core::Result<()> {
            unsafe {
                let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
                link.SetPath(&HSTRING::from(exe.as_os_str()))?;
                if !args.is_empty() {
                    link.SetArguments(&HSTRING::from(args))?;
                }
                link.SetIconLocation(&HSTRING::from(exe.as_os_str()), icon_index)?;
                link.cast::<IPersistFile>()?
                    .Save(&HSTRING::from(path.as_os_str()), true)?;
            }
            Ok(())
        };

        let plain = desktop.join("Editor.lnk");
        let one = desktop.join("Note1.lnk");
        let two = desktop.join("Note2.lnk");
        let same_stem_diff_args = extra.join("Note1.lnk");
        make_link(&plain, "", 0)?;
        make_link(&one, "text1.txt", 1)?;
        make_link(&two, "text2.txt", 2)?;
        make_link(&same_stem_diff_args, "text3.txt", 3)?;

        // Plain shortcut without arguments still collapses to the program id.
        let plain_id =
            keep_shortcut_in(&plain, &pins_dir, &shortcuts_dir, None).ok_or("plain shortcut id")?;
        assert!(plain_id.ends_with("editor.exe"));
        assert!(!crate::tracker::is_shortcut(&plain_id));

        // Taskbar shortcut_id keeps existing single-program grouping behavior.
        let taskbar_id = shortcut_id(&one).ok_or("taskbar shortcut id")?;
        assert_eq!(taskbar_id, plain_id);

        // Dropped shortcuts with arguments keep distinct managed `.lnk` pin ids.
        let id1 = keep_shortcut_in(&one, &pins_dir, &shortcuts_dir, None).ok_or("pin 1")?;
        let id2 = keep_shortcut_in(&two, &pins_dir, &shortcuts_dir, None).ok_or("pin 2")?;
        let id3 = keep_shortcut_in(&same_stem_diff_args, &pins_dir, &shortcuts_dir, None)
            .ok_or("pin 3")?;
        assert!(crate::tracker::is_shortcut(&id1));
        assert!(crate::tracker::is_shortcut(&id2));
        assert!(crate::tracker::is_shortcut(&id3));
        assert_ne!(id1, id2);
        assert_ne!(id1, id3);
        assert_ne!(id2, id3);

        // Re-dropping the exact same shortcut reuses its kept copy without duplicating.
        assert_eq!(
            keep_shortcut_in(&one, &pins_dir, &shortcuts_dir, None).as_deref(),
            Some(id1.as_str())
        );

        // Each kept shortcut preserves its own arguments and icon index.
        let info1 = read_link_with_icon(Path::new(&id1)).ok_or("read kept 1")?;
        let info2 = read_link_with_icon(Path::new(&id2)).ok_or("read kept 2")?;
        let info3 = read_link_with_icon(Path::new(&id3)).ok_or("read kept 3")?;
        assert_eq!(info1.arguments, "text1.txt");
        assert_eq!(info2.arguments, "text2.txt");
        assert_eq!(info3.arguments, "text3.txt");
        assert_eq!(info1.icon.map(|(_, idx)| idx), Some(1));
        assert_eq!(info2.icon.map(|(_, idx)| idx), Some(2));
        assert_eq!(info3.icon.map(|(_, idx)| idx), Some(3));

        // Forgetting the plain program must NOT delete standalone shortcut pins.
        forget_shortcut_in(&plain_id, &pins_dir, &shortcuts_dir);
        assert!(Path::new(&id1).exists());
        assert!(Path::new(&id2).exists());
        assert!(Path::new(&id3).exists());

        // Forgetting one shortcut removes only that shortcut's kept copy.
        forget_shortcut_in(&id2, &pins_dir, &shortcuts_dir);
        assert!(Path::new(&id1).exists());
        assert!(!Path::new(&id2).exists());
        assert!(Path::new(&id3).exists());
        Ok(())
    }
}
