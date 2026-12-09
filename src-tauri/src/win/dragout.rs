//! Drags a result out of the launcher as a real shell drag (OLE), so Explorer,
//! browsers, chat apps and editors receive it like a file dragged from a folder.

use std::sync::atomic::{AtomicBool, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// True while a drag started by Wisp is running; the launcher stays open.
pub fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Only drive paths, network paths and Store apps can be dragged.
pub fn is_draggable(target: &str) -> bool {
    let bytes = target.as_bytes();
    target.starts_with("shell:AppsFolder\\")
        || target.starts_with("\\\\")
        || (bytes.len() > 2 && bytes[0].is_ascii_alphabetic() && bytes[1..3] == *b":\\")
}

/// Runs the drag and returns once the button is released: true if something
/// accepted the drop. Must be called on the UI thread, with a mouse button down.
///
/// A plain drag copies; Shift moves and Ctrl+Shift (or Alt) links. Apps are
/// never moved, so a Start Menu shortcut cannot be dragged out of the menu.
#[cfg(windows)]
pub fn start(target: &str, is_app: bool) -> Result<bool, String> {
    if !is_draggable(target) {
        return Err("This result cannot be dragged".into());
    }
    // With no button held, OLE would "drop" at once on whatever is under the
    // cursor: a quick flick must not do that.
    if !button_down() || ACTIVE.swap(true, Ordering::SeqCst) {
        return Ok(false);
    }
    // SAFETY: called on the UI thread, where COM/OLE is already initialised.
    let result = unsafe { drag(target, is_app) };
    ACTIVE.store(false, Ordering::SeqCst);
    result.map_err(|e| format!("could not drag: {e}"))
}

/// Either button, as left-handed setups swap them.
#[cfg(windows)]
pub fn button_down() -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
    // SAFETY: reads global key state only.
    [VK_LBUTTON, VK_RBUTTON]
        .iter()
        .any(|key| unsafe { GetAsyncKeyState(key.0 as i32) } < 0)
}

#[cfg(not(windows))]
pub fn button_down() -> bool {
    false
}

#[cfg(not(windows))]
pub fn start(_target: &str, _is_app: bool) -> Result<bool, String> {
    Err("Dragging is only supported on Windows".into())
}

/// The shell's own data object for a target (CF_HDROP, shell ID list and
/// friends), with the effects it allows.
#[cfg(windows)]
unsafe fn data_object(
    target: &str,
    is_app: bool,
) -> windows::core::Result<(
    windows::Win32::UI::Shell::IShellItem,
    windows::Win32::System::Com::IDataObject,
    windows::Win32::System::Ole::DROPEFFECT,
)> {
    use windows::core::HSTRING;
    use windows::Win32::System::Com::IDataObject;
    use windows::Win32::System::Ole::{
        OleInitialize, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE,
    };
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};

    let _ = OleInitialize(None);
    let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
    let data: IDataObject = item.BindToHandler(None, &BHID_DataObject)?;

    let store_app = target.starts_with("shell:");
    let (allowed, preferred) = match (store_app, is_app) {
        (true, _) => (DROPEFFECT_LINK, DROPEFFECT_LINK),
        (false, true) => (
            DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0),
            DROPEFFECT_COPY,
        ),
        (false, false) => (
            DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0),
            DROPEFFECT_COPY,
        ),
    };
    // Without this Explorer would move by default within one drive.
    set_preferred_effect(&data, preferred.0)?;
    Ok((item, data, allowed))
}

#[cfg(windows)]
unsafe fn drag(target: &str, is_app: bool) -> windows::core::Result<bool> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::System::Ole::DROPEFFECT_NONE;
    use windows::Win32::UI::Shell::{CLSID_DragDropHelper, IDragSourceHelper, SHDoDragDrop};

    let (item, data, allowed) = data_object(target, is_app)?;
    // The preview is cosmetic: drag on without it if anything fails.
    if let Ok(helper) =
        CoCreateInstance::<_, IDragSourceHelper>(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER)
    {
        set_preview(&helper, &item, &data);
    }

    let effect = SHDoDragDrop(None, &data, None, allowed)?;
    Ok(effect != DROPEFFECT_NONE)
}

#[cfg(windows)]
unsafe fn set_preferred_effect(
    data: &windows::Win32::System::Com::IDataObject,
    effect: u32,
) -> windows::core::Result<()> {
    use std::mem::ManuallyDrop;
    use windows::core::w;
    use windows::Win32::System::Com::{
        DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    let memory = GlobalAlloc(GMEM_MOVEABLE, std::mem::size_of::<u32>())?;
    let pointer = GlobalLock(memory) as *mut u32;
    if pointer.is_null() {
        return Err(windows::core::Error::from_win32());
    }
    pointer.write(effect);
    let _ = GlobalUnlock(memory);

    let format = FORMATETC {
        cfFormat: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 { hGlobal: memory },
        pUnkForRelease: ManuallyDrop::new(None),
    };
    // `true`: the data object now owns the memory.
    data.SetData(&format, &medium, true)
}

/// The file's icon (or thumbnail) under the cursor.
#[cfg(windows)]
unsafe fn set_preview(
    helper: &windows::Win32::UI::Shell::IDragSourceHelper,
    item: &windows::Win32::UI::Shell::IShellItem,
    data: &windows::Win32::System::Com::IDataObject,
) {
    use windows::core::Interface;
    use windows::Win32::Foundation::{COLORREF, POINT, SIZE};
    use windows::Win32::Graphics::Gdi::DeleteObject;
    use windows::Win32::UI::Shell::{
        IShellItemImageFactory, SHDRAGIMAGE, SIIGBF_BIGGERSIZEOK, SIIGBF_RESIZETOFIT,
    };

    const EDGE: i32 = 64;
    let size = SIZE { cx: EDGE, cy: EDGE };
    let Ok(factory) = item.cast::<IShellItemImageFactory>() else {
        return;
    };
    let Ok(bitmap) = factory.GetImage(size, SIIGBF_RESIZETOFIT | SIIGBF_BIGGERSIZEOK) else {
        return;
    };
    let image = SHDRAGIMAGE {
        sizeDragImage: size,
        ptOffset: POINT {
            x: EDGE / 2,
            y: EDGE - 8,
        },
        hbmpDragImage: bitmap,
        crColorKey: COLORREF(0xFFFF_FFFF),
    };
    // On success the helper owns the bitmap.
    if helper.InitializeFromBitmap(&image, data).is_err() {
        let _ = DeleteObject(bitmap.into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds what would be dragged, without starting a drag.
    #[cfg(windows)]
    #[test]
    fn offers_a_dragged_file_as_a_file_drop() {
        use windows::Win32::System::Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL};
        use windows::Win32::System::Ole::{CF_HDROP, DROPEFFECT_MOVE};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("drag me.txt");
        std::fs::write(&path, "x").unwrap();
        let (_, data, allowed) =
            unsafe { data_object(path.to_str().unwrap(), false) }.expect("data object");
        let hdrop = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        assert!(unsafe { data.QueryGetData(&hdrop) }.is_ok());
        assert_ne!(allowed.0 & DROPEFFECT_MOVE.0, 0);
    }

    #[test]
    fn only_paths_and_store_apps_are_draggable() {
        assert!(is_draggable("C:\\Users\\a\\x.txt"));
        assert!(is_draggable("\\\\server\\share\\x.txt"));
        assert!(is_draggable("shell:AppsFolder\\Some.App!App"));
        assert!(!is_draggable("https://example.com"));
        assert!(!is_draggable("shell:startup"));
        assert!(!is_draggable("x.txt"));
    }
}
