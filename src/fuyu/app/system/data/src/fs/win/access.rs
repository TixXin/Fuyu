use std::path::Path;

use windows::{
    Win32::{
        Foundation::{GENERIC_ALL, GENERIC_WRITE, HLOCAL, LocalFree},
        Security::{
            ACCESS_ALLOWED_ACE, ACE_HEADER, ACL,
            Authorization::{GetNamedSecurityInfoW, SE_FILE_OBJECT},
            DACL_SECURITY_INFORMATION, GetAce, INHERIT_ONLY_ACE, IsWellKnownSid,
            PSECURITY_DESCRIPTOR, PSID, WinAuthenticatedUserSid, WinBuiltinUsersSid,
            WinInteractiveSid, WinWorldSid,
        },
        Storage::FileSystem::{DELETE, FILE_APPEND_DATA, FILE_WRITE_DATA, WRITE_DAC, WRITE_OWNER},
        System::SystemServices::ACCESS_ALLOWED_ACE_TYPE,
    },
    core::HSTRING,
};

pub fn others_can_write(path: &Path) -> Option<bool> {
    let mut list: *mut ACL = std::ptr::null_mut();
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    let read = unsafe {
        GetNamedSecurityInfoW(
            &HSTRING::from(path.as_os_str()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(&mut list),
            None,
            &mut descriptor,
        )
    };
    if read.is_err() {
        return None;
    }
    let open = list.is_null() || unsafe { grants_others(list) };
    unsafe { LocalFree(Some(HLOCAL(descriptor.0))) };
    Some(open)
}

unsafe fn grants_others(list: *const ACL) -> bool {
    let writes = FILE_WRITE_DATA.0
        | FILE_APPEND_DATA.0
        | DELETE.0
        | WRITE_DAC.0
        | WRITE_OWNER.0
        | GENERIC_WRITE.0
        | GENERIC_ALL.0;
    let others = [
        WinWorldSid,
        WinAuthenticatedUserSid,
        WinBuiltinUsersSid,
        WinInteractiveSid,
    ];
    let count = u32::from(unsafe { (*list).AceCount });
    (0..count).any(|index| {
        let mut entry = std::ptr::null_mut();
        if unsafe { GetAce(list, index, &mut entry) }.is_err() {
            return false;
        }
        let header = unsafe { &*entry.cast::<ACE_HEADER>() };
        if u32::from(header.AceType) != ACCESS_ALLOWED_ACE_TYPE
            || u32::from(header.AceFlags) & INHERIT_ONLY_ACE.0 != 0
        {
            return false;
        }
        let allowed = entry.cast::<ACCESS_ALLOWED_ACE>();
        let mask = unsafe { (*allowed).Mask };
        let who = PSID(unsafe { &raw mut (*allowed).SidStart }.cast());
        mask & writes != 0
            && others
                .iter()
                .any(|kind| unsafe { IsWellKnownSid(who, *kind) }.as_bool())
    })
}

#[cfg(test)]
mod tests {
    use windows::{
        Win32::Security::{
            Authorization::{
                ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
            },
            GetSecurityDescriptorDacl,
        },
        core::BOOL,
    };

    use super::*;

    fn opens_to_others(rules: &str) -> bool {
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        let (mut present, mut defaulted) = (BOOL::default(), BOOL::default());
        let mut list: *mut ACL = std::ptr::null_mut();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &HSTRING::from(rules),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
            .unwrap();
            GetSecurityDescriptorDacl(descriptor, &mut present, &mut list, &mut defaulted).unwrap();
            let open = grants_others(list);
            LocalFree(Some(HLOCAL(descriptor.0)));
            open
        }
    }

    #[test]
    fn only_rules_that_let_others_write_count() {
        for open in ["D:(A;;GW;;;WD)", "D:(A;;FA;;;AU)", "D:(A;;0x2;;;BU)"] {
            assert!(opens_to_others(open), "{open}");
        }
        for kept in [
            "D:(A;;FA;;;SY)(A;;FA;;;BA)",
            "D:(A;;FR;;;WD)",
            "D:(A;OICIIO;GA;;;AU)",
            "D:(D;;GW;;;WD)",
        ] {
            assert!(!opens_to_others(kept), "{kept}");
        }
        assert_eq!(others_can_write(Path::new("no-such-file")), None);
    }
}
