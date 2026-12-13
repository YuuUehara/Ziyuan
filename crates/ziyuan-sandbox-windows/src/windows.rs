//! Production Windows sandbox FFI boundary (AppContainer / LPAC + Job Object + PrivateDesktop).
//!
//! All production `unsafe` calls for `ziyuan-sandbox-windows` are confined inside this module tree,
//! exposing only safe Rust APIs to [`crate`] and `ziyuan-runtime`.

use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io,
    mem::{size_of, zeroed},
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};

use windows_sys::Win32::{
    Foundation::*,
    Security::{SECURITY_CAPABILITIES, TokenIsAppContainer},
    System::{
        JobObjects::AssignProcessToJobObject, Threading::*,
        WindowsProgramming::PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT,
    },
};

use crate::{
    DEFAULT_MAX_OUTPUT_BYTES, DoorSpec, ExitOutcome, LaunchSpec, RunResult, SandboxCapability,
    SandboxMode, ShellSpec,
};

mod acl;
mod door;
mod env;
mod profile;
mod stdio;

pub(super) use acl::{admit_dependency, low_integrity};
use acl::{admit_directories, normalize_win32_long_path, reject_reparse_point};
pub(crate) use door::PipeDoorStreamInner;
use door::{NamedPipeDoor, PROXY_ENV_VARS, ProfileDirs, spawn_door_bridge};
use env::{build_environment, create_anonymous_pipe, quote_windows_arg, read_tail_bounded};
pub(super) use profile::{
    Attributes, Child, PrivateDesktop, Profile, aap_access, create_kill_on_close_job,
    handle_available, in_job, sid_text, terminate_job_and_drain, token_capability_count,
    token_flag, token_information,
};
pub(crate) use stdio::{SandboxedStdioInner, spawn_stdio_sandboxed_with_door};

pub(super) static PROFILE_SEQ: AtomicU64 = AtomicU64::new(1);

pub(super) fn wide(value: impl AsRef<OsStr>) -> Vec<u16> {
    value.as_ref().encode_wide().chain(Some(0)).collect()
}

#[track_caller]
pub(super) fn checked(value: i32) -> io::Result<()> {
    if value == 0 {
        let error = io::Error::last_os_error();
        Err(io::Error::new(
            error.kind(),
            format!("{}: {error}", std::panic::Location::caller()),
        ))
    } else {
        Ok(())
    }
}

fn hresult(value: i32) -> io::Result<()> {
    if value < 0 {
        Err(io::Error::other(format!("HRESULT {value:#x}")))
    } else {
        Ok(())
    }
}

const HRESULT_ERROR_FILE_NOT_FOUND: i32 = 0x8007_0002u32 as i32;
const HRESULT_ERROR_ACCESS_DENIED: i32 = 0x8007_0005u32 as i32;
const HRESULT_ERROR_SHARING_VIOLATION: i32 = 0x8007_0020u32 as i32;
const HRESULT_ERROR_LOCK_VIOLATION: i32 = 0x8007_0021u32 as i32;
const HRESULT_ERROR_DIR_NOT_EMPTY: i32 = 0x8007_0091u32 as i32;

// On Windows Server / Defender / Userenv, kernel handle rundown right after
// `TerminateJobObject` can briefly hold files inside the AppContainer profile
// or scratch directories, causing transient sharing/access/dir-not-empty errors.
const PROFILE_CLEANUP_BACKOFF_MS: &[u64] = &[20, 40, 80, 120, 200, 250, 250, 250];
const DIR_CLEANUP_BACKOFF_MS: &[u64] = &[20, 40, 80, 120, 200];

fn is_transient_profile_cleanup_hresult(value: i32) -> bool {
    matches!(
        value,
        HRESULT_ERROR_ACCESS_DENIED
            | HRESULT_ERROR_SHARING_VIOLATION
            | HRESULT_ERROR_LOCK_VIOLATION
            | HRESULT_ERROR_DIR_NOT_EMPTY
    )
}

fn is_transient_dir_cleanup_error(err: &io::Error) -> bool {
    matches!(err.raw_os_error(), Some(5 | 32 | 33 | 145))
}

fn cleanup_profile_with_retries(
    mut delete_once: impl FnMut() -> i32,
    mut path_exists: impl FnMut() -> io::Result<bool>,
    backoffs_ms: &[u64],
    mut sleep: impl FnMut(Duration),
) -> io::Result<()> {
    let mut deleted = false;
    for attempt in 0..=backoffs_ms.len() {
        if !deleted {
            let hr = delete_once();
            if hr >= 0 || (attempt > 0 && hr == HRESULT_ERROR_FILE_NOT_FOUND) {
                deleted = true;
            } else if is_transient_profile_cleanup_hresult(hr)
                && let Some(&delay_ms) = backoffs_ms.get(attempt)
            {
                sleep(Duration::from_millis(delay_ms));
                continue;
            } else {
                return hresult(hr);
            }
        }
        if !path_exists()? {
            return Ok(());
        }
        if let Some(&delay_ms) = backoffs_ms.get(attempt) {
            sleep(Duration::from_millis(delay_ms));
            continue;
        }
        return Err(io::Error::other("profile storage remains after deletion"));
    }
    unreachable!("backoff loop always returns")
}

fn remove_dir_all_with_retry(path: &Path) -> io::Result<()> {
    for attempt in 0..=DIR_CLEANUP_BACKOFF_MS.len() {
        match fs::remove_dir_all(path) {
            Ok(()) => return Ok(()),
            Err(err) if attempt > 0 && err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) if is_transient_dir_cleanup_error(&err) => {
                if let Some(&delay_ms) = DIR_CLEANUP_BACKOFF_MS.get(attempt) {
                    thread::sleep(Duration::from_millis(delay_ms));
                    continue;
                }
                return Err(err);
            }
            Err(err) => return Err(err),
        }
    }
    unreachable!("backoff loop always returns")
}

// SAFETY at callers: transfer only newly created, uniquely owned kernel handles.
pub(super) unsafe fn own(handle: HANDLE) -> io::Result<OwnedHandle> {
    if handle.is_null() || handle == INVALID_HANDLE_VALUE {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: caller transfers ownership; OwnedHandle closes exactly once.
        Ok(unsafe { OwnedHandle::from_raw_handle(handle) })
    }
}

pub(crate) fn probe_capability() -> SandboxCapability {
    let check = (|| -> io::Result<()> {
        if std::env::var_os("SystemRoot").is_none_or(|v| v.is_empty()) {
            return Err(io::Error::other("SystemRoot unavailable"));
        }
        // SAFETY: borrowed pseudo handle, never closed.
        let host = unsafe { GetCurrentProcess() };
        if !aap_access(host)? {
            return Err(io::Error::other("host AAP access probe failed"));
        }
        let mut profile = Profile::create()?;
        let job = create_kill_on_close_job()?;
        let capabilities = SECURITY_CAPABILITIES {
            AppContainerSid: profile.sid,
            Capabilities: null_mut(),
            CapabilityCount: 0,
            Reserved: 0,
        };
        let policy = PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
        let mut attributes = Attributes::new()?;
        attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
        attributes.set(
            PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
            &policy,
        )?;
        drop(attributes);
        drop(job);
        profile.cleanup()?;
        Ok(())
    })();
    match check {
        Ok(()) => SandboxCapability::FileSystemAndNetworkIsolated,
        Err(error) => SandboxCapability::Unavailable {
            reason: error.to_string(),
        },
    }
}

pub(crate) fn run_sandboxed_with_mode(
    spec: &LaunchSpec,
    mode: SandboxMode,
    cancel: Option<&AtomicBool>,
) -> io::Result<RunResult> {
    let ordinary = matches!(mode, SandboxMode::AppContainerChildCapable);
    run_sandboxed_inner(spec, cancel, ordinary, None, None)
}

pub(crate) fn run_shell_sandboxed_with_door(
    spec: &ShellSpec,
    cancel: Option<&AtomicBool>,
    door: Option<DoorSpec>,
) -> io::Result<RunResult> {
    if spec.command.trim().is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sandbox shell command must not be empty",
        ));
    }
    if spec.command.contains(['\0', '\r', '\n']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sandbox shell command must not contain NUL, CR, or LF",
        ));
    }
    let system_root = std::env::var_os("SystemRoot")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| io::Error::other("SystemRoot unavailable; refusing to resolve cmd.exe"))?;
    let cmd_exe = PathBuf::from(system_root).join("System32").join("cmd.exe");
    reject_reparse_point(&cmd_exe)?;
    let cmd_arg = quote_windows_arg(&cmd_exe.to_string_lossy())?;
    // `/D` disables AutoRun registry hooks; `/S /C "..."` strips only the outer quotes so
    // inner quotes and shell operators in `spec.command` are preserved verbatim.
    let raw_cmdline = format!("{cmd_arg} /D /S /C \"{}\"", spec.command);
    let launch = LaunchSpec {
        program: cmd_exe,
        args: Vec::new(),
        cwd: Some(spec.cwd.clone()),
        writable_dirs: spec.writable_dirs.clone(),
        readonly_dirs: spec.readonly_dirs.clone(),
        env: spec.env.clone(),
        timeout: spec.timeout,
        max_output_bytes: spec.max_output_bytes,
    };
    run_sandboxed_inner(&launch, cancel, true, Some(&raw_cmdline), door)
}

fn run_sandboxed_inner(
    spec: &LaunchSpec,
    cancel: Option<&AtomicBool>,
    ordinary_control: bool,
    raw_cmdline: Option<&str>,
    door_spec: Option<DoorSpec>,
) -> io::Result<RunResult> {
    if spec.timeout.is_zero() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sandbox timeout must be greater than zero",
        ));
    }
    reject_reparse_point(&spec.program)?;
    if !spec.program.is_file() {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!("sandbox program is not a file: {}", spec.program.display()),
        ));
    }
    let program = normalize_win32_long_path(&spec.program)?;
    let resolved_cwd = if let Some(cwd) = &spec.cwd {
        reject_reparse_point(cwd)?;
        if !cwd.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("sandbox cwd is not a directory: {}", cwd.display()),
            ));
        }
        Some(normalize_win32_long_path(cwd)?)
    } else {
        None
    };
    for dir in spec.writable_dirs.iter().chain(&spec.readonly_dirs) {
        reject_reparse_point(dir)?;
        if !dir.is_dir() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("admitted path is not a directory: {}", dir.display()),
            ));
        }
    }

    let mut profile = Profile::create()?;
    let profile_dir = normalize_win32_long_path(&profile.path)?;
    let temp_dir = profile_dir.join("tmp");
    let home_dir = profile_dir.join("home");
    let appdata_dir = profile_dir.join("appdata");
    fs::create_dir(&temp_dir)?;
    fs::create_dir(&home_dir)?;
    fs::create_dir(&appdata_dir)?;

    admit_directories(&spec.readonly_dirs, &spec.writable_dirs, profile.sid)?;

    let job = create_kill_on_close_job()?;
    let mut desktop = if ordinary_control {
        PrivateDesktop::create(profile.sid).ok()
    } else {
        None
    };

    let mut door_env = spec.env.clone();
    let mut door_bridge: Option<Child> = None;
    let mut door_bridge_script: Option<PathBuf> = None;
    let mut door = if let Some(ds) = door_spec {
        if ds.env_var.is_empty() || ds.env_var.contains(['=', '\0']) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid door env var name: {:?}", ds.env_var),
            ));
        }
        let started = NamedPipeDoor::start(profile.sid, ds.on_connect)?;
        door_env.push((ds.env_var, started.pipe_name.clone()));
        if ds.http_proxy_bridge {
            let dirs = ProfileDirs {
                profile_dir: &profile_dir,
                temp_dir: &temp_dir,
                home_dir: &home_dir,
                appdata_dir: &appdata_dir,
            };
            let (bridge_child, port, script_path) = spawn_door_bridge(
                &profile,
                &dirs,
                &job,
                desktop.as_mut(),
                ordinary_control,
                &started.pipe_name,
            )?;
            let proxy_url = format!("http://127.0.0.1:{port}");
            for key in PROXY_ENV_VARS {
                door_env.push((key.to_owned(), proxy_url.clone()));
            }
            door_bridge = Some(bridge_child);
            door_bridge_script = Some(script_path);
        }
        Some(started)
    } else {
        None
    };

    let output_path = profile.path.join("child-output.txt");
    let output_file = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&output_path)?;
    let input = File::open("NUL")?;

    // SAFETY: mark only the two allowlisted stdio handles inheritable.
    unsafe {
        for handle in [output_file.as_raw_handle(), input.as_raw_handle()] {
            checked(SetHandleInformation(
                handle,
                HANDLE_FLAG_INHERIT,
                HANDLE_FLAG_INHERIT,
            ))?;
        }
    }

    let capabilities = SECURITY_CAPABILITIES {
        AppContainerSid: profile.sid,
        Capabilities: null_mut(),
        CapabilityCount: 0,
        Reserved: 0,
    };
    let policy = PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT;
    let handles = [input.as_raw_handle(), output_file.as_raw_handle()];
    let mut attributes = Attributes::new()?;
    attributes.set(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &capabilities)?;
    if !ordinary_control {
        attributes.set(
            PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
            &policy,
        )?;
    }
    attributes.set(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &handles)?;

    let application = wide(&program);
    let cwd = resolved_cwd.as_deref().unwrap_or(&profile_dir);
    let directory = wide(cwd);
    let cmdline = if let Some(raw) = raw_cmdline {
        raw.to_owned()
    } else {
        let program_arg = quote_windows_arg(&program.to_string_lossy())?;
        let mut built = program_arg;
        for arg in &spec.args {
            built.push(' ');
            built.push_str(&quote_windows_arg(arg)?);
        }
        built
    };
    let mut command = wide(cmdline);
    let environment =
        build_environment(&profile_dir, &temp_dir, &home_dir, &appdata_dir, &door_env)?;

    // SAFETY: extended startup cb, valid aligned attributes, mutable command buffer,
    // allowlisted Unicode environment, and optional private desktop string live through CreateProcessW.
    let child = unsafe {
        let mut startup: STARTUPINFOEXW = zeroed();
        startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        if let Some(desk) = desktop.as_mut() {
            startup.StartupInfo.lpDesktop = desk.lp_desktop.as_mut_ptr();
        }
        startup.StartupInfo.hStdInput = input.as_raw_handle();
        startup.StartupInfo.hStdOutput = output_file.as_raw_handle();
        startup.StartupInfo.hStdError = output_file.as_raw_handle();
        startup.lpAttributeList = attributes.ptr();
        let mut info: PROCESS_INFORMATION = zeroed();
        checked(CreateProcessW(
            application.as_ptr(),
            command.as_mut_ptr(),
            null(),
            null(),
            1,
            CREATE_SUSPENDED
                | EXTENDED_STARTUPINFO_PRESENT
                | CREATE_UNICODE_ENVIRONMENT
                | CREATE_NO_WINDOW,
            environment.as_ptr().cast(),
            directory.as_ptr(),
            &startup.StartupInfo,
            &mut info,
        ))?;
        Child {
            process: own(info.hProcess)?,
            thread: own(info.hThread)?,
        }
    };

    let run_outcome = (|| -> io::Result<ExitOutcome> {
        // SAFETY: process is suspended; Job membership, AppContainer/LPAC identity,
        // zero capabilities, and handle allowlist are verified before any user code runs.
        unsafe {
            checked(AssignProcessToJobObject(
                job.as_raw_handle(),
                child.process.as_raw_handle(),
            ))?;
        }
        if !in_job(child.process.as_raw_handle(), job.as_raw_handle())?
            || token_flag(child.process.as_raw_handle(), TokenIsAppContainer)? != 1
            || aap_access(child.process.as_raw_handle())? != ordinary_control
            || token_capability_count(child.process.as_raw_handle())? != 0
            || !handle_available(child.process.as_raw_handle(), output_file.as_raw_handle())?
        {
            return Err(io::Error::other(
                "suspended LPAC / Job / capability / handle verification failed",
            ));
        }
        // SAFETY: primary thread is suspended and all pre-resume invariants passed.
        unsafe {
            if ResumeThread(child.thread.as_raw_handle()) == u32::MAX {
                return Err(io::Error::last_os_error());
            }
        }
        let started = Instant::now();
        loop {
            if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
                return Ok(ExitOutcome::Cancelled);
            }
            if started.elapsed() >= spec.timeout {
                return Ok(ExitOutcome::TimedOut);
            }
            // SAFETY: owned live process handle polled with short bounded wait.
            let wait = unsafe { WaitForSingleObject(child.process.as_raw_handle(), 20) };
            if wait == WAIT_OBJECT_0 {
                let mut code = 0u32;
                // SAFETY: process has exited; query its exit code.
                unsafe {
                    checked(GetExitCodeProcess(child.process.as_raw_handle(), &mut code))?;
                }
                return Ok(ExitOutcome::Exited(code));
            }
            if wait != WAIT_TIMEOUT {
                return Err(io::Error::last_os_error());
            }
        }
    })();

    // Always terminate the full Job tree and drain active descendants before
    // closing handles or cleaning up the profile (covers timeout, cancel, and
    // orphaned grandchildren holding stdout).
    let active_processes_after =
        terminate_job_and_drain(job.as_raw_handle(), Duration::from_secs(5))?;
    let stop_result = child.stop();
    drop(child);
    drop(door_bridge);
    drop(job);
    if let Some(mut d) = door.take() {
        d.stop();
    }
    drop(desktop);
    drop(attributes);
    drop(input);
    drop(output_file);

    let max_output = spec.max_output_bytes.unwrap_or(DEFAULT_MAX_OUTPUT_BYTES);
    let (output, total_output_bytes, output_truncated) =
        read_tail_bounded(&output_path, max_output).unwrap_or_else(|_| (Vec::new(), 0, false));
    let mut cleanup_warnings = Vec::new();
    if let Err(err) = fs::remove_file(&output_path) {
        cleanup_warnings.push(format!("output file cleanup: {err}"));
    }
    if let Some(script_path) = door_bridge_script
        && let Err(err) = fs::remove_file(&script_path)
        && err.kind() != io::ErrorKind::NotFound
    {
        cleanup_warnings.push(format!("door bridge script cleanup: {err}"));
    }
    for (label, dir) in [
        ("temp dir", &temp_dir),
        ("home dir", &home_dir),
        ("appdata dir", &appdata_dir),
    ] {
        if let Err(err) = remove_dir_all_with_retry(dir) {
            cleanup_warnings.push(format!("{label} cleanup: {err}"));
        }
    }
    if active_processes_after == 0 {
        if let Err(err) = profile.cleanup() {
            profile.registered = false;
            cleanup_warnings.push(format!("profile cleanup: {err}"));
        }
    } else {
        profile.registered = false;
        cleanup_warnings.push(format!(
            "retained profile due to {active_processes_after} active processes"
        ));
    }

    stop_result?;
    let outcome = run_outcome?;
    Ok(RunResult {
        outcome,
        output,
        output_truncated,
        total_output_bytes,
        active_processes_after,
        cleanup_warnings,
    })
}

#[cfg(test)]
mod tests;
