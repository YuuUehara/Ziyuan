//! AppContainer profile, attribute list, hidden PrivateDesktop, Child, and Job/token helpers.
use std::{
    ffi::OsString,
    io,
    mem::{size_of, size_of_val, zeroed},
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, OwnedHandle},
    },
    path::PathBuf,
    ptr::{null, null_mut},
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use windows_sys::Win32::{
    Foundation::*,
    Security::{
        Authorization::{
            ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            SDDL_REVISION_1,
        },
        Isolation::*,
        *,
    },
    System::{
        Com::CoTaskMemFree,
        JobObjects::*,
        LibraryLoader::{GetProcAddress, LoadLibraryW},
        Threading::*,
    },
};

use super::{
    PROFILE_CLEANUP_BACKOFF_MS, PROFILE_SEQ, checked, cleanup_profile_with_retries, hresult, own,
    wide,
};

pub(crate) struct Profile {
    name: Vec<u16>,
    pub(crate) sid: PSID,
    pub(crate) path: PathBuf,
    pub(crate) registered: bool,
}

impl Profile {
    pub(crate) fn create() -> io::Result<Self> {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?
            .as_nanos();
        let seq = PROFILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let name = wide(format!("Ziyuan.W1.{}.{seq}.{stamp}", std::process::id()));
        let mut sid = null_mut();
        // SAFETY: three terminated strings live through the call; no capabilities;
        // successful creation returns a unique SID allocated by the API.
        unsafe {
            hresult(CreateAppContainerProfile(
                name.as_ptr(),
                name.as_ptr(),
                name.as_ptr(),
                null(),
                0,
                &mut sid,
            ))?;
        }
        let mut profile = Self {
            name,
            sid,
            path: PathBuf::new(),
            registered: true,
        };
        let mut sid_string = null_mut();
        let mut folder = null_mut();
        // SAFETY: SID lives in profile. String allocations use the matching
        // LocalFree / CoTaskMemFree APIs, including failure of the folder query.
        unsafe {
            checked(ConvertSidToStringSidW(profile.sid, &mut sid_string))?;
            let result = GetAppContainerFolderPath(sid_string, &mut folder);
            LocalFree(sid_string.cast());
            hresult(result)?;
            let mut len = 0;
            while *folder.add(len) != 0 {
                len += 1;
            }
            profile.path =
                PathBuf::from(OsString::from_wide(std::slice::from_raw_parts(folder, len)));
            CoTaskMemFree(folder.cast());
        }
        Ok(profile)
    }

    pub(crate) fn cleanup(&mut self) -> io::Result<()> {
        if self.registered {
            let name_ptr = self.name.as_ptr();
            let path = &self.path;
            // SAFETY: profile owns the terminated name and only deletes its own
            // successful registration; no existing profile is reused.
            cleanup_profile_with_retries(
                || unsafe { DeleteAppContainerProfile(name_ptr) },
                || {
                    if path.as_os_str().is_empty() {
                        Ok(false)
                    } else {
                        path.try_exists()
                    }
                },
                PROFILE_CLEANUP_BACKOFF_MS,
                thread::sleep,
            )?;
            self.registered = false;
        }
        Ok(())
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        if let Err(error) = self.cleanup() {
            eprintln!(
                "W1 profile cleanup failed for {}: {error}",
                String::from_utf16_lossy(&self.name[..self.name.len() - 1])
            );
        }
        // SAFETY: CreateAppContainerProfile allocated this SID; free it once.
        unsafe {
            FreeSid(self.sid);
        }
    }
}

// SAFETY: `Profile` uniquely owns the API-allocated SID (`FreeSid`) and profile registration
// (`DeleteAppContainerProfile`); neither has Win32 thread affinity.
unsafe impl Send for Profile {}

// Attribute-list storage requires native allocation alignment. This fixed-size
// element provides 16-byte alignment without relying on Vec<u8>'s allocator.
#[repr(align(16))]
#[derive(Clone, Copy)]
pub(crate) struct Aligned {
    _bytes: [u8; 16],
}

pub(crate) struct Attributes {
    storage: Vec<Aligned>,
}

impl Attributes {
    pub(crate) fn new() -> io::Result<Self> {
        let mut bytes = 0;
        // SAFETY: sizing call has no destination; second call receives aligned,
        // writable storage of at least bytes, retained until DeleteAttributeList.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), 3, 0, &mut bytes);
            if bytes == 0 {
                return Err(io::Error::last_os_error());
            }
            let mut storage = vec![Aligned { _bytes: [0; 16] }; bytes.div_ceil(16)];
            // Construct the owner only after initialization; on error the
            // allocation is freed without deleting an uninitialized list.
            checked(InitializeProcThreadAttributeList(
                storage.as_mut_ptr().cast(),
                3,
                0,
                &mut bytes,
            ))?;
            Ok(Self { storage })
        }
    }
    pub(crate) fn ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.storage.as_mut_ptr().cast()
    }
    pub(crate) fn set<T>(&mut self, attribute: u32, value: &T) -> io::Result<()> {
        // SAFETY: caller retains the actual values (and any referenced SID /
        // handle storage) through CreateProcessW; the list copies no ownership.
        unsafe {
            checked(UpdateProcThreadAttribute(
                self.ptr(),
                0,
                attribute as usize,
                (value as *const T).cast(),
                size_of::<T>(),
                null_mut(),
                null(),
            ))
        }
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: storage is initialized, uniquely owned and still allocated.
        unsafe {
            DeleteProcThreadAttributeList(self.ptr());
        }
    }
}

/// Per-task isolated hidden Desktop (Alternate Desktop pattern) granting minimal headless
/// `user32.dll` initialization rights ONLY to this task's AppContainer SID (no switch-desktop,
/// no hooks, no access to the user's interactive desktop). Dynamically loads `user32.dll` so
/// this crate carries zero static `user32.dll` import (keeping strict LPAC binaries desktop-free).
pub(crate) struct PrivateDesktop {
    user32: HMODULE,
    close_desktop: unsafe extern "system" fn(*mut core::ffi::c_void) -> i32,
    handle: *mut core::ffi::c_void,
    pub(super) lp_desktop: Vec<u16>,
}

impl PrivateDesktop {
    pub(super) fn create(app_sid: PSID) -> io::Result<Self> {
        type CreateDesktopFn = unsafe extern "system" fn(
            *const u16,
            *const u16,
            *const core::ffi::c_void,
            u32,
            u32,
            *const SECURITY_ATTRIBUTES,
        ) -> *mut core::ffi::c_void;
        type CloseDesktopFn = unsafe extern "system" fn(*mut core::ffi::c_void) -> i32;
        type GetProcessWindowStationFn = unsafe extern "system" fn() -> *mut core::ffi::c_void;
        type GetUserObjectInfoFn = unsafe extern "system" fn(
            *mut core::ffi::c_void,
            i32,
            *mut core::ffi::c_void,
            u32,
            *mut u32,
        ) -> i32;

        let system_root = std::env::var_os("SystemRoot")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| io::Error::other("SystemRoot unavailable"))?;
        let user32_path = PathBuf::from(system_root)
            .join("System32")
            .join("user32.dll");
        let user32_wide = wide(&user32_path);
        // SAFETY: absolute System32 path; returned HMODULE is freed on error or in Drop.
        let user32 = unsafe { LoadLibraryW(user32_wide.as_ptr()) };
        if user32.is_null() {
            return Err(io::Error::last_os_error());
        }
        let build = (|| -> io::Result<Self> {
            // SAFETY: NUL-terminated exported symbol names from System32\user32.dll with exact Win32 ABIs.
            let (create_desktop, close_desktop, get_winsta, get_uoi) = unsafe {
                let p_create = GetProcAddress(user32, c"CreateDesktopW".as_ptr().cast())
                    .ok_or_else(io::Error::last_os_error)?;
                let p_close = GetProcAddress(user32, c"CloseDesktop".as_ptr().cast())
                    .ok_or_else(io::Error::last_os_error)?;
                let p_winsta = GetProcAddress(user32, c"GetProcessWindowStation".as_ptr().cast())
                    .ok_or_else(io::Error::last_os_error)?;
                let p_uoi = GetProcAddress(user32, c"GetUserObjectInformationW".as_ptr().cast())
                    .ok_or_else(io::Error::last_os_error)?;
                type RawProc = unsafe extern "system" fn() -> isize;
                (
                    std::mem::transmute::<RawProc, CreateDesktopFn>(p_create),
                    std::mem::transmute::<RawProc, CloseDesktopFn>(p_close),
                    std::mem::transmute::<RawProc, GetProcessWindowStationFn>(p_winsta),
                    std::mem::transmute::<RawProc, GetUserObjectInfoFn>(p_uoi),
                )
            };

            let storage = token_information(TokenUser)?;
            // SAFETY: exact API class, aligned live storage including the pointed-to SID.
            let user = unsafe { sid_text((*storage.as_ptr().cast::<TOKEN_USER>()).User.Sid)? };
            let app = sid_text(app_sid)?;
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_err(io::Error::other)?
                .as_nanos();
            let seq = PROFILE_SEQ.fetch_add(1, Ordering::Relaxed);
            let desk_name = format!("Ziyuan.Desk.{}.{seq}.{stamp}", std::process::id());
            let desk_wide = wide(&desk_name);
            // Grant SYSTEM + host user full control; grant this AppContainer SID only
            // READ_CONTROL | DESKTOP_READOBJECTS | DESKTOP_CREATEWINDOW | DESKTOP_ENUMERATE |
            // DESKTOP_WRITEOBJECTS (0x000200C3) -- excluding DESKTOP_SWITCHDESKTOP and hooks.
            // Explicit Low Mandatory Integrity Label (S:(ML;;NW;;;LW)) ensures Low-IL AppContainer
            // tokens can initialize user32.dll even when the host process runs elevated (High IL).
            let sddl = wide(format!(
                "D:P(A;;GA;;;SY)(A;;GA;;;{user})(A;;0x000200C3;;;{app})S:(ML;;NW;;;LW)"
            ));
            let mut descriptor = null_mut();
            // SAFETY: SDDL buffer and descriptor live through CreateDesktopW;
            // LocalFree matches ConvertStringSecurityDescriptorToSecurityDescriptorW on all paths.
            let handle = unsafe {
                checked(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    sddl.as_ptr(),
                    SDDL_REVISION_1,
                    &mut descriptor,
                    null_mut(),
                ))?;
                let sa = SECURITY_ATTRIBUTES {
                    nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                    lpSecurityDescriptor: descriptor,
                    bInheritHandle: 0,
                };
                let handle =
                    create_desktop(desk_wide.as_ptr(), null(), null(), 0, GENERIC_ALL, &sa);
                let err = io::Error::last_os_error();
                LocalFree(descriptor);
                if handle.is_null() {
                    return Err(err);
                }
                handle
            };

            // UOI_NAME == 2
            let winsta = unsafe {
                let ws = get_winsta();
                if ws.is_null() {
                    None
                } else {
                    let mut buf = [0u16; 256];
                    let mut needed = 0u32;
                    if get_uoi(
                        ws,
                        2,
                        buf.as_mut_ptr().cast(),
                        (buf.len() * size_of::<u16>()) as u32,
                        &mut needed,
                    ) == 0
                    {
                        None
                    } else {
                        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
                        Some(String::from_utf16_lossy(&buf[..len]))
                    }
                }
            }
            .unwrap_or_else(|| "WinSta0".to_owned());
            let lp_desktop = wide(format!("{winsta}\\{desk_name}"));
            Ok(Self {
                user32,
                close_desktop,
                handle,
                lp_desktop,
            })
        })();
        if build.is_err() {
            // SAFETY: user32 was loaded above and is not transferred on error.
            unsafe {
                FreeLibrary(user32);
            }
        }
        build
    }
}

impl Drop for PrivateDesktop {
    fn drop(&mut self) {
        // SAFETY: uniquely owned HDESK closed once before releasing user32 HMODULE.
        unsafe {
            (self.close_desktop)(self.handle);
            FreeLibrary(self.user32);
        }
    }
}

// SAFETY: `PrivateDesktop` uniquely owns its `HDESK` (never assigned to the host thread via
// `SetThreadDesktop`) and `user32.dll` `HMODULE`; `CloseDesktop` and `FreeLibrary` have no
// thread affinity.
unsafe impl Send for PrivateDesktop {}

pub(crate) struct Child {
    pub(crate) process: OwnedHandle,
    pub(crate) thread: OwnedHandle,
}

impl Child {
    pub(crate) fn stop(&self) -> io::Result<()> {
        // SAFETY: these handles remain owned/live. Terminate is also attempted
        // for the pre-Job error path. Wait is bounded, including cleanup paths.
        unsafe {
            TerminateProcess(self.process.as_raw_handle(), 125);
            if WaitForSingleObject(self.process.as_raw_handle(), 10_000) != WAIT_OBJECT_0 {
                return Err(io::Error::other("child termination not confirmed"));
            }
        }
        Ok(())
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        if let Err(error) = self.stop() {
            eprintln!("W1: {error}");
        }
    }
}

pub(crate) fn token_flag(process: HANDLE, class: TOKEN_INFORMATION_CLASS) -> io::Result<u32> {
    let mut token = null_mut();
    let mut flag = 0u32;
    let mut size = 0;
    // SAFETY: live process (or pseudo handle), unique token output; requested
    // classes below return DWORDs, buffer size is exact, never TOKEN_USER etc.
    unsafe {
        checked(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
        let token = own(token)?;
        checked(GetTokenInformation(
            token.as_raw_handle(),
            class,
            (&mut flag as *mut u32).cast(),
            size_of::<u32>() as u32,
            &mut size,
        ))?;
    }
    Ok(flag)
}

pub(crate) fn token_capability_count(process: HANDLE) -> io::Result<u32> {
    let mut token = null_mut();
    let mut bytes = 0u32;
    // SAFETY: live process (or pseudo handle), unique owned token; sizing query
    // determines exact aligned buffer size for `TOKEN_GROUPS` (`TokenCapabilities`).
    unsafe {
        checked(OpenProcessToken(process, TOKEN_QUERY, &mut token))?;
        let token = own(token)?;
        let ok = GetTokenInformation(
            token.as_raw_handle(),
            TokenCapabilities,
            null_mut(),
            0,
            &mut bytes,
        );
        if ok != 0 {
            return Ok(0);
        }
        let err = io::Error::last_os_error();
        if err.raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32) {
            return Err(err);
        }
        if (bytes as usize) < size_of::<u32>() {
            return Err(io::Error::other("TokenCapabilities buffer too small"));
        }
        let mut storage = vec![Aligned { _bytes: [0; 16] }; (bytes as usize).div_ceil(16)];
        checked(GetTokenInformation(
            token.as_raw_handle(),
            TokenCapabilities,
            storage.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        ))?;
        Ok((*storage.as_ptr().cast::<TOKEN_GROUPS>()).GroupCount)
    }
}

pub(super) fn job_active_processes(job: HANDLE) -> io::Result<u32> {
    // SAFETY: POD Win32 struct permits zero initialization.
    let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { zeroed() };
    // SAFETY: `job` is a live Job handle; `info` is zero-initialized POD of exact expected size.
    unsafe {
        checked(QueryInformationJobObject(
            job,
            JobObjectBasicAccountingInformation,
            (&mut info as *mut JOBOBJECT_BASIC_ACCOUNTING_INFORMATION).cast(),
            size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
            null_mut(),
        ))?;
    }
    Ok(info.ActiveProcesses)
}

pub(crate) fn terminate_job_and_drain(job: HANDLE, timeout: Duration) -> io::Result<u32> {
    // SAFETY: `job` is a live Job handle; terminates all processes and descendants in the Job.
    unsafe {
        checked(TerminateJobObject(job, 125))?;
    }
    let deadline = Instant::now() + timeout;
    loop {
        let active = job_active_processes(job)?;
        if active == 0 || Instant::now() >= deadline {
            return Ok(active);
        }
        thread::sleep(Duration::from_millis(15));
    }
}

// A version-scoped behavioral probe, NOT a generic "is LPAC" token API.
// Everyone permits the user-side check; AC (ALL_APPLICATION_PACKAGES) permits
// the package-side check for ordinary AppContainers, but not for LPAC opt-out.
// Native tests require host + ordinary-container grants and LPAC denial.
pub(crate) fn aap_access(process: HANDLE) -> io::Result<bool> {
    let mut token = null_mut();
    let mut duplicate = null_mut();
    let descriptor = wide("O:SYG:SYD:(A;;0x1;;;WD)(A;;0x1;;;AC)");
    let mut security = null_mut();
    // SAFETY: borrow the live process, own both returned token handles; the
    // impersonation duplicate satisfies AccessCheck's token contract. The SDDL
    // includes owner/group and grants one non-generic synthetic access bit.
    unsafe {
        checked(OpenProcessToken(
            process,
            TOKEN_QUERY | TOKEN_DUPLICATE,
            &mut token,
        ))?;
        let token = own(token)?;
        checked(DuplicateToken(
            token.as_raw_handle(),
            SecurityImpersonation,
            &mut duplicate,
        ))?;
        let duplicate = own(duplicate)?;
        checked(ConvertStringSecurityDescriptorToSecurityDescriptorW(
            descriptor.as_ptr(),
            SDDL_REVISION_1,
            &mut security,
            null_mut(),
        ))?;
        let mapping = GENERIC_MAPPING {
            GenericRead: 1,
            GenericWrite: 1,
            GenericExecute: 1,
            GenericAll: 1,
        };
        let mut privileges: PRIVILEGE_SET = zeroed();
        let mut bytes = size_of_val(&privileges) as u32;
        let mut granted = 0;
        let mut allowed = 0;
        // SAFETY: API-owned descriptor lives through AccessCheck; typed aligned
        // output buffers have exact supplied sizes. An insufficient privilege
        // buffer is an API failure, never interpreted as access denial.
        let result = checked(AccessCheck(
            security,
            duplicate.as_raw_handle(),
            1,
            &mapping,
            &mut privileges,
            &mut bytes,
            &mut granted,
            &mut allowed,
        ));
        // Match the SDDL conversion allocator even when AccessCheck failed,
        // after preserving the original error (LocalFree may change last error).
        LocalFree(security);
        result?;
        Ok(allowed != 0)
    }
}

pub(crate) fn in_job(process: HANDLE, job: HANDLE) -> io::Result<bool> {
    let mut result = 0;
    // SAFETY: process/job are live handles (null job asks about any Job).
    unsafe {
        checked(IsProcessInJob(process, job, &mut result))?;
    }
    Ok(result != 0)
}

pub(crate) fn handle_available(process: HANDLE, handle: HANDLE) -> io::Result<bool> {
    let mut duplicate = null_mut();
    // SAFETY: the source process stays owned and suspended through both checks.
    // Duplicate into the parent, without inheritance or closing the source.
    // A successful duplicate is uniquely owned and closed here. Only an explicit
    // invalid-handle result proves absence; access or other errors fail closed.
    unsafe {
        if DuplicateHandle(
            process,
            handle,
            GetCurrentProcess(),
            &mut duplicate,
            0,
            0,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            let error = io::Error::last_os_error();
            if error.raw_os_error() == Some(ERROR_INVALID_HANDLE as i32) {
                return Ok(false);
            }
            return Err(error);
        }
        drop(own(duplicate)?);
    }
    Ok(true)
}

pub(crate) fn sid_text(sid: PSID) -> io::Result<String> {
    let mut text = null_mut();
    // SAFETY: callers supply API-validated SIDs whose owners outlive this call.
    // The returned terminated allocation is read before matching LocalFree.
    unsafe {
        checked(ConvertSidToStringSidW(sid, &mut text))?;
        let mut len = 0;
        while *text.add(len) != 0 {
            len += 1;
        }
        let value = String::from_utf16_lossy(std::slice::from_raw_parts(text, len));
        LocalFree(text.cast());
        Ok(value)
    }
}

pub(crate) fn token_information(class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<Aligned>> {
    let mut token = null_mut();
    let mut bytes = 0;
    // SAFETY: query only our token. Size discovery is checked; aligned storage
    // covers the requested structure and its inline SID until the caller is done.
    unsafe {
        checked(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))?;
        let token = own(token)?;
        if GetTokenInformation(token.as_raw_handle(), class, null_mut(), 0, &mut bytes) != 0
            || io::Error::last_os_error().raw_os_error() != Some(ERROR_INSUFFICIENT_BUFFER as i32)
        {
            return Err(io::Error::other("token information sizing failed"));
        }
        let mut storage = vec![Aligned { _bytes: [0; 16] }; (bytes as usize).div_ceil(16)];
        checked(GetTokenInformation(
            token.as_raw_handle(),
            class,
            storage.as_mut_ptr().cast(),
            bytes,
            &mut bytes,
        ))?;
        Ok(storage)
    }
}

pub(crate) fn create_kill_on_close_job() -> io::Result<OwnedHandle> {
    // SAFETY: unnamed Job handle transferred to OwnedHandle; POD limit struct omits breakaway.
    unsafe {
        let job = own(CreateJobObjectW(null(), null()))?;
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        checked(SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of_val(&limits) as u32,
        ))?;
        Ok(job)
    }
}
