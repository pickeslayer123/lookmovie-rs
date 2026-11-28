// player/mpv.rs
// In-app video playback through libmpv.
//
// libmpv is loaded at runtime with libloading: there is no link-time dependency
// and no mpv.lib needed. Put `libmpv-2.dll` (or `mpv-2.dll`) next to the exe,
// in PATH, or point LMR_MPV_DLL at it.
//
// Video is embedded by creating a child HWND inside the eframe window and
// passing its handle through mpv's `wid` option. The UI keeps that child window
// positioned over the egui video rectangle; mpv renders into it directly.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use libloading::Library;

use crate::types::{AspectMode, PlayerState};

type MpvHandle = *mut c_void;

const MPV_FORMAT_FLAG: c_int = 3;
const MPV_FORMAT_DOUBLE: c_int = 5;

#[derive(Clone, Copy)]
struct MpvApi {
    create: unsafe extern "C" fn() -> MpvHandle,
    initialize: unsafe extern "C" fn(MpvHandle) -> c_int,
    set_option_string: unsafe extern "C" fn(MpvHandle, *const c_char, *const c_char) -> c_int,
    set_property: unsafe extern "C" fn(MpvHandle, *const c_char, c_int, *mut c_void) -> c_int,
    get_property: unsafe extern "C" fn(MpvHandle, *const c_char, c_int, *mut c_void) -> c_int,
    command: unsafe extern "C" fn(MpvHandle, *const *const c_char) -> c_int,
    error_string: unsafe extern "C" fn(c_int) -> *const c_char,
    terminate_destroy: unsafe extern "C" fn(MpvHandle),
}

pub struct MpvPlayer {
    api: MpvApi,
    ctx: MpvHandle,
    #[cfg(windows)]
    child_hwnd: Option<isize>,
    last_rect: Option<(i32, i32, i32, i32)>,
    started: bool,
    uri: Option<String>,
    // Keep the library alive for as long as any function pointer can be used.
    _lib: Library,
}

impl MpvPlayer {
    /// Create an mpv instance embedded in `parent_hwnd` (Windows).
    /// Pass None for a headless/audio-only instance.
    pub fn new(parent_hwnd: Option<isize>) -> Result<Self> {
        let (lib, api) = load_api()?;

        #[cfg(windows)]
        let child_hwnd = match parent_hwnd {
            Some(parent) => Some(create_embed_window(parent)?),
            None => None,
        };
        #[cfg(not(windows))]
        let child_hwnd: Option<isize> = None;
        #[cfg(not(windows))]
        let _ = parent_hwnd;

        let ctx = unsafe { (api.create)() };
        if ctx.is_null() {
            #[cfg(windows)]
            if let Some(hwnd) = child_hwnd {
                unsafe { destroy_embed_window(hwnd) };
            }
            bail!("mpv_create() returned NULL");
        }

        let init_result = (|| -> Result<()> {
            // Output configuration must happen before mpv_initialize().
            #[cfg(windows)]
            if let Some(hwnd) = child_hwnd {
                set_option(&api, ctx, "wid", &hwnd.to_string())?;
                set_option(&api, ctx, "vo", "gpu")?;
                set_option(&api, ctx, "force-window", "yes")?;
            }
            if child_hwnd.is_none() {
                set_option(&api, ctx, "vo", "null")?;
            }

            set_option(&api, ctx, "hwdec", "auto-safe")?;
            set_option(&api, ctx, "alang", "eng,en")?;
            set_option(&api, ctx, "slang", "eng,en")?;

            // Better upscaling than the defaults. The source resolution is
            // whatever the site encodes; this only improves how it is scaled.
            set_option(&api, ctx, "profile", "high-quality")?;
            set_option(&api, ctx, "scale", "ewa_lanczossharp")?;
            set_option(&api, ctx, "cscale", "ewa_lanczossoft")?;
            set_option(&api, ctx, "dscale", "mitchell")?;
            set_option(&api, ctx, "correct-downscaling", "yes")?;
            set_option(&api, ctx, "linear-downscaling", "yes")?;
            set_option(&api, ctx, "sigmoid-upscaling", "yes")?;
            set_option(&api, ctx, "dither-depth", "auto")?;

            set_option(&api, ctx, "keep-open", "yes")?;
            set_option(&api, ctx, "osc", "no")?;
            set_option(&api, ctx, "osd-level", "0")?;
            set_option(&api, ctx, "input-default-bindings", "no")?;
            set_option(&api, ctx, "input-vo-keyboard", "no")?;
            set_option(&api, ctx, "terminal", "no")?;
            set_option(&api, ctx, "msg-level", "all=warn")?;
            set_option(&api, ctx, "config", "no")?;
            set_option(&api, ctx, "ytdl", "no")?;
            set_option(&api, ctx, "cache", "yes")?;
            set_option(&api, ctx, "demuxer-max-bytes", "64MiB")?;
            set_option(&api, ctx, "demuxer-readahead-secs", "30")?;
            set_option(&api, ctx, "network-timeout", "20")?;

            let rc = unsafe { (api.initialize)(ctx) };
            if rc < 0 {
                bail!("mpv_initialize failed: {}", error_text(&api, rc));
            }

            Ok(())
        })();

        if let Err(e) = init_result {
            unsafe { (api.terminate_destroy)(ctx) };
            #[cfg(windows)]
            if let Some(hwnd) = child_hwnd {
                unsafe { destroy_embed_window(hwnd) };
            }
            return Err(e);
        }

        // The VO is initialized with a real 1280x720 window. Hide the child
        // until the player screen positions it, so navigating to the player
        // doesn't flash a black rectangle over the detail page.
        #[cfg(windows)]
        if let Some(hwnd) = child_hwnd {
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                ShowWindow(hwnd as _, SW_HIDE);
            }
        }

        Ok(Self {
            api,
            ctx,
            #[cfg(windows)]
            child_hwnd,
            last_rect: None,
            started: false,
            uri: None,
            _lib: lib,
        })
    }

    /// Start or replace playback with an HLS m3u8 or direct mp4 URL.
    pub fn open_uri(&mut self, uri: &str) -> Result<()> {
        self.started = false;
        self.uri = Some(uri.to_owned());
        self.command(&["loadfile", uri, "replace"])
    }

    /// Toggle pause/play.
    pub fn toggle_pause(&mut self) -> Result<()> {
        let paused = self.get_flag("pause").unwrap_or(false);
        self.set_flag("pause", !paused)
    }

    /// Seek to an absolute position in seconds.
    pub fn seek(&mut self, position_secs: f64) -> Result<()> {
        if !position_secs.is_finite() || position_secs < 0.0 {
            bail!("invalid seek position: {position_secs}");
        }
        self.set_double("time-pos", position_secs)
    }

    /// Replay the current file from the beginning.
    pub fn restart(&mut self) -> Result<()> {
        if let Some(uri) = self.uri.clone() {
            self.open_uri(&uri)
        } else {
            self.seek(0.0)?;
            self.set_flag("pause", false)?;
            self.started = true;
            Ok(())
        }
    }

    /// Set volume, 0–100.
    pub fn set_volume(&mut self, volume: i64) -> Result<()> {
        self.set_double("volume", volume.clamp(0, 100) as f64)
    }

    /// Apply a Stremio-style video scaling mode.
    pub fn set_aspect_mode(&mut self, mode: AspectMode) -> Result<()> {
        match mode {
            AspectMode::Auto | AspectMode::Fit => {
                self.set_flag("keepaspect", true)?;
                self.set_double("panscan", 0.0)?;
            }
            AspectMode::Crop => {
                self.set_flag("keepaspect", true)?;
                self.set_double("panscan", 1.0)?;
            }
            AspectMode::Stretch => {
                self.set_flag("keepaspect", false)?;
                self.set_double("panscan", 0.0)?;
            }
        }

        self.set_double("video-zoom", 0.0).ok();
        self.set_double("video-pan-x", 0.0).ok();
        self.set_double("video-pan-y", 0.0).ok();
        Ok(())
    }

    /// Current playback position in seconds.
    pub fn position(&self) -> Result<f64> {
        self.get_double("time-pos")
    }

    /// Total duration in seconds.
    pub fn duration(&self) -> Result<f64> {
        self.get_double("duration")
    }

    /// Derive a PlayerState snapshot for the UI.
    pub fn state(&mut self) -> PlayerState {
        let eof = self.get_flag("eof-reached").unwrap_or(false);
        let idle = self.get_flag("idle-active").unwrap_or(true);
        let pause = self.get_flag("pause").unwrap_or(false);

        if eof {
            return PlayerState::Ended;
        }
        if idle {
            return if self.started {
                PlayerState::Ended
            } else {
                PlayerState::Loading
            };
        }

        self.started = true;
        if pause {
            PlayerState::Paused
        } else {
            PlayerState::Playing
        }
    }

    /// Stop playback and release the video output.
    pub fn stop(&mut self) {
        self.command(&["stop"]).ok();
        self.started = false;
    }

    /// Position the embedded video child window in physical pixels.
    /// Called by the player screen every frame.
    #[allow(unused_variables)]
    pub fn set_video_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        #[cfg(windows)]
        {
            let Some(hwnd) = self.child_hwnd else { return };
            if width <= 0 || height <= 0 {
                self.hide();
                return;
            }

            let rect = (x, y, width, height);
            if self.last_rect == Some(rect) {
                return;
            }
            self.last_rect = Some(rect);

            let ok = unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    SetWindowPos, SWP_NOACTIVATE, SWP_SHOWWINDOW,
                };
                SetWindowPos(
                    hwnd as _,
                    std::ptr::null_mut(),
                    x,
                    y,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
            tracing::debug!("mpv video rect {rect:?}, SetWindowPos ok={ok}");
        }
    }

    /// Hide the embedded video output (e.g. leaving the player screen).
    pub fn hide(&mut self) {
        #[cfg(windows)]
        {
            let Some(hwnd) = self.child_hwnd else { return };
            self.last_rect = None;
            unsafe {
                use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                ShowWindow(hwnd as _, SW_HIDE);
            }
        }
    }

    // -----------------------------------------------------------------------
    // FFI helpers
    // -----------------------------------------------------------------------

    fn command(&mut self, args: &[&str]) -> Result<()> {
        let cstrings: Vec<CString> = args
            .iter()
            .map(|a| CString::new(*a))
            .collect::<std::result::Result<_, _>>()
            .context("command argument contained a NUL byte")?;

        let mut ptrs: Vec<*const c_char> = cstrings.iter().map(|c| c.as_ptr()).collect();
        ptrs.push(std::ptr::null());

        let rc = unsafe { (self.api.command)(self.ctx, ptrs.as_ptr()) };
        if rc < 0 {
            bail!("mpv command failed: {}", error_text(&self.api, rc));
        }
        Ok(())
    }

    fn set_flag(&mut self, name: &str, value: bool) -> Result<()> {
        let cname = CString::new(name)?;
        let mut flag: c_int = i32::from(value);
        let rc = unsafe {
            (self.api.set_property)(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_FLAG,
                &mut flag as *mut c_int as *mut c_void,
            )
        };
        if rc < 0 {
            bail!("mpv set {name} failed: {}", error_text(&self.api, rc));
        }
        Ok(())
    }

    fn get_flag(&self, name: &str) -> Result<bool> {
        let cname = CString::new(name)?;
        let mut flag: c_int = 0;
        let rc = unsafe {
            (self.api.get_property)(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_FLAG,
                &mut flag as *mut c_int as *mut c_void,
            )
        };
        if rc < 0 {
            bail!("mpv get {name} failed: {}", error_text(&self.api, rc));
        }
        Ok(flag != 0)
    }

    fn set_double(&mut self, name: &str, value: f64) -> Result<()> {
        let cname = CString::new(name)?;
        let mut value = value;
        let rc = unsafe {
            (self.api.set_property)(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut value as *mut f64 as *mut c_void,
            )
        };
        if rc < 0 {
            bail!("mpv set {name} failed: {}", error_text(&self.api, rc));
        }
        Ok(())
    }

    fn get_double(&self, name: &str) -> Result<f64> {
        let cname = CString::new(name)?;
        let mut value = 0.0_f64;
        let rc = unsafe {
            (self.api.get_property)(
                self.ctx,
                cname.as_ptr(),
                MPV_FORMAT_DOUBLE,
                &mut value as *mut f64 as *mut c_void,
            )
        };
        if rc < 0 {
            bail!("mpv get {name} failed: {}", error_text(&self.api, rc));
        }
        if !value.is_finite() {
            bail!("mpv returned a non-finite {name}");
        }
        Ok(value)
    }
}

impl Drop for MpvPlayer {
    fn drop(&mut self) {
        unsafe {
            (self.api.terminate_destroy)(self.ctx);
        }
        self.ctx = std::ptr::null_mut();

        #[cfg(windows)]
        if let Some(hwnd) = self.child_hwnd.take() {
            unsafe { destroy_embed_window(hwnd) };
        }
    }
}

// ---------------------------------------------------------------------------
// libmpv loading
// ---------------------------------------------------------------------------

fn load_api() -> Result<(Library, MpvApi)> {
    let mut errors = Vec::new();

    for path in library_candidates() {
        let lib = match unsafe { Library::new(&path) } {
            Ok(lib) => lib,
            Err(e) => {
                errors.push(format!("{}: {e}", path.display()));
                continue;
            }
        };

        let api = unsafe {
            let create = match lib.get::<unsafe extern "C" fn() -> MpvHandle>(b"mpv_create\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_create: {e}", path.display()));
                    continue;
                }
            };
            let initialize = match lib.get(b"mpv_initialize\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_initialize: {e}", path.display()));
                    continue;
                }
            };
            let set_option_string = match lib.get(b"mpv_set_option_string\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_set_option_string: {e}", path.display()));
                    continue;
                }
            };
            let set_property = match lib.get(b"mpv_set_property\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_set_property: {e}", path.display()));
                    continue;
                }
            };
            let get_property = match lib.get(b"mpv_get_property\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_get_property: {e}", path.display()));
                    continue;
                }
            };
            let command = match lib.get(b"mpv_command\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_command: {e}", path.display()));
                    continue;
                }
            };
            let error_string = match lib.get(b"mpv_error_string\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_error_string: {e}", path.display()));
                    continue;
                }
            };
            let terminate_destroy = match lib.get(b"mpv_terminate_destroy\0") {
                Ok(s) => *s,
                Err(e) => {
                    errors.push(format!("{}: mpv_terminate_destroy: {e}", path.display()));
                    continue;
                }
            };

            MpvApi {
                create,
                initialize,
                set_option_string,
                set_property,
                get_property,
                command,
                error_string,
                terminate_destroy,
            }
        };

        return Ok((lib, api));
    }

    bail!(
        "libmpv not found. Put libmpv-2.dll (or mpv-2.dll) next to the exe, \
         add its folder to PATH, or set LMR_MPV_DLL to the DLL path. Tried: {}",
        errors.join("; ")
    )
}

fn library_candidates() -> Vec<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(value) = std::env::var("LMR_MPV_DLL") {
        let path = PathBuf::from(value);
        if path.is_dir() {
            for name in dll_names() {
                candidates.push(path.join(name));
            }
        } else {
            candidates.push(path);
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            for name in dll_names() {
                candidates.push(dir.join(name));
            }
        }
    }

    for name in dll_names() {
        candidates.push(PathBuf::from(name));
    }

    let mut seen = std::collections::HashSet::new();
    candidates
        .into_iter()
        .filter(|p| seen.insert(p.clone()))
        .collect()
}

fn dll_names() -> &'static [&'static str] {
    #[cfg(windows)]
    {
        &["libmpv-2.dll", "mpv-2.dll", "mpv-1.dll"]
    }
    #[cfg(not(windows))]
    {
        &["libmpv.so.2", "libmpv.so", "libmpv.2.dylib", "libmpv.dylib"]
    }
}

fn set_option(api: &MpvApi, ctx: MpvHandle, name: &str, value: &str) -> Result<()> {
    let cname = CString::new(name)?;
    let cvalue = CString::new(value)?;
    let rc = unsafe { (api.set_option_string)(ctx, cname.as_ptr(), cvalue.as_ptr()) };
    if rc < 0 {
        bail!("mpv option {name}={value} failed: {}", error_text(api, rc));
    }
    Ok(())
}

fn error_text(api: &MpvApi, code: c_int) -> String {
    let ptr = unsafe { (api.error_string)(code) };
    if ptr.is_null() {
        format!("mpv error {code}")
    } else {
        unsafe { CStr::from_ptr(ptr) }
            .to_string_lossy()
            .into_owned()
    }
}

// ---------------------------------------------------------------------------
// Embedded child window (Windows)
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn create_embed_window(parent: isize) -> Result<isize> {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, WS_CHILD, WS_CLIPSIBLINGS, WS_VISIBLE,
    };

    // SS_BLACKRECT gives the child a black background before mpv paints.
    const SS_BLACKRECT: u32 = 0x0000_0004;

    // libmpv's GPU VO creates its swapchain during mpv_initialize(). A 1x1
    // window can leave the VO stuck, so give it a real size up front; the
    // player screen immediately repositions it with set_video_rect().
    const INITIAL_W: i32 = 1280;
    const INITIAL_H: i32 = 720;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;

    let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOACTIVATE,
            class.as_ptr(),
            std::ptr::null(),
            WS_CHILD | WS_VISIBLE | WS_CLIPSIBLINGS | SS_BLACKRECT,
            0,
            0,
            INITIAL_W,
            INITIAL_H,
            parent as _,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };

    if hwnd.is_null() {
        bail!(
            "CreateWindowExW failed for the mpv child window: {}",
            std::io::Error::last_os_error()
        );
    }

    Ok(hwnd as isize)
}

#[cfg(windows)]
unsafe fn destroy_embed_window(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
    DestroyWindow(hwnd as _);
}
