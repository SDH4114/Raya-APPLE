//! The system's own window for choosing a file. Raya goes on meanwhile, and hears of it once something is chosen.

use tao::window::Window;

/// A model on this computer: a file, or a whole folder on a Mac. `about`: what is wanted, in the user's language.
#[cfg(target_os = "macos")]
pub fn model(_: &Window, about: &str, has_folders: bool, then: impl Fn(String) + 'static) {
    use objc2::{ClassType, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSModalResponseOK, NSOpenPanel};
    use objc2_foundation::{NSArray, NSObjectProtocol, NSString};
    let Some(main) = MainThreadMarker::new() else { return };
    // It leaves the window free, and with it the button that brought it.
    let open = NSApplication::sharedApplication(main).windows().iter().find(|w| w.isVisible() && w.isKindOfClass(NSOpenPanel::class()));
    if let Some(open) = open {
        return open.makeKeyAndOrderFront(None);
    }
    let panel = NSOpenPanel::openPanel(main);
    panel.setCanChooseFiles(true);
    panel.setMessage(Some(&NSString::from_str(about)));
    #[expect(deprecated, reason = "what came after it wants one more library, for the same thing")]
    panel.setAllowedFileTypes(Some(&NSArray::from_retained_slice(&[NSString::from_str("gguf")])));
    // Goes after the kinds of files, which would take it back.
    panel.setCanChooseDirectories(has_folders);
    // What Hugging Face keeps are links to files without a real name.
    panel.setResolvesAliases(false);
    let own = panel.clone();
    let done = block2::RcBlock::new(move |answer| {
        let chosen = own.URLs().firstObject().and_then(|url| url.path());
        if let Some(path) = chosen.filter(|_| answer == NSModalResponseOK) {
            then(path.to_string());
        }
    });
    panel.beginWithCompletionHandler(&done);
}

#[cfg(target_os = "linux")]
pub fn model(window: &Window, about: &str, _: bool, then: impl Fn(String) + 'static) {
    use gtk::prelude::*;
    use tao::platform::unix::WindowExtUnix;
    let dialog = gtk::FileChooserNative::new(Some(about), Some(window.gtk_window()), gtk::FileChooserAction::Open, None, None);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("GGUF"));
    filter.add_pattern("*.gguf");
    dialog.add_filter(filter);
    // Nobody else keeps it while it's shown.
    let own = dialog.clone();
    dialog.connect_response(move |_, answer| {
        if let Some(path) = own.filename().filter(|_| answer == gtk::ResponseType::Accept) {
            then(path.to_string_lossy().into_owned());
        }
        own.destroy();
    });
    dialog.show();
}

#[cfg(windows)]
pub fn model(window: &Window, about: &str, _: bool, then: impl Fn(String) + Send + 'static) {
    use tao::platform::windows::WindowExtWindows;
    use windows::{
        Win32::{
            Foundation::HWND,
            System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree},
            UI::Shell::{Common::COMDLG_FILTERSPEC, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH},
        },
        core::{HSTRING, w},
    };
    let (owner, about) = (window.hwnd(), HSTRING::from(about));
    // It waits until something is chosen.
    std::thread::spawn(move || {
        // SAFETY: the thread is new and does nothing else; the text that comes back is copied before it's given back.
        let choose = || unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            dialog.SetTitle(&about)?;
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("GGUF"), pszSpec: w!("*.gguf") }])?;
            dialog.Show(Some(HWND(owner as _)))?;
            let path = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let text = path.to_string();
            CoTaskMemFree(Some(path.0 as _));
            anyhow::Ok(text?)
        };
        // Closed without choosing is an error here, too.
        if let Ok(path) = choose() {
            then(path);
        }
    });
}
