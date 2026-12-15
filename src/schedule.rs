use std::{env, fs, path::PathBuf};
use windows::{
    Win32::{
        Foundation::*,
        System::{Registry::*, SystemInformation::GetLocalTime},
        UI::WindowsAndMessaging::*,
    },
    core::*,
};

pub type Outcome<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn home() -> Outcome<PathBuf> {
    Ok(PathBuf::from(env::var_os("LOCALAPPDATA").ok_or("找不到本地应用目录")?).join("Daylight"))
}

pub fn minutes(s: &str) -> Option<u16> {
    let (h, m) = s.split_once(':')?;
    if h.len() != 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (h, m) = (h.parse::<u16>().ok()?, m.parse::<u16>().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}
pub fn valid(day: &str, night: &str) -> bool {
    day != night && minutes(day).is_some() && minutes(night).is_some()
}
pub fn apply(day: &str, night: &str) -> Outcome<()> {
    let start = minutes(day).ok_or("无效的日间时间")?;
    let end = minutes(night).ok_or("无效的夜间时间")?;
    if start == end {
        return Err("两个时间不能相同".into());
    }
    unsafe {
        let now = GetLocalTime();
        let t = now.wHour * 60 + now.wMinute;
        set_light(daytime(start, end, t))
    }
}

fn daytime(start: u16, end: u16, now: u16) -> bool {
    if start < end {
        now >= start && now < end
    } else {
        now >= start || now < end
    }
}

pub fn manual(light: bool) -> Outcome<()> {
    let (previous, _) = load()?;
    let enabled = previous.split_whitespace().last().ok_or("时间设置无效")?;
    let (key, _) = RegKey::predef(CURRENT).create_subkey_with_flags(APP, READ | WRITE)?;
    let defaults = format!("07:00 19:00 {enabled}");
    put(&key, "Schedule", Some(&defaults))?;
    if let Err(error) = set_light(light) {
        put(&key, "Schedule", Some(&previous))?;
        return Err(error);
    }
    crate::tray::refresh();
    Ok(())
}

pub fn is_light() -> bool {
    let mut value = 1u32;
    let mut size = 4;
    unsafe {
        let _ = RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        );
    }
    value != 0
}

pub fn set_light(light: bool) -> Outcome<()> {
    let theme = RegKey::predef(CURRENT)
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    if let Ok(key) = theme
        && ["SystemUsesLightTheme", "AppsUseLightTheme"]
            .iter()
            .all(|name| key.get_value::<u32, _>(name).ok() == Some(u32::from(light)))
    {
        return Ok(());
    }
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let value = u32::from(light).to_le_bytes();
        let mut result = Ok(());
        for name in [w!("AppsUseLightTheme"), w!("SystemUsesLightTheme")] {
            result = RegSetValueExW(key, name, None, REG_DWORD, Some(&value)).ok();
            if result.is_err() {
                break;
            }
        }
        let _ = RegCloseKey(key);
        result?;
    }
    crate::tray::notify_colors();
    Ok(())
}

pub fn broadcast_colors() {
    unsafe {
        let _ = SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(w!("ImmersiveColorSet").as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            250,
            None,
        );
    }
}

use std::io::ErrorKind;
use winreg::{
    RegKey,
    enums::{HKEY_CURRENT_USER as CURRENT, KEY_READ as READ, KEY_SET_VALUE as WRITE},
};
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP: &str = r"Software\Daylight";
const VALUE: &str = "Daylight";

fn optional_value(key: &RegKey, name: &str) -> Outcome<Option<String>> {
    match key.get_value(name) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}
pub fn load() -> Outcome<(String, bool)> {
    let user = RegKey::predef(CURRENT);
    let schedule = match user.open_subkey(APP) {
        Ok(key) => optional_value(&key, "Schedule")?,
        Err(e) if e.kind() == ErrorKind::NotFound => None,
        Err(e) => return Err(e.into()),
    }
    .unwrap_or_else(|| "07:00 19:00 0".into());
    let fields: Vec<_> = schedule.split_whitespace().collect();
    match fields.as_slice() {
        [day, night, "0" | "1"] if valid(day, night) => {}
        _ => return Err("本地时间设置无效，请重新保存".into()),
    }
    let startup = match user.open_subkey(RUN) {
        Ok(key) => optional_value(&key, VALUE)?.is_some(),
        Err(e) if e.kind() == ErrorKind::NotFound => false,
        Err(e) => return Err(e.into()),
    };
    Ok((schedule, startup))
}

fn install() -> Outcome<String> {
    let dir = home()?;
    fs::create_dir_all(&dir)?;
    let exe = dir.join("Daylight.exe");
    let src = env::current_exe()?;
    if !exe.exists()
        || (src.canonicalize()? != exe.canonicalize()? && fs::read(&src)? != fs::read(&exe)?)
    {
        let tmp = dir.join(format!("Daylight-{}.tmp", std::process::id()));
        fs::copy(src, &tmp)?;
        fs::rename(&tmp, &exe).inspect_err(|_| {
            let _ = fs::remove_file(&tmp);
        })?;
    }
    Ok(format!("\"{}\" --tray", exe.display()))
}

fn put(key: &RegKey, name: &str, value: Option<&str>) -> std::io::Result<()> {
    match value {
        Some(s) => key.set_value(name, &s),
        None => match key.delete_value(name) {
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(()),
            other => other,
        },
    }
}
pub fn save(day: &str, night: &str, enabled: bool, startup: bool) -> Outcome<bool> {
    if !valid(day, night) {
        return Err("请设置两个不同的有效时间".into());
    }
    let user = RegKey::predef(CURRENT);
    let (key, _) = user.create_subkey_with_flags(APP, READ | WRITE)?;
    let (run, _) = user.create_subkey_with_flags(RUN, READ | WRITE)?;
    let old = optional_value(&key, "Schedule")?;
    let old_run = optional_value(&run, VALUE)?;
    let command = startup.then(install).transpose()?;
    let new = format!("{day} {night} {}", u8::from(enabled));
    let changed = old.as_deref() != Some(&new);
    if changed {
        put(&key, "Schedule", Some(&new))?;
    }
    if command != old_run
        && let Err(e) = put(&run, VALUE, command.as_deref())
    {
        if changed {
            put(&key, "Schedule", old.as_deref())?;
        }
        return Err(e.into());
    }
    if load()? != (new, startup) {
        return Err("设置已被其他程序修改，请重新打开".into());
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn login_and_boundaries() {
        for (now, day) in [
            (0, false),
            (419, false),
            (420, true),
            (480, true),
            (1139, true),
            (1140, false),
            (1439, false),
        ] {
            assert_eq!(daytime(420, 1140, now), day);
        }
    }
    #[test]
    fn independent_times() {
        assert!(valid("06:25", "21:47"));
        assert!(daytime(385, 1307, 1306));
        assert!(!daytime(385, 1307, 1307));
        assert!(daytime(1320, 360, 60));
        assert!(!daytime(1320, 360, 360));
        assert!(!valid("07:00", "07:00"));
        assert!(!valid("24:00", "03:00"));
        assert!(!valid("03:60", "05:00"));
    }
}
