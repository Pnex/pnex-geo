//! libpostal through FFI (D9): the address parser only. The model folder is loaded one time per process.

pub mod port;

use std::ffi::{CStr, CString, c_char};
use std::sync::{Mutex, OnceLock};

#[repr(C)]
struct Response {
    num_components: usize,
    components: *mut *mut c_char,
    labels: *mut *mut c_char,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Options {
    language: *mut c_char,
    country: *mut c_char,
}

#[cfg(not(postal_absent))]
unsafe extern "C" {
    fn libpostal_setup_datadir(datadir: *mut c_char) -> bool;
    fn libpostal_setup_parser_datadir(datadir: *mut c_char) -> bool;
    fn libpostal_get_address_parser_default_options() -> Options;
    fn libpostal_parse_address(address: *mut c_char, options: Options) -> *mut Response;
    fn libpostal_address_parser_response_destroy(r: *mut Response);
}

/// Stubs when the build has no `libpostal.a`: `setup` fails, so `parse` is never called.
#[cfg(postal_absent)]
mod absent {
    use super::{Options, Response, c_char};
    pub unsafe fn libpostal_setup_datadir(_: *mut c_char) -> bool {
        false
    }
    pub unsafe fn libpostal_setup_parser_datadir(_: *mut c_char) -> bool {
        false
    }
    pub unsafe fn libpostal_get_address_parser_default_options() -> Options {
        Options {
            language: std::ptr::null_mut(),
            country: std::ptr::null_mut(),
        }
    }
    pub unsafe fn libpostal_parse_address(_: *mut c_char, _: Options) -> *mut Response {
        std::ptr::null_mut()
    }
    pub unsafe fn libpostal_address_parser_response_destroy(_: *mut Response) {}
}
#[cfg(postal_absent)]
use absent::*;

/// The loaded model. shortcut: one call at a time (a Mutex); measure whether parallel calls are safe before removing it.
static PARSER: OnceLock<Mutex<()>> = OnceLock::new();

/// Loads the model of `datadir` (the folder with `address_parser/`). Later calls change nothing.
pub fn setup(datadir: &str) -> Result<(), String> {
    // Two loads at the same time crash libpostal.
    static LOADING: Mutex<()> = Mutex::new(());
    let _loading = LOADING.lock().map_err(|e| e.to_string())?;
    if PARSER.get().is_some() {
        return Ok(());
    }
    let dir = CString::new(datadir).map_err(|e| e.to_string())?;
    // SAFETY: the C strings live during the calls; libpostal copies the path.
    let ok = unsafe {
        libpostal_setup_datadir(dir.as_ptr() as *mut _)
            && libpostal_setup_parser_datadir(dir.as_ptr() as *mut _)
    };
    if !ok {
        return Err(format!("libpostal: no model in {datadir}"));
    }
    let _ = PARSER.set(Mutex::new(()));
    Ok(())
}

/// The model is loaded.
pub fn ready() -> bool {
    PARSER.get().is_some()
}

/// `libpostal_parse_address` with the default options: the (label, value) pairs in the order of the text.
/// Gives `None` before `setup`.
pub fn parse(text: &str) -> Option<Vec<(String, String)>> {
    let lock = PARSER.get()?.lock().ok()?;
    let text = CString::new(text.replace('\0', " ")).ok()?;
    // SAFETY: `setup` loaded the model; the response is read and then destroyed under the lock.
    unsafe {
        let r = libpostal_parse_address(
            text.as_ptr() as *mut _,
            libpostal_get_address_parser_default_options(),
        );
        if r.is_null() {
            return Some(Vec::new());
        }
        let n = (*r).num_components;
        let s = |p: *mut *mut c_char, i: usize| {
            CStr::from_ptr(*p.add(i)).to_string_lossy().into_owned()
        };
        let out = (0..n)
            .map(|i| (s((*r).labels, i), s((*r).components, i)))
            .collect();
        libpostal_address_parser_response_destroy(r);
        drop(lock);
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    /// Needs the model: `LIBPOSTAL_DATA=<folder> cargo test -p postal`.
    #[test]
    fn parses_a_belgian_address() {
        let Ok(dir) = std::env::var("LIBPOSTAL_DATA") else {
            return;
        };
        super::setup(&dir).unwrap();
        let p = super::parse("Rue de la Loi 16, 1000 Bruxelles").unwrap();
        assert!(
            p.contains(&("road".into(), "rue de la loi".into())),
            "{p:?}"
        );
        assert!(p.contains(&("house_number".into(), "16".into())), "{p:?}");
        assert!(p.contains(&("postcode".into(), "1000".into())), "{p:?}");
    }
}
