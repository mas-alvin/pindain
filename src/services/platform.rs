//! Cross-platform OS host abstraction (`Linux`, `Windows`, `macOS`, `Android`, `iOS`).

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use crate::models::{AppError, AppResult, LocaleId};

/// Boxed async future returning `AppResult<T>` for object-safe platform host calls.
pub type HostFuture<'a, T> = Pin<Box<dyn Future<Output = AppResult<T>> + Send + 'a>>;

/// Target operating system classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlatformKind {
    Linux,
    Windows,
    MacOs,
    Android,
    Ios,
}

impl PlatformKind {
    /// Detects the active target OS at compile time.
    pub fn current() -> Self {
        #[cfg(target_os = "android")]
        {
            Self::Android
        }
        #[cfg(target_os = "ios")]
        {
            Self::Ios
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(not(any(
            target_os = "android",
            target_os = "ios",
            target_os = "windows",
            target_os = "macos"
        )))]
        {
            Self::Linux
        }
    }

    /// Returns whether the platform uses compact mobile UX by default.
    pub fn is_mobile(self) -> bool {
        matches!(self, Self::Android | Self::Ios)
    }

    /// Returns the store tag used in device identity (`Macstore` / `Winstore` / `Linux` / `Android` / `Ios`).
    pub fn store_tag(self) -> &'static str {
        match self {
            Self::MacOs => "Macstore",
            Self::Windows => "Winstore",
            Self::Linux => "Linuxstore",
            Self::Android => "Android",
            Self::Ios => "Ios",
        }
    }
}

/// Platform capability contract shared by Desktop and Mobile runtimes.
pub trait PlatformHost: Send + Sync {
    /// Returns the active OS kind.
    fn kind(&self) -> PlatformKind;

    /// Returns the persistent application data directory for SQLite and thumbnails.
    fn app_data_dir(&self) -> AppResult<PathBuf>;

    /// Returns the default user downloads/export directory.
    fn default_export_dir(&self) -> AppResult<PathBuf>;

    /// Detects the user's preferred locale.
    fn system_locale(&self) -> LocaleId;

    /// Checks whether screen capture / camera permissions are granted.
    fn has_capture_permission(&self) -> bool;

    /// Opens an OS file picker for supported image files.
    fn pick_image_files(&self) -> HostFuture<'_, Vec<PathBuf>>;

    /// Opens an OS folder picker for save/export directory selection.
    fn pick_export_directory(&self) -> HostFuture<'_, Option<PathBuf>>;

    /// Opens an OS file picker for arbitrary local files (e.g., `.onnx` models or `.so`/`.dll` runtime).
    fn pick_file_with_extension(
        &self,
        filter_label: &'static str,
        extensions: &'static [&'static str],
    ) -> HostFuture<'_, Option<PathBuf>> {
        let _ = (filter_label, extensions);
        Box::pin(async {
            Err(AppError::PlatformUnavailable(
                "Local AI asset picker is only supported on Desktop targets".into(),
            ))
        })
    }

    /// Captures an image from screen (Desktop) or camera/gallery bridge (Mobile).
    fn capture_source_image(&self) -> HostFuture<'_, Option<Vec<u8>>>;

    /// Copies UTF-8 text to the system clipboard.
    fn write_clipboard_text(&self, text: &str) -> AppResult<()>;

    /// Opens an external HTTP/HTTPS URL in the system browser.
    fn open_external_url(&self, url: &str) -> AppResult<()>;

    /// Reveals an exported file or folder in the OS file manager (or share sheet on mobile).
    fn reveal_in_file_manager(&self, path: &Path) -> AppResult<()>;
}

/// Desktop implementation supporting Linux, Windows, and macOS.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
#[derive(Debug, Default)]
pub struct DesktopHost;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl DesktopHost {
    /// Resolves project directories via `directories::ProjectDirs`.
    fn project_dirs() -> AppResult<directories::ProjectDirs> {
        directories::ProjectDirs::from("id", "pindain", "PindainApp").ok_or_else(|| {
            AppError::PlatformUnavailable("Unable to resolve OS application data directory".into())
        })
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
impl PlatformHost for DesktopHost {
    fn kind(&self) -> PlatformKind {
        PlatformKind::current()
    }

    fn app_data_dir(&self) -> AppResult<PathBuf> {
        let dirs = Self::project_dirs()?;
        let data_dir = dirs.data_local_dir().to_path_buf();
        std::fs::create_dir_all(&data_dir)?;
        Ok(data_dir)
    }

    fn default_export_dir(&self) -> AppResult<PathBuf> {
        if let Some(user_dirs) = directories::UserDirs::new() {
            if let Some(dl) = user_dirs.download_dir() {
                return Ok(dl.to_path_buf());
            }
            return Ok(user_dirs.home_dir().to_path_buf());
        }
        self.app_data_dir()
    }

    fn system_locale(&self) -> LocaleId {
        let lang = std::env::var("LC_ALL")
            .or_else(|_| std::env::var("LANG"))
            .unwrap_or_else(|_| "en-us".to_string());
        let short = lang.split('.').next().unwrap_or("en-us");
        LocaleId::from_code(short)
    }

    fn has_capture_permission(&self) -> bool {
        // Phase 4 adds macOS CGPreflightScreenCaptureAccess bridge when compiled on macOS.
        true
    }

    fn pick_image_files(&self) -> HostFuture<'_, Vec<PathBuf>> {
        Box::pin(async move {
            #[cfg(any(feature = "native-desktop", feature = "webview-desktop"))]
            {
                let files = rfd::AsyncFileDialog::new()
                    .add_filter("Images", &["jpg", "jpeg", "jfif", "png", "bmp", "gif", "webp"])
                    .pick_files()
                    .await;
                Ok(files
                    .unwrap_or_default()
                    .into_iter()
                    .map(|f| f.path().to_path_buf())
                    .collect())
            }
            #[cfg(not(any(feature = "native-desktop", feature = "webview-desktop")))]
            {
                Err(AppError::PlatformUnavailable(
                    "Desktop file dialog feature is disabled".into(),
                ))
            }
        })
    }

    fn pick_export_directory(&self) -> HostFuture<'_, Option<PathBuf>> {
        Box::pin(async move {
            #[cfg(any(feature = "native-desktop", feature = "webview-desktop"))]
            {
                let folder = rfd::AsyncFileDialog::new().pick_folder().await;
                Ok(folder.map(|f| f.path().to_path_buf()))
            }
            #[cfg(not(any(feature = "native-desktop", feature = "webview-desktop")))]
            {
                Err(AppError::PlatformUnavailable(
                    "Desktop folder dialog feature is disabled".into(),
                ))
            }
        })
    }

    fn pick_file_with_extension(
        &self,
        filter_label: &'static str,
        extensions: &'static [&'static str],
    ) -> HostFuture<'_, Option<PathBuf>> {
        Box::pin(async move {
            #[cfg(any(feature = "native-desktop", feature = "webview-desktop"))]
            {
                let picked = rfd::AsyncFileDialog::new()
                    .add_filter(filter_label, extensions)
                    .pick_file()
                    .await;
                Ok(picked.map(|f| f.path().to_path_buf()))
            }
            #[cfg(not(any(feature = "native-desktop", feature = "webview-desktop")))]
            {
                let _ = (filter_label, extensions);
                Err(AppError::PlatformUnavailable(
                    "Desktop file dialog feature is disabled".into(),
                ))
            }
        })
    }

    fn capture_source_image(&self) -> HostFuture<'_, Option<Vec<u8>>> {
        Box::pin(async move {
            let tmp_path = std::env::temp_dir()
                .join(format!("pindain_cap_{}.png", uuid::Uuid::new_v4()));

            let captured = {
                #[cfg(target_os = "linux")]
                {
                    let candidates: &[(&str, &[&str])] = &[
                        ("grim", &[]),
                        ("gnome-screenshot", &["-f"]),
                        ("spectacle", &["-b", "-n", "-o"]),
                        ("scrot", &[]),
                        ("import", &["-window", "root"]),
                    ];
                    let mut ok = false;
                    for (bin, args) in candidates {
                        if let Ok(mut cmd_out) = std::process::Command::new(bin)
                            .args(*args)
                            .arg(&tmp_path)
                            .status()
                        {
                            if cmd_out.success() && tmp_path.exists() {
                                ok = true;
                                break;
                            }
                            let _ = &mut cmd_out;
                        }
                    }
                    ok
                }
                #[cfg(target_os = "macos")]
                {
                    std::process::Command::new("screencapture")
                        .arg("-x")
                        .arg(&tmp_path)
                        .status()
                        .map(|s| s.success() && tmp_path.exists())
                        .unwrap_or(false)
                }
                #[cfg(target_os = "windows")]
                {
                    let ps_script = format!(
                        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; \
                         $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; \
                         $bmp = New-Object System.Drawing.Bitmap $b.Width, $b.Height; \
                         $g = [System.Drawing.Graphics]::FromImage($bmp); \
                         $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $bmp.Size); \
                         $bmp.Save('{}', [System.Drawing.Imaging.ImageFormat]::Png)",
                        tmp_path.display()
                    );
                    std::process::Command::new("powershell")
                        .args(["-NoProfile", "-Command", &ps_script])
                        .status()
                        .map(|s| s.success() && tmp_path.exists())
                        .unwrap_or(false)
                }
            };

            if !captured {
                let _ = std::fs::remove_file(&tmp_path);
                return Err(AppError::PlatformUnavailable(
                    "No desktop screenshot tool available (Linux: install grim/gnome-screenshot/scrot); use sample capture or image upload.".into(),
                ));
            }

            let bytes = std::fs::read(&tmp_path)?;
            let _ = std::fs::remove_file(&tmp_path);
            Ok(Some(bytes))
        })
    }

    fn write_clipboard_text(&self, text: &str) -> AppResult<()> {
        #[cfg(any(feature = "native-desktop", feature = "webview-desktop"))]
        {
            let mut clipboard = arboard::Clipboard::new()
                .map_err(|e| AppError::PlatformUnavailable(format!("Clipboard init: {e}")))?;
            clipboard
                .set_text(text.to_string())
                .map_err(|e| AppError::PlatformUnavailable(format!("Clipboard write: {e}")))?;
            Ok(())
        }
        #[cfg(not(any(feature = "native-desktop", feature = "webview-desktop")))]
        {
            let _ = text;
            Err(AppError::PlatformUnavailable(
                "Desktop clipboard feature is disabled".into(),
            ))
        }
    }

    fn open_external_url(&self, url: &str) -> AppResult<()> {
        if !(url.starts_with("https://") || url.starts_with("http://")) {
            return Err(AppError::Validation(
                "Only HTTP/HTTPS URLs may be opened externally".into(),
            ));
        }
        #[cfg(target_os = "linux")]
        let status = std::process::Command::new("xdg-open").arg(url).status();
        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("open").arg(url).status();
        #[cfg(target_os = "windows")]
        let status = std::process::Command::new("cmd")
            .args(["/C", "start", "", url])
            .status();

        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(AppError::PlatformUnavailable(format!(
                "Browser launcher exited with {s}"
            ))),
            Err(e) => Err(AppError::Io(e)),
        }
    }

    fn reveal_in_file_manager(&self, path: &Path) -> AppResult<()> {
        let target_dir = if path.is_dir() {
            path.to_path_buf()
        } else {
            path.parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| path.to_path_buf())
        };
        #[cfg(target_os = "linux")]
        let status = std::process::Command::new("xdg-open")
            .arg(&target_dir)
            .status();
        #[cfg(target_os = "macos")]
        let status = std::process::Command::new("open")
            .args(["-R", &path.to_string_lossy()])
            .status();
        #[cfg(target_os = "windows")]
        let status = std::process::Command::new("explorer")
            .arg(&target_dir)
            .status();

        match status {
            Ok(s) if s.success() => Ok(()),
            Ok(s) => Err(AppError::PlatformUnavailable(format!(
                "File manager exited with {s}"
            ))),
            Err(e) => Err(AppError::Io(e)),
        }
    }
}

/// Mobile implementation targeting Android (SAF / CameraX JNI bridge) and iOS (UIKit bridge).
#[cfg(any(target_os = "android", target_os = "ios"))]
#[derive(Debug, Default)]
pub struct MobileHost;

#[cfg(any(target_os = "android", target_os = "ios"))]
impl PlatformHost for MobileHost {
    fn kind(&self) -> PlatformKind {
        PlatformKind::current()
    }

    fn app_data_dir(&self) -> AppResult<PathBuf> {
        let base = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        let dir = base.join("pindain_data");
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn default_export_dir(&self) -> AppResult<PathBuf> {
        let dir = self.app_data_dir()?.join("exports");
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    fn system_locale(&self) -> LocaleId {
        LocaleId::EnUs
    }

    fn has_capture_permission(&self) -> bool {
        false
    }

    fn pick_image_files(&self) -> HostFuture<'_, Vec<PathBuf>> {
        Box::pin(async {
            Err(AppError::PlatformUnavailable(
                "Mobile SAF / UIDocumentPicker bridge will be wired in Phase 4".into(),
            ))
        })
    }

    fn pick_export_directory(&self) -> HostFuture<'_, Option<PathBuf>> {
        Box::pin(async { Ok(Some(self.default_export_dir()?)) })
    }

    fn capture_source_image(&self) -> HostFuture<'_, Option<Vec<u8>>> {
        Box::pin(async {
            Err(AppError::PlatformUnavailable(
                "Mobile Camera bridge will be wired in Phase 4".into(),
            ))
        })
    }

    fn write_clipboard_text(&self, _text: &str) -> AppResult<()> {
        Err(AppError::PlatformUnavailable(
            "Mobile clipboard bridge will be wired in Phase 4".into(),
        ))
    }

    fn open_external_url(&self, _url: &str) -> AppResult<()> {
        Err(AppError::PlatformUnavailable(
            "Mobile Intent/UIApplication URL bridge will be wired in Phase 4".into(),
        ))
    }

    fn reveal_in_file_manager(&self, _path: &Path) -> AppResult<()> {
        Err(AppError::PlatformUnavailable(
            "Mobile share sheet bridge will be wired in Phase 4".into(),
        ))
    }
}

/// Instantiates the default `PlatformHost` for the active compilation target.
pub fn create_platform_host() -> Box<dyn PlatformHost> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    {
        Box::new(MobileHost)
    }
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    {
        Box::new(DesktopHost)
    }
}
