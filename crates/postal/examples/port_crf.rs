//! Differential check of the CRF of the port (D52): the C parser prints the features of each token, then
//! the port predicts the labels from these features. The labels must be the same as the labels of C.
//! Usage: `LIBPOSTAL_DATA=<dir> cargo run --release -p postal --example port_crf -- corpus.jsonl`
//! (one JSON string, or an object with `text`, per line).
use std::ffi::{CStr, CString, c_char, c_void};
use std::io::{BufRead, Read, Seek};

#[repr(C)]
struct Response {
    n: usize,
    components: *mut *mut c_char,
    labels: *mut *mut c_char,
}
#[repr(C)]
#[derive(Clone, Copy)]
struct Options {
    language: *mut c_char,
    country: *mut c_char,
}
unsafe extern "C" {
    fn libpostal_get_address_parser_default_options() -> Options;
    fn libpostal_parse_address(address: *mut c_char, options: Options) -> *mut Response;
    fn address_parser_print_features(on: bool) -> bool;
    fn fflush(f: *mut c_void) -> i32;
    fn dup(fd: i32) -> i32;
    fn dup2(a: i32, b: i32) -> i32;
}

fn main() {
    let data = std::env::var("LIBPOSTAL_DATA").expect("LIBPOSTAL_DATA");
    let texts: Vec<String> =
        std::io::BufReader::new(std::fs::File::open(std::env::args().nth(1).unwrap()).unwrap())
            .lines()
            .map(|l| match serde_json::from_str(&l.unwrap()).unwrap() {
                serde_json::Value::String(s) => s,
                v => v["text"].as_str().unwrap_or_default().to_string(),
            })
            .collect();
    postal::setup(&data).unwrap();
    let t0 = std::time::Instant::now();
    let parser = postal::port::Parser::load(std::path::Path::new(&data)).unwrap();
    eprintln!("port model load: {:?}", t0.elapsed());
    let mut out = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(true)
        .open(std::env::temp_dir().join("port_crf.features"))
        .unwrap();
    let (mut same, mut n, mut bypass) = (0, 0, 0);
    for text in &texts {
        let ct = CString::new(text.replace('\0', " ")).unwrap();
        out.set_len(0).unwrap();
        out.rewind().unwrap();
        // SAFETY: stdout is redirected to the file during the C call, then restored.
        let labels: Vec<String> = unsafe {
            fflush(std::ptr::null_mut());
            let saved = dup(1);
            dup2(std::os::fd::AsRawFd::as_raw_fd(&out), 1);
            address_parser_print_features(true);
            let r = libpostal_parse_address(
                ct.as_ptr() as *mut _,
                libpostal_get_address_parser_default_options(),
            );
            fflush(std::ptr::null_mut());
            dup2(saved, 1);
            (0..(*r).n)
                .map(|i| {
                    CStr::from_ptr(*(*r).labels.add(i))
                        .to_string_lossy()
                        .into_owned()
                })
                .collect()
        };
        let mut s = String::new();
        out.rewind().unwrap();
        out.read_to_string(&mut s).unwrap();
        let features: Vec<(Vec<String>, Vec<String>)> = s
            .lines()
            .filter(|l| l.starts_with("{ "))
            .map(|l| {
                let (mut st, mut prev) = (Vec::new(), Vec::new());
                for f in l
                    .trim_start_matches("{ ")
                    .trim_end_matches(" }")
                    .split(", ")
                {
                    match f.strip_prefix("prev tag+") {
                        Some(p) => prev.push(p.to_string()),
                        None => st.push(f.to_string()),
                    }
                }
                (st, prev)
            })
            .collect();
        if features.is_empty() {
            bypass += 1;
            continue;
        }
        let mut ours: Vec<String> = parser
            .crf
            .predict(&features)
            .into_iter()
            .map(|i| parser.crf.classes[i].clone())
            .collect();
        ours.dedup();
        n += 1;
        if ours == labels {
            same += 1;
        } else if n - same <= 10 {
            println!("{text:?}\n  c:    {labels:?}\n  port: {ours:?}");
        }
    }
    println!("{n} texts through the CRF: same labels {same}; {bypass} texts without the CRF");
}
