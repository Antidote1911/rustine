//! Date et heure locales.

/// Année, mois, jour, et « HH:MM:SS ».
pub fn now() -> (i32, u32, u32, String) {
    of(std::time::SystemTime::now())
}

#[cfg(unix)]
pub fn of(t: std::time::SystemTime) -> (i32, u32, u32, String) {
    let seconds = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs() as libc::time_t;
    // SAFETY: `localtime_r` remplit la structure que nous possédons.
    let t = unsafe {
        let mut out = std::mem::zeroed::<libc::tm>();
        libc::localtime_r(&seconds, &mut out);
        out
    };
    (t.tm_year + 1900, t.tm_mon as u32 + 1, t.tm_mday as u32, format!("{:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec))
}

#[cfg(windows)]
pub fn of(t: std::time::SystemTime) -> (i32, u32, u32, String) {
    use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows_sys::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let ticks = t.duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos() as u64 / 100 + 116_444_736_000_000_000;
    let file = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    // SAFETY: les structures nous appartiennent ; un pointeur nul désigne le fuseau du système.
    let t = unsafe {
        let (mut utc, mut local) = std::mem::zeroed::<(SYSTEMTIME, SYSTEMTIME)>();
        FileTimeToSystemTime(&file, &mut utc);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &utc, &mut local);
        local
    };
    (t.wYear.into(), t.wMonth.into(), t.wDay.into(), format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond))
}
