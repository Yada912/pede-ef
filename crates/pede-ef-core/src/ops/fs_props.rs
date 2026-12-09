use crate::error::{CoreError, Result};
use chrono::{DateTime, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct OsFileProperties {
    pub created_unix_secs: Option<i64>,
    pub modified_unix_secs: Option<i64>,
    pub accessed_unix_secs: Option<i64>,
    pub readonly: bool,
    pub hidden: bool,
    pub archive: bool,
    pub system: bool,
    pub os_owner: Option<String>,
}

pub fn format_unix_local(ts: Option<i64>) -> String {
    let Some(secs) = ts else {
        return String::new();
    };
    DateTime::<Utc>::from_timestamp(secs, 0)
        .map(|dt| dt.with_timezone(&Local).format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

pub fn parse_local_datetime_to_unix(input: &str) -> Option<i64> {
    let s = input.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S") {
        return Local
            .from_local_datetime(&naive)
            .single()
            .or_else(|| Local.from_local_datetime(&naive).earliest())
            .map(|dt| dt.timestamp());
    }
    if let Ok(naive) = NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M") {
        return Local
            .from_local_datetime(&naive)
            .single()
            .or_else(|| Local.from_local_datetime(&naive).earliest())
            .map(|dt| dt.timestamp());
    }
    if let Ok(d) = NaiveDate::parse_from_str(s, "%Y-%m-%d") {
        let naive = d.and_hms_opt(0, 0, 0)?;
        return Local
            .from_local_datetime(&naive)
            .single()
            .or_else(|| Local.from_local_datetime(&naive).earliest())
            .map(|dt| dt.timestamp());
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.timestamp());
    }
    None
}

#[cfg(not(windows))]
mod sys {
    use super::*;

    pub fn read_os_file_properties(path: &Path) -> OsFileProperties {
        let Ok(meta) = std::fs::metadata(path) else {
            return OsFileProperties::default();
        };
        let to_secs = |res: std::io::Result<std::time::SystemTime>| -> Option<i64> {
            res.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
        };
        OsFileProperties {
            created_unix_secs: to_secs(meta.created()),
            modified_unix_secs: to_secs(meta.modified()),
            accessed_unix_secs: to_secs(meta.accessed()),
            readonly: meta.permissions().readonly(),
            hidden: false,
            archive: false,
            system: false,
            os_owner: None,
        }
    }

    pub fn write_os_file_timestamps(
        _path: &Path,
        _created: Option<i64>,
        _modified: Option<i64>,
        _accessed: Option<i64>,
    ) -> Result<()> {
        Err(CoreError::Operation(
            "OS timestamp editing requires Windows backend".into(),
        ))
    }

    pub fn write_os_file_attributes(
        path: &Path,
        readonly: bool,
        _hidden: bool,
        _archive: bool,
    ) -> Result<()> {
        let mut perms = std::fs::metadata(path)?.permissions();
        perms.set_readonly(readonly);
        std::fs::set_permissions(path, perms)?;
        Ok(())
    }
}

#[cfg(windows)]
mod sys {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct FileTime {
        dw_low_date_time: u32,
        dw_high_date_time: u32,
    }

    const GENERIC_WRITE_ATTRS: u32 = 0x0100; // FILE_WRITE_ATTRIBUTES
    const FILE_SHARE_ALL: u32 = 0x0000_0007;
    const OPEN_EXISTING: u32 = 3;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    const INVALID_HANDLE: isize = -1;

    const FILE_ATTRIBUTE_READONLY: u32 = 0x0000_0001;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x0000_0002;
    const FILE_ATTRIBUTE_SYSTEM: u32 = 0x0000_0004;
    const FILE_ATTRIBUTE_ARCHIVE: u32 = 0x0000_0020;
    const INVALID_FILE_ATTRIBUTES: u32 = 0xFFFF_FFFF;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateFileW(
            lp_file_name: *const u16,
            dw_desired_access: u32,
            dw_share_mode: u32,
            lp_security_attributes: *const c_void,
            dw_creation_disposition: u32,
            dw_flags_and_attributes: u32,
            h_template_file: *mut c_void,
        ) -> *mut c_void;
        fn SetFileTime(
            h_file: *mut c_void,
            lp_creation_time: *const FileTime,
            lp_last_access_time: *const FileTime,
            lp_last_write_time: *const FileTime,
        ) -> i32;
        fn CloseHandle(h_object: *mut c_void) -> i32;
        fn GetFileAttributesW(lp_file_name: *const u16) -> u32;
        fn SetFileAttributesW(lp_file_name: *const u16, dw_file_attributes: u32) -> i32;
        fn LocalFree(h_mem: *mut c_void) -> *mut c_void;
    }

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn GetNamedSecurityInfoW(
            p_object_name: *const u16,
            object_type: u32,
            security_info: u32,
            ppsid_owner: *mut *mut c_void,
            ppsid_group: *mut *mut c_void,
            pp_dacl: *mut *mut c_void,
            pp_sacl: *mut *mut c_void,
            pp_security_descriptor: *mut *mut c_void,
        ) -> u32;
        fn LookupAccountSidW(
            lp_system_name: *const u16,
            lp_sid: *mut c_void,
            lp_name: *mut u16,
            cch_name: *mut u32,
            lp_referenced_domain_name: *mut u16,
            cch_referenced_domain_name: *mut u32,
            pe_use: *mut u32,
        ) -> i32;
    }

    fn to_wide_null(path: &Path) -> Vec<u16> {
        use std::os::windows::ffi::OsStrExt;
        path.as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect()
    }

    fn unix_to_filetime(unix_secs: i64) -> FileTime {
        // Windows FILETIME epoch starts 1601-01-01 (11644473600 seconds before 1970-01-01)
        let ticks = ((unix_secs + 11_644_473_600) as u64).saturating_mul(10_000_000);
        FileTime {
            dw_low_date_time: (ticks & 0xFFFF_FFFF) as u32,
            dw_high_date_time: (ticks >> 32) as u32,
        }
    }

    fn read_windows_owner(wide: &[u16]) -> Option<String> {
        unsafe {
            let mut psid_owner: *mut c_void = ptr::null_mut();
            let mut psd: *mut c_void = ptr::null_mut();
            // SE_FILE_OBJECT = 1, OWNER_SECURITY_INFORMATION = 1
            let status = GetNamedSecurityInfoW(
                wide.as_ptr(),
                1,
                1,
                &mut psid_owner,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut psd,
            );
            if status != 0 || psid_owner.is_null() {
                if !psd.is_null() {
                    LocalFree(psd);
                }
                return None;
            }
            let mut name_buf = vec![0u16; 256];
            let mut name_len = name_buf.len() as u32;
            let mut dom_buf = vec![0u16; 256];
            let mut dom_len = dom_buf.len() as u32;
            let mut sid_use = 0u32;
            let ok = LookupAccountSidW(
                ptr::null(),
                psid_owner,
                name_buf.as_mut_ptr(),
                &mut name_len,
                dom_buf.as_mut_ptr(),
                &mut dom_len,
                &mut sid_use,
            );
            if !psd.is_null() {
                LocalFree(psd);
            }
            if ok == 0 {
                return None;
            }
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
            let dom = String::from_utf16_lossy(&dom_buf[..dom_len as usize]);
            if dom.is_empty() {
                Some(name)
            } else {
                Some(format!("{dom}\\{name}"))
            }
        }
    }

    pub fn read_os_file_properties(path: &Path) -> OsFileProperties {
        let Ok(meta) = std::fs::metadata(path) else {
            return OsFileProperties::default();
        };
        let to_secs = |res: std::io::Result<std::time::SystemTime>| -> Option<i64> {
            res.ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
        };
        let wide = to_wide_null(path);
        let attrs = unsafe { GetFileAttributesW(wide.as_ptr()) };
        let (readonly, hidden, archive, system) = if attrs == INVALID_FILE_ATTRIBUTES {
            (meta.permissions().readonly(), false, false, false)
        } else {
            (
                (attrs & FILE_ATTRIBUTE_READONLY) != 0,
                (attrs & FILE_ATTRIBUTE_HIDDEN) != 0,
                (attrs & FILE_ATTRIBUTE_ARCHIVE) != 0,
                (attrs & FILE_ATTRIBUTE_SYSTEM) != 0,
            )
        };
        OsFileProperties {
            created_unix_secs: to_secs(meta.created()),
            modified_unix_secs: to_secs(meta.modified()),
            accessed_unix_secs: to_secs(meta.accessed()),
            readonly,
            hidden,
            archive,
            system,
            os_owner: read_windows_owner(&wide),
        }
    }

    pub fn write_os_file_timestamps(
        path: &Path,
        created: Option<i64>,
        modified: Option<i64>,
        accessed: Option<i64>,
    ) -> Result<()> {
        let wide = to_wide_null(path);
        unsafe {
            let h = CreateFileW(
                wide.as_ptr(),
                GENERIC_WRITE_ATTRS,
                FILE_SHARE_ALL,
                ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                ptr::null_mut(),
            );
            if h.is_null() || h as isize == INVALID_HANDLE {
                return Err(CoreError::Operation(format!(
                    "Cannot open {} to update file timestamps",
                    path.display()
                )));
            }
            let ft_c = created.map(unix_to_filetime);
            let ft_a = accessed.map(unix_to_filetime);
            let ft_m = modified.map(unix_to_filetime);
            let ok = SetFileTime(
                h,
                ft_c.as_ref().map_or(ptr::null(), |f| f),
                ft_a.as_ref().map_or(ptr::null(), |f| f),
                ft_m.as_ref().map_or(ptr::null(), |f| f),
            );
            CloseHandle(h);
            if ok == 0 {
                return Err(CoreError::Operation(
                    "SetFileTime failed on target path".into(),
                ));
            }
        }
        Ok(())
    }

    pub fn write_os_file_attributes(
        path: &Path,
        readonly: bool,
        hidden: bool,
        archive: bool,
    ) -> Result<()> {
        let wide = to_wide_null(path);
        unsafe {
            let cur = GetFileAttributesW(wide.as_ptr());
            if cur == INVALID_FILE_ATTRIBUTES {
                return Err(CoreError::Operation(format!(
                    "Cannot read Windows attributes for {}",
                    path.display()
                )));
            }
            let mut next = cur
                & !(FILE_ATTRIBUTE_READONLY | FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_ARCHIVE);
            if readonly {
                next |= FILE_ATTRIBUTE_READONLY;
            }
            if hidden {
                next |= FILE_ATTRIBUTE_HIDDEN;
            }
            if archive {
                next |= FILE_ATTRIBUTE_ARCHIVE;
            }
            if SetFileAttributesW(wide.as_ptr(), next) == 0 {
                return Err(CoreError::Operation(
                    "SetFileAttributesW failed on target path".into(),
                ));
            }
        }
        Ok(())
    }
}

pub fn read_os_file_properties(path: &Path) -> OsFileProperties {
    sys::read_os_file_properties(path)
}

pub fn write_os_file_timestamps(
    path: &Path,
    created: Option<i64>,
    modified: Option<i64>,
    accessed: Option<i64>,
) -> Result<()> {
    sys::write_os_file_timestamps(path, created, modified, accessed)
}

pub fn write_os_file_attributes(
    path: &Path,
    readonly: bool,
    hidden: bool,
    archive: bool,
) -> Result<()> {
    sys::write_os_file_attributes(path, readonly, hidden, archive)
}
