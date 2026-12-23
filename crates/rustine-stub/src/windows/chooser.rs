//! Boîte de dialogue standard, dans son propre fil : la fenêtre du patch reste vivante.

use super::{text_at, wide};
use crate::{Choice, Pick};
use rustine_core::msg;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null_mut, with_exposed_provenance_mut};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use windows_sys::Win32::System::Com::*;
use windows_sys::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::core::{GUID, HRESULT};

#[derive(Default)]
pub struct Chooser {
    owner: isize,
    answer: Option<Receiver<Choice>>,
}

impl Chooser {
    /// `owner` : la fenêtre bloquée pendant le choix.
    pub fn new(owner: isize) -> Self {
        Self { owner, answer: None }
    }
    /// `name` : fichier proposé ou filtre ; pour un dossier, le titre.
    pub fn open(&mut self, what: Pick, name: &str, dir: &Path) {
        let (out, answer) = channel();
        let (owner, name, dir) = (self.owner, name.to_string(), dir.to_path_buf());
        std::thread::spawn(move || {
            let chosen = unsafe { choose(owner, what, &name, dir) };
            let _ = out.send(chosen.map_or(Choice::Cancelled, Choice::Chosen));
        });
        self.answer = Some(answer)
    }
    /// `None` : l'utilisateur choisit encore.
    pub fn poll(&mut self) -> Option<Choice> {
        let choice = match self.answer.as_ref().map(|a| a.try_recv()) {
            Some(Ok(c)) => c,
            Some(Err(TryRecvError::Empty)) => return None,
            _ => Choice::Cancelled,
        };
        self.answer = None;
        Some(choice)
    }
    /// La réponse ne sera pas lue.
    pub fn cancel(&mut self) {
        self.answer = None
    }
}

/// Objet COM : un pointeur vers sa table de fonctions, numérotées dans l'ordre de l'interface.
struct Object(*mut c_void);
macro_rules! call {
    ($o:expr, $n:literal, $($t:ty = $v:expr),*) => {{
        let table = *$o.0.cast::<*const usize>();
        let f: unsafe extern "system" fn(*mut c_void $(, $t)*) -> HRESULT = std::mem::transmute(*table.add($n));
        f($o.0 $(, $v)*) >= 0
    }};
}
impl Drop for Object {
    fn drop(&mut self) {
        if !self.0.is_null() {
            let _ = unsafe { call!(self, 2,) }; // Release
        }
    }
}

const DIALOG: GUID = GUID::from_u128(0x42f85136_db7e_439c_85f1_e4075d135fc8); // IFileDialog
const ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe); // IShellItem

unsafe fn choose(owner: isize, what: Pick, name: &str, dir: PathBuf) -> Option<String> {
    unsafe {
        let started = CoInitializeEx(null_mut(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32) >= 0;
        let chosen = ask(with_exposed_provenance_mut(owner as usize), what, name, dir);
        if started {
            CoUninitialize()
        }
        chosen
    }
}
unsafe fn ask(owner: *mut c_void, what: Pick, name: &str, dir: PathBuf) -> Option<String> {
    unsafe {
        let mut d = Object(null_mut());
        let class = if what == Pick::Save { &FileSaveDialog } else { &FileOpenDialog };
        if CoCreateInstance(class, null_mut(), CLSCTX_INPROC_SERVER, &DIALOG, &mut d.0) < 0 {
            return None;
        }
        let mut options = 0u32;
        let _ = call!(d, 10, *mut u32 = &mut options); // GetOptions
        let wanted = match what {
            Pick::Folder => FOS_PICKFOLDERS | FOS_PATHMUSTEXIST,
            Pick::File => FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST,
            Pick::Save => FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST,
        };
        let _ = call!(d, 9, u32 = options | wanted | FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR); // SetOptions
        let wild = name.contains(['*', '?']);
        let title = match what {
            Pick::Folder => name.into(),
            Pick::Save => msg!("Export {1}", name),
            Pick::File => msg!("Select {1}", name),
        };
        let _ = call!(d, 17, *const u16 = wide(title).as_ptr()); // SetTitle
        if what != Pick::Folder {
            let (name, all) = (wide(name), wide("*.*"));
            let filters = [
                COMDLG_FILTERSPEC { pszName: name.as_ptr(), pszSpec: if wild { name.as_ptr() } else { all.as_ptr() } },
                COMDLG_FILTERSPEC { pszName: all.as_ptr(), pszSpec: all.as_ptr() },
            ];
            let _ = call!(d, 4, u32 = 2, *const COMDLG_FILTERSPEC = filters.as_ptr()); // SetFileTypes
            if !wild {
                let _ = call!(d, 15, *const u16 = name.as_ptr()); // SetFileName
            }
        }
        let mut start = Object(null_mut());
        if SHCreateItemFromParsingName(wide(dir).as_ptr(), null_mut(), &ITEM, &mut start.0) >= 0 {
            // SetFolder pour un fichier, SetDefaultFolder pour un dossier : garde alors le dernier choisi.
            if what == Pick::Folder {
                call!(d, 11, *mut c_void = start.0)
            } else {
                call!(d, 12, *mut c_void = start.0)
            };
        }
        let mut item = Object(null_mut());
        if !call!(d, 3, *mut c_void = owner) || !call!(d, 20, *mut *mut c_void = &mut item.0) {
            return None; // Show, GetResult
        }
        let mut path: *mut u16 = null_mut();
        let ok = call!(item, 5, i32 = SIGDN_FILESYSPATH, *mut *mut u16 = &mut path); // GetDisplayName
        let text = text_at(path);
        CoTaskMemFree(path.cast());
        (ok && !text.is_empty()).then_some(text)
    }
}
