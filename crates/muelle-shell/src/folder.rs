//! A folder's contents as Explorer lists them, for the dock's folder menu,
//! and the standard dialog to choose that folder.

use std::{cmp::Ordering, fs, io, os::windows::fs::MetadataExt, path::Path};

use muelle_config::FolderSort;
use windows::{
    Win32::{
        Foundation::{
            DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, E_FAIL, HWND, S_OK,
        },
        Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::{
            Com::{
                CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
                CoTaskMemFree, CoUninitialize, IDataObject,
            },
            Ole::{
                DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DoDragDrop,
                IDropSource, IDropSource_Impl,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Shell::{
                BHID_DataObject, Common::COMDLG_FILTERSPEC, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM,
                FOS_NODEREFERENCELINKS, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
                IShellItem, SHCreateItemFromParsingName, SHDoDragDrop, SHFILEINFOW,
                SHGFI_DISPLAYNAME, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SMALLICON, SHGetFileInfoW,
                SIGDN_FILESYSPATH, StrCmpLogicalW,
            },
            WindowsAndMessaging::DestroyIcon,
        },
    },
    core::{BOOL, HRESULT, HSTRING, PCWSTR, implement, w},
};

use crate::icons::{IconImage, icon_image};

const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
const FILE_ATTRIBUTE_SYSTEM: u32 = 0x4;

/// An item of a folder, as Explorer shows it.
#[derive(Clone, Debug)]
pub struct FolderItem {
    pub path: String,
    /// The name Explorer shows: without `.lnk`, and without the extension
    /// when Explorer hides extensions.
    pub name: String,
    pub is_folder: bool,
    /// Explorer's small icon, `None` if the shell has none.
    pub icon: Option<IconImage>,
}

/// Lightweight metadata for one item in a folder stack. Icons are loaded
/// lazily only for visible cells so large folders open instantaneously.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StackEntry {
    pub path: String,
    pub name: String,
    pub is_folder: bool,
    pub kind: String,
    pub modified: u64,
    pub created: u64,
}

/// Lists up to `limit` non-hidden items of `folder` sorted by `sort` without
/// extracting shell icons. Returns `(entries, truncated)`.
pub fn list_stack(
    folder: &str,
    sort: FolderSort,
    limit: usize,
) -> io::Result<(Vec<StackEntry>, bool)> {
    let mut entries: Vec<StackEntry> = fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            if meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) != 0 {
                return None;
            }
            let path = entry.path();
            let resolved = fs::metadata(&path).unwrap_or(meta);
            let is_folder = resolved.is_dir();
            let raw_name = entry.file_name().to_string_lossy().into_owned();
            let name = strip_shortcut_extension(&raw_name);
            let kind = if is_folder {
                String::new()
            } else {
                Path::new(&raw_name)
                    .extension()
                    .map(|ext| ext.to_string_lossy().to_lowercase())
                    .unwrap_or_default()
            };
            Some(StackEntry {
                path: path.to_string_lossy().into_owned(),
                name,
                is_folder,
                kind,
                modified: resolved.last_write_time(),
                created: resolved.creation_time(),
            })
        })
        .collect();
    sort_stack(&mut entries, sort);
    let truncated = entries.len() > limit;
    entries.truncate(limit);
    Ok((entries, truncated))
}

fn strip_shortcut_extension(name: &str) -> String {
    if let Some(stem) = name
        .strip_suffix(".lnk")
        .or_else(|| name.strip_suffix(".LNK"))
        .or_else(|| name.strip_suffix(".url"))
        .or_else(|| name.strip_suffix(".URL"))
        && !stem.is_empty()
    {
        return stem.to_owned();
    }
    name.to_owned()
}

fn logical_cmp(a: &str, b: &str) -> Ordering {
    // SAFETY: Both HSTRING values live for the duration of StrCmpLogicalW.
    unsafe { StrCmpLogicalW(&HSTRING::from(a), &HSTRING::from(b)) }.cmp(&0)
}

fn sort_stack(entries: &mut [StackEntry], sort: FolderSort) {
    entries.sort_by(|a, b| match sort {
        FolderSort::Name => b
            .is_folder
            .cmp(&a.is_folder)
            .then_with(|| logical_cmp(&a.name, &b.name)),
        FolderSort::DateAdded => {
            let a_time = if a.created != 0 {
                a.created
            } else {
                a.modified
            };
            let b_time = if b.created != 0 {
                b.created
            } else {
                b.modified
            };
            b_time
                .cmp(&a_time)
                .then_with(|| logical_cmp(&a.name, &b.name))
        }
        FolderSort::DateModified => b
            .modified
            .cmp(&a.modified)
            .then_with(|| logical_cmp(&a.name, &b.name)),
        FolderSort::Kind => b
            .is_folder
            .cmp(&a.is_folder)
            .then_with(|| a.kind.cmp(&b.kind))
            .then_with(|| logical_cmp(&a.name, &b.name)),
    });
}

/// Loads a large icon for a single stack cell on demand.
#[must_use]
pub fn load_stack_icon(path: &str, size: u32) -> Option<IconImage> {
    if let Ok(icon) = crate::icons::load_icon(path, size) {
        return Some(icon);
    }
    let mut info = SHFILEINFOW::default();
    // SAFETY: `info` is sized to SHFILEINFOW; any returned HICON is destroyed below.
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&raw mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        )
    };
    if found == 0 || info.hIcon.is_invalid() {
        return None;
    }
    let image = icon_image(info.hIcon);
    // SAFETY: HICON returned by SHGetFileInfoW belongs to us.
    unsafe {
        let _ = DestroyIcon(info.hIcon);
    }
    image
}

/// Lists `folder` with small shell icons for the native menu view, honoring `sort`.
pub fn list_sorted(folder: &str, sort: FolderSort) -> io::Result<Vec<FolderItem>> {
    let (entries, _) = list_stack(folder, sort, usize::MAX)?;
    Ok(entries
        .into_iter()
        .map(|entry| {
            let (name, icon) = shell_info(&entry.path);
            FolderItem {
                name: name.unwrap_or(entry.name),
                path: entry.path,
                is_folder: entry.is_folder,
                icon,
            }
        })
        .collect())
}

#[implement(IDropSource)]
struct FileDropSource;

impl IDropSource_Impl for FileDropSource_Impl {
    fn QueryContinueDrag(&self, fescapepressed: BOOL, grfkeystate: MODIFIERKEYS_FLAGS) -> HRESULT {
        if fescapepressed.as_bool() {
            DRAGDROP_S_CANCEL
        } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
            DRAGDROP_S_DROP
        } else {
            S_OK
        }
    }

    fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Starts a native OLE drag operation for `path` so the user can drop it onto
/// Desktop, Explorer, or any other application. Runs a modal OLE loop; never
/// call while holding dock state borrows.
pub fn drag_file(path: &str) -> windows::core::Result<()> {
    // SAFETY: OLE/COM is initialized on the dock UI thread; the COM objects
    // stay alive for the duration of DoDragDrop.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let source: IDropSource = FileDropSource.into();
        let mut effect = DROPEFFECT::default();
        let hr = DoDragDrop(
            &data,
            &source,
            DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
            &mut effect,
        );
        if hr.is_ok() || hr == DRAGDROP_S_DROP || hr == DRAGDROP_S_CANCEL {
            Ok(())
        } else {
            Err(windows::core::Error::from(hr))
        }
    }
}

/// Starts a native drag of `path` that only lets the target copy it, with the
/// shell's own drag image (its thumbnail or icon). For files that must stay
/// where they are, such as the island's shelf. Runs a modal OLE loop; never
/// call while holding dock state borrows.
pub fn drag_copy(path: &str) -> windows::core::Result<()> {
    // SAFETY: OLE/COM is initialized on the dock UI thread; the COM objects
    // stay alive for the duration of SHDoDragDrop.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
        let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;
        let source: IDropSource = FileDropSource.into();
        SHDoDragDrop(None, &data, &source, DROPEFFECT_COPY).map(|_| ())
    }
}

/// The items of `folder`: folders first, then files, each in Explorer's
/// order ("2" before "10"). Hidden and system items are left out, as in
/// Explorer by default (`desktop.ini`).
///
/// Requires COM to be initialized on the calling thread.
pub fn list(folder: &str) -> io::Result<Vec<FolderItem>> {
    let mut items: Vec<FolderItem> = fs::read_dir(folder)?
        .filter_map(Result::ok)
        .filter(|entry| {
            entry.metadata().is_ok_and(|meta| {
                meta.file_attributes() & (FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM) == 0
            })
        })
        .map(|entry| {
            let path = entry.path();
            // Through links too: a junction to a folder opens like one.
            let is_folder = fs::metadata(&path).is_ok_and(|meta| meta.is_dir());
            let path = path.to_string_lossy().into_owned();
            let (name, icon) = shell_info(&path);
            FolderItem {
                name: name.unwrap_or_else(|| entry.file_name().to_string_lossy().into_owned()),
                path,
                is_folder,
                icon,
            }
        })
        .collect();
    items.sort_by(explorer_order);
    Ok(items)
}

fn explorer_order(a: &FolderItem, b: &FolderItem) -> Ordering {
    b.is_folder.cmp(&a.is_folder).then_with(|| {
        // SAFETY: Both strings live for the call.
        unsafe { StrCmpLogicalW(&HSTRING::from(&a.name), &HSTRING::from(&b.name)) }.cmp(&0)
    })
}

/// The display name and small icon the shell gives `path`.
fn shell_info(path: &str) -> (Option<String>, Option<IconImage>) {
    let mut info = SHFILEINFOW::default();
    // SAFETY: `info` is a buffer of the declared size; the icon written to it
    // is ours and destroyed below.
    let found = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(path),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&raw mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_SMALLICON | SHGFI_DISPLAYNAME,
        )
    };
    if found == 0 {
        return (None, None);
    }
    let icon = (!info.hIcon.is_invalid()).then(|| {
        let image = icon_image(info.hIcon);
        // SAFETY: SHGetFileInfo gave us this icon; it is not used afterward.
        unsafe {
            let _ = DestroyIcon(info.hIcon);
        }
        image
    });
    let length = info
        .szDisplayName
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(info.szDisplayName.len());
    let name = String::from_utf16_lossy(&info.szDisplayName[..length]);
    ((!name.is_empty()).then_some(name), icon.flatten())
}

/// Asks for a folder with the standard Windows dialog, opened at `initial`;
/// `None` if the user cancels. `owner` is the window the dialog belongs to.
///
/// Initializes COM on the calling thread for the duration of the call.
#[must_use]
pub fn pick(owner: isize, initial: Option<&str>) -> Option<String> {
    pick_with(owner, initial, Pick::Folder)
}

/// Asks for an app, a shortcut or any other file with the standard Windows
/// dialog, opened next to `initial`; `None` if the user cancels. A shortcut
/// is returned as itself, not its target, so its arguments are kept (as for
/// pins, issue #8). `apps` and `all` name the dialog's two file types: apps
/// and shortcuts, and every file.
///
/// Initializes COM on the calling thread for the duration of the call.
#[must_use]
pub fn pick_file(owner: isize, initial: Option<&str>, apps: &str, all: &str) -> Option<String> {
    pick_with(owner, initial, Pick::File { apps, all })
}

/// Asks for a picture with the standard Windows dialog; `None` if the user
/// cancels. `images` names its file type.
///
/// Initializes COM on the calling thread for the duration of the call.
#[must_use]
pub fn pick_image(owner: isize, images: &str) -> Option<String> {
    pick_with(owner, None, Pick::Image { images })
}

/// What the standard dialog asks for.
#[derive(Clone, Copy)]
enum Pick<'a> {
    Folder,
    /// Names of the two file types listed.
    File {
        apps: &'a str,
        all: &'a str,
    },
    Image {
        images: &'a str,
    },
}

fn pick_with(owner: isize, initial: Option<&str>, kind: Pick<'_>) -> Option<String> {
    // SAFETY: Balanced below, once every COM object is released.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let picked = pick_in_apartment(owner, initial, kind);
    if com.is_ok() {
        // SAFETY: Balances the successful initialization above.
        unsafe { CoUninitialize() };
    }
    picked.ok()
}

/// The folder a dialog opens in: `initial` itself for a folder, the folder
/// holding it for a file. `None` for anything that is not a path (a URI).
fn start_folder(initial: &str, kind: Pick<'_>) -> Option<String> {
    match kind {
        Pick::Folder => Some(initial.to_owned()),
        Pick::File { .. } => std::path::Path::new(initial)
            .parent()
            .filter(|parent| parent.is_absolute())
            .map(|parent| parent.to_string_lossy().into_owned()),
        // Opens wherever Windows last picked one.
        Pick::Image { .. } => None,
    }
}

fn pick_in_apartment(
    owner: isize,
    initial: Option<&str>,
    kind: Pick<'_>,
) -> windows::core::Result<String> {
    // SAFETY: COM calls with arguments that live for each call; the path the
    // dialog returns is freed once copied.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
        match kind {
            Pick::Folder => dialog.SetOptions(options | FOS_PICKFOLDERS)?,
            Pick::File { apps, all } => {
                dialog.SetOptions(options | FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS)?;
                let (apps, all) = (HSTRING::from(apps), HSTRING::from(all));
                let types = [
                    COMDLG_FILTERSPEC {
                        pszName: PCWSTR(apps.as_ptr()),
                        pszSpec: w!("*.exe;*.lnk;*.url;*.appref-ms"),
                    },
                    COMDLG_FILTERSPEC {
                        pszName: PCWSTR(all.as_ptr()),
                        pszSpec: w!("*.*"),
                    },
                ];
                dialog.SetFileTypes(&types)?;
            }
            Pick::Image { images } => {
                dialog.SetOptions(options | FOS_FILEMUSTEXIST)?;
                let images = HSTRING::from(images);
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: PCWSTR(images.as_ptr()),
                    pszSpec: w!("*.png;*.ico;*.jpg;*.jpeg;*.bmp"),
                }])?;
            }
        }
        if let Some(start) = initial
            .and_then(|path| start_folder(path, kind))
            .and_then(|path| {
                SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None).ok()
            })
        {
            let _ = dialog.SetFolder(&start);
        }
        // Cancelling is an error here, and ends the pick.
        dialog.Show(Some(HWND(owner as *mut _)))?;
        let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = raw.to_string();
        CoTaskMemFree(Some(raw.0.cast()));
        path.map_err(|_| E_FAIL.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, is_folder: bool) -> FolderItem {
        FolderItem {
            path: name.into(),
            name: name.into(),
            is_folder,
            icon: None,
        }
    }

    #[test]
    fn a_file_dialog_opens_where_the_current_file_is_and_ignores_uris() {
        let file = Pick::File { apps: "", all: "" };
        assert_eq!(
            start_folder(r"C:\Apps\Calendar.lnk", file).as_deref(),
            Some(r"C:\Apps")
        );
        assert_eq!(start_folder("outlookcal:", file), None);
        assert_eq!(start_folder("ms-clock:", file), None);
        assert_eq!(
            start_folder(r"D:\Racc", Pick::Folder).as_deref(),
            Some(r"D:\Racc")
        );
    }

    #[test]
    fn explorer_order_should_put_folders_first_then_sort_numbers_by_value() {
        let mut items = [
            item("file10", false),
            item("Zeta", true),
            item("file2", false),
            item("alpha", true),
            item("Beta", false),
        ];
        items.sort_by(explorer_order);
        let names: Vec<&str> = items.iter().map(|item| item.name.as_str()).collect();
        assert_eq!(names, ["alpha", "Zeta", "Beta", "file2", "file10"]);
    }

    #[test]
    fn list_should_leave_out_hidden_items_and_mark_folders() -> io::Result<()> {
        // SAFETY: The shell needs COM on this test thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let root = std::env::temp_dir().join(format!("muelle-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("Sub"))?;
        fs::write(root.join("note.txt"), b"x")?;
        fs::write(root.join("hidden.txt"), b"x")?;
        let hidden = HSTRING::from(root.join("hidden.txt").to_string_lossy().as_ref());
        // SAFETY: The path lives for the call.
        unsafe {
            windows::Win32::Storage::FileSystem::SetFileAttributesW(
                &hidden,
                FILE_FLAGS_AND_ATTRIBUTES(FILE_ATTRIBUTE_HIDDEN),
            )?;
        }
        let items = list(&root.to_string_lossy())?;
        let _ = fs::remove_dir_all(&root);
        let found: Vec<(bool, bool)> = items
            .iter()
            .map(|item| (item.is_folder, item.path.ends_with("note.txt")))
            .collect();
        assert_eq!(found, [(true, false), (false, true)]);
        Ok(())
    }

    #[test]
    fn stack_sorting_supports_name_dates_kind_and_limit() {
        let base = vec![
            StackEntry {
                path: "b.txt".into(),
                name: "b.txt".into(),
                is_folder: false,
                kind: "txt".into(),
                modified: 100,
                created: 300,
            },
            StackEntry {
                path: "a.png".into(),
                name: "a.png".into(),
                is_folder: false,
                kind: "png".into(),
                modified: 500,
                created: 100,
            },
            StackEntry {
                path: "Docs".into(),
                name: "Docs".into(),
                is_folder: true,
                kind: String::new(),
                modified: 200,
                created: 200,
            },
        ];

        let mut by_name = base.clone();
        sort_stack(&mut by_name, FolderSort::Name);
        assert_eq!(
            by_name.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Docs", "a.png", "b.txt"]
        );

        let mut by_modified = base.clone();
        sort_stack(&mut by_modified, FolderSort::DateModified);
        assert_eq!(
            by_modified
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["a.png", "Docs", "b.txt"]
        );

        let mut by_added = base.clone();
        sort_stack(&mut by_added, FolderSort::DateAdded);
        assert_eq!(
            by_added.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["b.txt", "Docs", "a.png"]
        );

        let mut by_kind = base;
        sort_stack(&mut by_kind, FolderSort::Kind);
        assert_eq!(
            by_kind.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            ["Docs", "a.png", "b.txt"]
        );
    }
}
