//! Finding how an app in the launcher is removed, and removing it.

use windows::ApplicationModel::PackageSignatureKind;
use windows::Management::Deployment::PackageManager;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};
use windows::core::{HSTRING, PWSTR, Result};

use crate::shell;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Removal {
    /// A Store app, removed by Windows without asking anything further.
    Package { full_name: String, name: String },
    /// The app's own uninstaller, as the registry lists it.
    Program { command: String, name: String },
    /// Nothing certain was found, so Windows' list of installed apps.
    Settings,
}

impl Removal {
    /// What would be removed, to ask about it by name.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Package { name, .. } | Self::Program { name, .. } => Some(name),
            Self::Settings => None,
        }
    }
}

/// How `target`, listed as `name`, is removed. `None` for parts of Windows,
/// which cannot be.
pub fn find(target: &str, name: &str) -> Option<Removal> {
    let id = target.strip_prefix(r"shell:AppsFolder\");
    if let Some((family, _)) = id.and_then(|id| id.split_once('!')) {
        return package(family, name).unwrap_or(Some(Removal::Settings));
    }
    let path = shell::file_behind(target);
    let windows = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
    if path.as_deref().is_some_and(|p| within(p, &windows)) {
        return None;
    }
    Some(
        matching(&installed(), name, path.as_deref()).map_or(Removal::Settings, |app| {
            Removal::Program {
                command: app.command.clone(),
                name: app.name.clone(),
            }
        }),
    )
}

fn package(family: &str, name: &str) -> Result<Option<Removal>> {
    // An empty user means the one signed in.
    let found = PackageManager::new()?
        .FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family))?;
    let Some(package) = found.into_iter().next() else {
        return Ok(Some(Removal::Settings));
    };
    if package.SignatureKind()? == PackageSignatureKind::System {
        return Ok(None);
    }
    Ok(Some(Removal::Package {
        full_name: package.Id()?.FullName()?.to_string(),
        name: name.to_string(),
    }))
}

/// Removes a Store app in the background. Windows keeps it if it cannot.
pub fn remove_package(full_name: String) {
    std::thread::spawn(move || {
        // SAFETY: Readies COM on this new thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let _ = PackageManager::new()
            .and_then(|manager| manager.RemovePackageAsync(&HSTRING::from(full_name)))
            .and_then(|removing| removing.join());
    });
}

/// Splits an uninstall command line into the program and its arguments, and
/// has the Windows installer remove rather than repair.
pub fn command_parts(command: &str) -> (String, String) {
    let command = command.trim();
    let (file, rest) = if let Some(quoted) = command.strip_prefix('"') {
        quoted.split_once('"').unwrap_or((quoted, ""))
    } else {
        // An unquoted path may hold spaces; the program ends at ".exe".
        match command.to_ascii_lowercase().find(".exe") {
            Some(at) => command.split_at(at + 4),
            None => command.split_once(' ').unwrap_or((command, "")),
        }
    };
    let mut arguments = rest.trim().to_string();
    if file.to_ascii_lowercase().ends_with("msiexec.exe")
        && arguments.to_ascii_uppercase().starts_with("/I")
    {
        arguments.replace_range(..2, "/X");
    }
    (file.to_string(), arguments)
}

/// An entry of Windows' list of installed programs.
struct Installed {
    name: String,
    command: String,
    /// The file its icon comes from, and the folder it was installed in.
    icon: String,
    folder: String,
}

fn within(path: &str, folder: &str) -> bool {
    let folder = folder.trim_matches('"').trim_end_matches('\\');
    path.get(..folder.len())
        .is_some_and(|start| start.eq_ignore_ascii_case(folder))
        && path[folder.len()..].starts_with('\\')
}

/// The one program that is certainly this app: of the same name, else with its
/// icon in it, else installed in the folder it runs from. Uninstalling the
/// wrong program is far worse than not finding one.
fn matching<'a>(list: &'a [Installed], name: &str, path: Option<&str>) -> Option<&'a Installed> {
    let only = |wanted: &dyn Fn(&Installed) -> bool| {
        let mut found = list.iter().filter(|app| wanted(app));
        let first = found.next()?;
        found
            .all(|other| other.command == first.command)
            .then_some(first)
    };
    only(&|app| app.name.eq_ignore_ascii_case(name)).or_else(|| {
        let path = path?;
        only(&|app| {
            let icon = app.icon.split(',').next().unwrap_or("").trim_matches('"');
            icon.eq_ignore_ascii_case(path)
        })
        // Not a drive or a folder that many programs share.
        .or_else(|| only(&|app| app.folder.matches('\\').count() >= 2 && within(path, &app.folder)))
    })
}

const UNINSTALL: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall";
const UNINSTALL_32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall";

fn installed() -> Vec<Installed> {
    let mut list = Vec::new();
    for (root, path) in [
        (HKEY_CURRENT_USER, UNINSTALL),
        (HKEY_LOCAL_MACHINE, UNINSTALL),
        (HKEY_LOCAL_MACHINE, UNINSTALL_32),
    ] {
        let mut key = HKEY::default();
        // SAFETY: Opens a key for reading; it is closed below.
        if unsafe { RegOpenKeyExW(root, &HSTRING::from(path), None, KEY_READ, &mut key) }.is_err() {
            continue;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            // SAFETY: The buffer and its length are passed together.
            let read = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if read.is_err() {
                break;
            }
            let entry = String::from_utf16_lossy(&name[..length as usize]);
            let value = |wanted: &str| text(key, &entry, wanted);
            let (Some(name), Some(command)) = (value("DisplayName"), value("UninstallString"))
            else {
                continue;
            };
            if !hidden(key, &entry) {
                list.push(Installed {
                    name,
                    command,
                    icon: value("DisplayIcon").unwrap_or_default(),
                    folder: value("InstallLocation").unwrap_or_default(),
                });
            }
        }
        // SAFETY: Opened above.
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
    list
}

fn text(key: HKEY, entry: &str, value: &str) -> Option<String> {
    let mut data = [0u16; 1024];
    let mut size = size_of_val(&data) as u32;
    // SAFETY: The buffer and its size in bytes are passed together.
    unsafe {
        RegGetValueW(
            key,
            &HSTRING::from(entry),
            &HSTRING::from(value),
            RRF_RT_REG_SZ,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    let length = data.iter().position(|&c| c == 0).unwrap_or(data.len());
    Some(String::from_utf16_lossy(&data[..length])).filter(|s| !s.is_empty())
}

/// Parts of other programs, which Windows does not list either.
fn hidden(key: HKEY, entry: &str) -> bool {
    let mut flag = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: A number and its size.
    let read = unsafe {
        RegGetValueW(
            key,
            &HSTRING::from(entry),
            &HSTRING::from("SystemComponent"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut flag).cast()),
            Some(&mut size),
        )
    };
    read.is_ok() && flag == 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, folder: &str, icon: &str) -> Installed {
        Installed {
            name: name.into(),
            command: format!("remove {name}"),
            icon: icon.into(),
            folder: folder.into(),
        }
    }

    #[test]
    fn only_a_certain_match_is_uninstalled() {
        let list = [
            app("Alpha", r"C:\Program Files\Alpha", ""),
            app("Beta 2", "", r#""C:\Tools\beta.exe",0"#),
            app("Suite One", r"C:\Program Files\Suite", ""),
            app("Suite Two", r"C:\Program Files\Suite", ""),
            app("Roomy", r"C:\", ""),
        ];
        let found = |name, path| matching(&list, name, path).map(|a| a.name.as_str());
        assert_eq!(found("alpha", None), Some("Alpha"));
        assert_eq!(found("Beta", Some(r"c:\tools\BETA.exe")), Some("Beta 2"));
        assert_eq!(
            found("A", Some(r"C:\Program Files\Alpha\bin\a.exe")),
            Some("Alpha")
        );
        assert_eq!(found("Writer", Some(r"C:\Program Files\Suite\w.exe")), None);
        assert_eq!(found("Other", Some(r"C:\Other\o.exe")), None);
    }

    #[test]
    fn splits_uninstall_commands() {
        let parts = |c| command_parts(c);
        assert_eq!(
            parts(r#""C:\A B\un.exe" /S"#),
            (r"C:\A B\un.exe".into(), "/S".into())
        );
        assert_eq!(
            parts(r"C:\A B\un.exe -x"),
            (r"C:\A B\un.exe".into(), "-x".into())
        );
        assert_eq!(
            parts("MsiExec.exe /I{12}"),
            ("MsiExec.exe".into(), "/X{12}".into())
        );
    }

    #[test]
    #[ignore = "reads this PC's apps; removes nothing"]
    fn shows_how_each_app_would_be_removed() -> Result<()> {
        // SAFETY: Readies COM on the test thread.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for app in crate::index::apps()? {
            let removal = find(&app.target, &app.name);
            println!("{} -> {:?}", app.name, removal);
        }
        Ok(())
    }
}
