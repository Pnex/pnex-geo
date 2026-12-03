//! Parallel helpers. The results keep the input order, so a Build gives the same files each time.

use std::path::Path;

use osmpbf::{BlobDecode, BlobReader, PrimitiveBlock};
use rayon::prelude::*;

/// Applies `f` to each data block of a PBF on all the cores. The results are in file order.
pub fn pbf_blocks<T: Send>(path: &Path, f: impl Fn(&PrimitiveBlock) -> T + Sync) -> Result<Vec<T>, osmpbf::Error> {
    let mut out: Vec<(usize, T)> = BlobReader::from_path(path)?
        .enumerate()
        .par_bridge()
        .filter_map(|(i, blob)| {
            let blob = match blob {
                Ok(b) => b,
                Err(e) => return Some(Err(e)),
            };
            match blob.decode() {
                Ok(BlobDecode::OsmData(block)) => Some(Ok((i, f(&block)))),
                Ok(_) => None,
                Err(e) => Some(Err(e)),
            }
        })
        .collect::<Result<_, _>>()?;
    out.sort_unstable_by_key(|(i, _)| *i);
    Ok(out.into_iter().map(|(_, t)| t).collect())
}

/// Number of items that one parallel batch holds in memory.
pub const BATCH: usize = 1 << 16;

/// Maps the items in batches on all the cores, then gives the results to `emit` in order.
pub fn ordered<I: Send, O: Send>(
    items: impl Iterator<Item = I> + Send,
    map: impl Fn(I) -> O + Sync,
    mut emit: impl FnMut(O) + Send,
) {
    let mut items = items.peekable();
    while items.peek().is_some() {
        let batch: Vec<I> = items.by_ref().take(BATCH).collect();
        let out: Vec<O> = batch.into_par_iter().map(&map).collect();
        out.into_iter().for_each(&mut emit);
    }
}
