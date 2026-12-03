use std::cell::RefCell;
use std::ptr::null_mut;
use std::time::{Duration, SystemTime};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::clipboard;
use crate::gdip::{Bitmap, RectI};
use crate::ui;

pub const MAX: usize = 10;

pub struct Clip {
    pub text: Option<String>,
    pub image: Option<Bitmap>,
    pub thumb: Option<Bitmap>,
    pub hash: i64,
    pub at: SystemTime,
}

impl Clip {
    pub fn from_text(text: String) -> Self {
        Self {
            text: Some(text),
            image: None,
            thumb: None,
            hash: 0,
            at: SystemTime::now(),
        }
    }

    pub fn from_image(image: Bitmap) -> Self {
        Self {
            text: None,
            image: Some(image),
            thumb: None,
            hash: 0,
            at: SystemTime::now(),
        }
    }

    pub fn hash_of(b: &Bitmap) -> i64 {
        let w = b.width();
        let h = b.height();
        let Some(mut d) = b.lock_read_argb(RectI::new(0, 0, w, h)) else {
            return 0;
        };
        let mut hash: i64 = (14695981039346656037u64 as i64) ^ (w as i64) ^ ((h as i64) << 32);
        let stride = d.stride as isize;
        for y in 0..h {
            let row = unsafe { d.scan0.offset((y as isize) * stride) as *const i32 };
            for x in 0..w {
                let p = unsafe { *row.add(x as usize) } as i64;
                hash = (hash ^ p).wrapping_mul(1099511628211i64);
            }
        }
        b.unlock(&mut d);
        hash
    }
}

struct HistoryState {
    items: Vec<Clip>,
    own_seq: u32,
    settle_timer: usize,
}

thread_local! {
    static HISTORY: RefCell<HistoryState> = const {
        RefCell::new(HistoryState {
            items: Vec::new(),
            own_seq: 0,
            settle_timer: 0,
        })
    };
}

unsafe extern "system" fn settle_timer_proc(_hwnd: HWND, _msg: u32, id: usize, _time: u32) {
    KillTimer(null_mut(), id);
    HISTORY.with(|h| {
        let mut st = h.borrow_mut();
        if st.settle_timer == id {
            st.settle_timer = 0;
        }
    });
    capture();
}

pub fn changed() {
    HISTORY.with(|h| {
        let mut st = h.borrow_mut();
        if st.settle_timer != 0 {
            unsafe { KillTimer(null_mut(), st.settle_timer) };
            st.settle_timer = 0;
        }
        st.settle_timer = unsafe { SetTimer(null_mut(), 0, 120, Some(settle_timer_proc)) };
    });
}

pub fn capture() {
    let own_seq = HISTORY.with(|h| h.borrow().own_seq);
    if clipboard::sequence_number() == own_seq && own_seq != 0 {
        return;
    }
    if clipboard::contains_text() {
        if let Some(t) = clipboard::get_text() {
            if !t.trim().is_empty() {
                add(Clip::from_text(t));
            }
        }
    } else if clipboard::contains_image() {
        if let Some(img) = clipboard::get_image() {
            add(Clip::from_image(img));
        }
    }
}

pub fn add(mut c: Clip) {
    HISTORY.with(|h| {
        let mut st = h.borrow_mut();
        if let Some(ref img) = c.image {
            c.hash = Clip::hash_of(img);
            if let Some(pos) = st.items.iter().position(|x| x.image.is_some() && x.hash == c.hash) {
                let mut same = st.items.remove(pos);
                same.at = SystemTime::now();
                c = same;
            } else {
                c.thumb = ui::fit(img, ui::px(56.0), ui::px(40.0));
            }
        } else {
            st.items.retain(|x| x.text != c.text);
        }
        st.items.insert(0, c);
        while st.items.len() > MAX {
            st.items.pop();
        }
    });
}

pub fn use_item(idx: usize) -> Option<(Option<Bitmap>, String, bool)> {
    let (img_clone, txt_clone, sub, editable) = HISTORY.with(|h| {
        let mut st = h.borrow_mut();
        if idx >= st.items.len() {
            return None;
        }
        let mut c = st.items.remove(idx);
        c.at = SystemTime::now();
        let res = if let Some(ref img) = c.image {
            let sub = format!("{} × {}", img.width(), img.height());
            (img.clone_argb(), None, sub, true)
        } else {
            let t = c.text.clone().unwrap_or_default();
            let sub = ui::one_line(&t, 40);
            (None, Some(t), sub, false)
        };
        st.items.insert(0, c);
        Some(res)
    })?;

    if let Some(ref img) = img_clone {
        clipboard::set_image(img);
    } else if let Some(ref txt) = txt_clone {
        clipboard::set_text(txt);
    }

    let seq = clipboard::sequence_number();
    HISTORY.with(|h| h.borrow_mut().own_seq = seq);
    Some((img_clone, sub, editable))
}

pub fn clear() {
    HISTORY.with(|h| {
        let mut st = h.borrow_mut();
        if st.settle_timer != 0 {
            unsafe { KillTimer(null_mut(), st.settle_timer) };
            st.settle_timer = 0;
        }
        st.items.clear();
    });
}

pub fn count() -> usize {
    HISTORY.with(|h| h.borrow().items.len())
}

pub fn first_text() -> Option<String> {
    HISTORY.with(|h| h.borrow().items.first().and_then(|c| c.text.clone()))
}

pub fn with_items<R>(f: impl FnOnce(&[Clip]) -> R) -> R {
    HISTORY.with(|h| f(&h.borrow().items))
}

pub fn ago(t: SystemTime) -> String {
    let d: Duration = SystemTime::now().duration_since(t).unwrap_or_default();
    let secs = d.as_secs();
    if secs < 60 {
        ui::t("now", "şimdi").to_string()
    } else if secs < 3600 {
        format!("{}{}", secs / 60, ui::t(" min", " dk"))
    } else if secs < 86400 {
        format!("{}{}", secs / 3600, ui::t(" h", " sa"))
    } else {
        format!("{}{}", secs / 86400, ui::t(" d", " g"))
    }
}
