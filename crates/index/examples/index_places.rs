//! Builds the Index of each Partition from the Places table.
//! Usage: index_places <places dir> <out dir> [langs, default "default"]. `LIMIT=n` indexes only n Places per Partition.

use std::time::Instant;

use model::LicenseFamily;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (places, out) = (
        std::path::Path::new(&args[1]),
        std::path::Path::new(&args[2]),
    );
    let langs: Vec<&str> = args
        .get(3)
        .map_or("default", |s| s.as_str())
        .split(',')
        .collect();
    let limit: u64 = std::env::var("LIMIT")
        .ok()
        .map_or(u64::MAX, |s| s.parse().expect("LIMIT is a number"));
    let t0 = Instant::now();
    // The two Partitions are independent: build them at the same time.
    std::thread::scope(|scope| {
        for (family, name) in [(LicenseFamily::Odbl, "odbl"), (LicenseFamily::Open, "open")] {
            let langs = &langs;
            scope.spawn(move || {
                let t = Instant::now();
                let dir = out.join(name);
                std::fs::create_dir_all(&dir).unwrap();
                let (index, mut writer) = index::create(&dir, langs).unwrap();
                let schema = index.schema();
                // `exp` `e4`, `e4r`: the Places go to `docs.bin`, the Index keeps their reference.
                let mut docs = schema.get_field("doc_ref").ok().map(|f| (f, index::exp::DocsWriter::create(&dir).unwrap()));
                let mut n = 0u64;
                let mut err = None;
                let _ = places::read(&places::file(places, family), family, |p| {
                    if n < limit && err.is_none() {
                        let mut d = index::document(&schema, &p);
                        if let Some((f, w)) = &mut docs {
                            d.add_u64(*f, w.push(&index::exp::Bin::new(&p)).unwrap());
                        }
                        if let Err(e) = writer.add_document(d) {
                            err = Some(e);
                        }
                        n += 1;
                    }
                })
                .unwrap();
                if let Some(e) = err {
                    panic!("{e}");
                }
                writer.commit().unwrap();
                index::merge(&index, writer).unwrap();
                if let Some((_, w)) = docs {
                    w.finish().unwrap();
                    index::exp::install(&index, &dir).unwrap();
                }
                let size: u64 = std::fs::read_dir(&dir)
                    .unwrap()
                    .map(|e| e.unwrap().metadata().unwrap().len())
                    .sum();
                println!(
                    "{name}: {n} Places in {:.1?}, {} MiB",
                    t.elapsed(),
                    size >> 20
                );
            });
        }
    });
    println!("total: {:.1?}", t0.elapsed());
}
