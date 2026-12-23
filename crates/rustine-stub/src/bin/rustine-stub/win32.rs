//! La fenêtre a son propre fil : le dessin continue pendant qu'on la déplace ou qu'une boîte de dialogue est ouverte.

use super::{Event, Look};
use rustine_stub::system::wide;
use std::ptr::{null, null_mut, with_exposed_provenance_mut};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

type Pixels = Arc<Mutex<Vec<u32>>>;

pub struct Window {
    handle: isize,
    events: Receiver<Event>,
    pixels: Pixels,
    thread: Option<JoinHandle<()>>,
}

/// Propre au fil de la fenêtre.
struct State {
    width: i32,
    height: i32,
    drag: RECT,
    tracking: bool,
    events: Sender<Event>,
    pixels: Pixels,
}

const DESTROY: u32 = WM_APP;

unsafe extern "system" fn procedure(h: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        let state = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut State;
        let Some(s) = state.as_mut() else { return DefWindowProcW(h, message, w, l) };
        let (x, y) = (i32::from(l as i16), i32::from((l >> 16) as i16));
        let send = |e| {
            let _ = s.events.send(e);
        };
        match message {
            WM_CLOSE => send(Event::Close),
            WM_ERASEBKGND => return 1,
            WM_NCHITTEST => {
                // Sans bordure : la zone de titre dessinée se comporte comme une vraie barre.
                let mut p = POINT { x, y };
                ScreenToClient(h, &mut p);
                return if PtInRect(&s.drag, p) != 0 { HTCAPTION } else { HTCLIENT } as LRESULT;
            }
            WM_PAINT => {
                let mut p = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut p);
                let pixels = s.pixels.lock().unwrap();
                if pixels.len() == (s.width * s.height) as usize {
                    let header = BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: s.width,
                        biHeight: -s.height, // de haut en bas
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB,
                        ..Default::default()
                    };
                    let info = BITMAPINFO { bmiHeader: header, ..Default::default() };
                    let (w, h) = (s.width as u32, s.height as u32);
                    SetDIBitsToDevice(dc, 0, 0, w, h, 0, 0, 0, h, pixels.as_ptr().cast(), &info, DIB_RGB_COLORS);
                }
                drop(pixels);
                EndPaint(h, &p);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                send(Event::Down(x, y))
            }
            WM_LBUTTONUP => {
                ReleaseCapture();
                send(Event::Up(x, y))
            }
            WM_MOUSEMOVE => {
                if !s.tracking {
                    let mut t =
                        TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                    TrackMouseEvent(&mut t);
                    s.tracking = true
                }
                send(Event::Move(x, y))
            }
            WM_MOUSELEAVE => {
                s.tracking = false;
                send(Event::Leave)
            }
            WM_MOUSEWHEEL => send(Event::Wheel(if (w >> 16) as i16 > 0 { 1 } else { -1 })),
            WM_CHAR => char::from_u32(w as u32).into_iter().for_each(|c| send(Event::Text(c))),
            DESTROY => {
                DestroyWindow(h);
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(h, message, w, l),
        }
        0
    }
}

/// Crée la fenêtre, annonce son adresse (0 : échec), et traite ses messages jusqu'à la fin.
unsafe fn run(title: String, mut state: State, ready: Sender<isize>) {
    unsafe {
        let instance = GetModuleHandleW(null());
        let icon = LoadIconW(instance, std::ptr::without_provenance(1)); // resources/stub.rc
        let class = wide("RustinePatch");
        let c = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: if icon.is_null() { LoadIconW(null_mut(), IDI_APPLICATION) } else { icon },
            lpszClassName: class.as_ptr(),
            ..Default::default()
        };
        RegisterClassW(&c);
        let (w, h) = (state.width, state.height);
        let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w).max(0) / 2, (GetSystemMetrics(SM_CYSCREEN) - h).max(0) / 2);
        let style = WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX; // sans bordure, réductible
        let title = wide(title);
        let window = CreateWindowExW(0, class.as_ptr(), title.as_ptr(), style, x, y, w, h, null_mut(), null_mut(), instance, null());
        let _ = ready.send(window as isize);
        if window.is_null() {
            return;
        }
        SetWindowLongPtrW(window, GWLP_USERDATA, (&raw mut state) as isize);
        ShowWindow(window, SW_SHOWNORMAL);
        let mut m = MSG::default();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

impl Window {
    pub fn open(look: &Look) -> Option<Self> {
        let ((send, events), (ready, opened)) = (channel(), channel());
        let pixels = Pixels::default();
        let drag = RECT { left: 0, top: 0, right: look.drag.0, bottom: look.drag.1 };
        let state = State { width: look.width, height: look.height, drag, tracking: false, events: send, pixels: pixels.clone() };
        let title = look.title.to_string();
        let thread = std::thread::spawn(move || unsafe { run(title, state, ready) });
        let handle = opened.recv().ok().filter(|&h| h != 0)?;
        Some(Self { handle, events, pixels, thread: Some(thread) })
    }
    fn hwnd(&self) -> HWND {
        with_exposed_provenance_mut(self.handle as usize)
    }
    /// Fenêtre à qui rattacher les boîtes de dialogue.
    pub fn owner(&self) -> isize {
        self.handle
    }
    pub fn minimize(&self) {
        unsafe { ShowWindow(self.hwnd(), SW_MINIMIZE) };
    }

    pub fn set_clipboard(&mut self, text: &str) -> bool {
        let text = wide(text.replace('\n', "\r\n"));
        unsafe {
            if OpenClipboard(self.hwnd()) == 0 {
                return false;
            }
            let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
            let p = if memory.is_null() { null_mut() } else { GlobalLock(memory) };
            let mut ok = false;
            if !p.is_null() {
                p.cast::<u16>().copy_from_nonoverlapping(text.as_ptr(), text.len());
                GlobalUnlock(memory);
                ok = EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT.into(), memory).is_null()
            }
            if !ok && !memory.is_null() {
                GlobalFree(memory); // sinon, elle appartient à Windows
            }
            CloseClipboard();
            ok
        }
    }

    pub fn poll(&mut self, out: &mut Vec<Event>) -> bool {
        loop {
            match self.events.try_recv() {
                Ok(e) => out.push(e),
                Err(e) => return e == TryRecvError::Empty,
            }
        }
    }

    pub fn present(&mut self, pixels: &[u32]) {
        let mut shared = self.pixels.lock().unwrap();
        shared.clear();
        shared.extend_from_slice(pixels);
        drop(shared);
        unsafe { InvalidateRect(self.hwnd(), null(), 0) };
    }
}
impl Drop for Window {
    fn drop(&mut self) {
        unsafe { PostMessageW(self.hwnd(), DESTROY, 0, 0) };
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
