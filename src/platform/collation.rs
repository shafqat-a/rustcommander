//! Panel text ordering selected in System settings. File lookup and mask case rules are separate.
use std::{borrow::Cow, cmp::Ordering};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Method {
    Ordinal,
    Invariant,
    Linguistic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextOrder {
    method: Method,
    numeric: bool,
    case_sensitive: bool,
}

impl Default for TextOrder {
    // Standalone FileList callers retain the platform's original name ordering.
    fn default() -> Self {
        Self::new(0, false, super::fs::names_case_sensitive())
    }
}

impl TextOrder {
    pub fn new(method: i64, numeric: bool, case_sensitive: bool) -> Self {
        let method = match method.clamp(0, 2) {
            0 => Method::Ordinal,
            1 => Method::Invariant,
            _ => Method::Linguistic,
        };
        Self {
            method,
            numeric,
            case_sensitive,
        }
    }

    pub fn compare(self, a: &str, b: &str) -> Ordering {
        if a == b {
            return Ordering::Equal;
        }
        fn fold(s: &str, case_sensitive: bool) -> Cow<'_, str> {
            if case_sensitive {
                Cow::Borrowed(s)
            } else {
                Cow::Owned(s.to_uppercase())
            }
        }
        let a = fold(a, self.case_sensitive);
        let b = fold(b, self.case_sensitive);
        if self.numeric {
            self.compare_numeric(&a, &b)
        } else {
            self.compare_text(&a, &b)
        }
    }

    fn compare_text(self, a: &str, b: &str) -> Ordering {
        if a == b {
            return Ordering::Equal;
        }
        #[cfg(target_os = "linux")]
        if self.method != Method::Ordinal {
            if let Some(order) = linux::compare(a, b, self.method) {
                return order;
            }
        }
        a.encode_utf16().cmp(b.encode_utf16())
    }

    fn compare_numeric(self, mut a: &str, mut b: &str) -> Ordering {
        loop {
            let (ap, an, ar) = split_number(a);
            let (bp, bn, br) = split_number(b);
            if an.is_empty() && bn.is_empty() {
                return self.compare_text(ap, bp);
            }
            if ap != bp || an.is_empty() != bn.is_empty() {
                // Keep the digit's place relative to punctuation in the current collation.
                let prefix = |p: &str, n: &str| {
                    if n.is_empty() {
                        p.to_owned()
                    } else {
                        format!("{p}0")
                    }
                };
                let prefix_order = self
                    .compare_text(&prefix(ap, an), &prefix(bp, bn))
                    .then_with(|| an.is_empty().cmp(&bn.is_empty()));
                if prefix_order != Ordering::Equal {
                    return prefix_order;
                }
            }
            let av = an.trim_start_matches('0');
            let bv = bn.trim_start_matches('0');
            // Compare significant lengths before digits, avoiding integer overflow.
            // Far orders the longer leading-zero run first for equal numbers.
            let order = av
                .len()
                .cmp(&bv.len())
                .then_with(|| av.cmp(bv))
                .then_with(|| bn.len().cmp(&an.len()));
            if order != Ordering::Equal {
                return order;
            }
            a = ar;
            b = br;
        }
    }
}

fn split_number(s: &str) -> (&str, &str, &str) {
    let start = s
        .bytes()
        .position(|c| c.is_ascii_digit())
        .unwrap_or(s.len());
    let (text, tail) = s.split_at(start);
    let end = tail.bytes().take_while(u8::is_ascii_digit).count();
    let (number, rest) = tail.split_at(end);
    (text, number, rest)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::Method;
    use std::{
        cmp::Ordering,
        ffi::{CStr, CString},
        ptr,
    };

    unsafe extern "C" {
        fn strcoll_l(
            a: *const libc::c_char,
            b: *const libc::c_char,
            locale: libc::locale_t,
        ) -> libc::c_int;
    }

    struct Locale(libc::locale_t);
    impl Locale {
        fn new(name: &CStr) -> Option<Self> {
            // Each sorter thread owns its locale objects. Never change the process locale.
            let handle =
                unsafe { libc::newlocale(libc::LC_COLLATE_MASK, name.as_ptr(), ptr::null_mut()) };
            (!handle.is_null()).then(|| Self(handle))
        }
        fn compare(&self, a: &str, b: &str) -> Ordering {
            // Provider descriptions may contain NUL. Compare successive C-string segments.
            let (mut a, mut b) = (a.split('\0'), b.split('\0'));
            loop {
                match (a.next(), b.next()) {
                    (Some(x), Some(y)) if x == y => {}
                    (Some(x), Some(y)) => {
                        let x = CString::new(x).expect("NUL-free segment");
                        let y = CString::new(y).expect("NUL-free segment");
                        let order = unsafe { strcoll_l(x.as_ptr(), y.as_ptr(), self.0) }.cmp(&0);
                        if order != Ordering::Equal {
                            return order;
                        }
                    }
                    (x, y) => return x.is_some().cmp(&y.is_some()),
                }
            }
        }
    }
    impl Drop for Locale {
        fn drop(&mut self) {
            unsafe { libc::freelocale(self.0) }
        }
    }

    thread_local! {
        static INVARIANT: Option<Locale> = Locale::new(c"en_US.UTF-8");
        static LINGUISTIC: Option<Locale> = Locale::new(c"");
    }

    pub(super) fn compare(a: &str, b: &str, method: Method) -> Option<Ordering> {
        let locale = match method {
            Method::Invariant => &INVARIANT,
            Method::Linguistic => &LINGUISTIC,
            Method::Ordinal => return None,
        };
        locale.with(|loc| loc.as_ref().map(|l| l.compare(a, b)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ordinal_order_uses_utf16_case_and_unbounded_decimal_runs() {
        use Ordering::*;
        let exact = TextOrder::new(0, true, true);
        for (a, b) in [
            ("f!", "f1"),
            ("a9z", "a10a"),
            ("a001", "a01"),
            ("a00", "a0"),
            ("a", "a0"),
            ("a000z", "a0a"),
            ("A", "a"),
            ("\u{10000}", "\u{E000}"),
            ("x9000000000000000000000", "x10000000000000000000000"),
        ] {
            assert_eq!(exact.compare(a, b), Less, "{a:?}, {b:?}");
            assert_eq!(exact.compare(b, a), Greater);
        }
        assert_eq!(TextOrder::new(0, false, false).compare("ä", "Ä"), Equal);
        assert_eq!(TextOrder::new(0, false, true).compare("f10", "f2"), Less);
    }
}
