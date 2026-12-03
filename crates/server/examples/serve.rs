//! Serves the Pelias routes from the Index of each Partition.
//! Usage: serve <index dir> <importPlace> <wof.db>... `GEO_ADDR` sets the address (default 127.0.0.1:4001).

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let dir = std::path::Path::new(&args[1]);
    let t = std::time::Instant::now();
    let translations = ingest::wof::names(&args[3..], &[args[2].parse().unwrap()]).unwrap();
    let import_place = [args[2].parse().unwrap()];
    let admin = admin::AdminIndex::new(ingest::wof::admin_areas(&args[3..], &import_place).unwrap());
    let data = server::Data::open(&[dir.join("odbl"), dir.join("open")], translations, admin).unwrap();
    let addr = std::env::var("GEO_ADDR").unwrap_or("127.0.0.1:4001".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.unwrap();
    eprintln!("ready on {addr} in {:.1?}", t.elapsed());
    axum::serve(listener, server::router(data)).await.unwrap();
}
