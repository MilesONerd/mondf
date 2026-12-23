//! Prints BLAKE3 sums of release binaries without an external tool.

fn main() -> std::io::Result<()> {
    for path in std::env::args().skip(1) {
        let hash = mondf_state::encode(mondf_state::hash_file(path.as_ref())?);
        println!("{}  {path}", hash.trim_start_matches("blake3:"));
    }
    Ok(())
}
