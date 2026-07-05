//! Exports the frozen schemas to `contracts/schemas/*.schema.json`.
//!
//! Run from the repo root: `cargo run -p cc-contracts --bin export-schemas`.
//! CI runs this and fails if the checked-in schemas drift (see ci/).

use std::path::PathBuf;

use cc_contracts::sync::SyncMeta;
use cc_contracts::{CcError, Event, Profile};

fn main() -> std::io::Result<()> {
    // Resolve <repo>/contracts/schemas relative to this crate.
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../contracts/schemas")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("contracts/schemas"));
    std::fs::create_dir_all(&out)?;

    write(&out, "profile.schema.json", &schemars::schema_for!(Profile))?;
    write(&out, "event.schema.json", &schemars::schema_for!(Event))?;
    write(&out, "error.schema.json", &schemars::schema_for!(CcError))?;
    write(&out, "sync.schema.json", &schemars::schema_for!(SyncMeta))?;

    println!("schemas written to {}", out.display());
    Ok(())
}

fn write(
    dir: &std::path::Path,
    name: &str,
    schema: &schemars::schema::RootSchema,
) -> std::io::Result<()> {
    let json = serde_json::to_string_pretty(schema).expect("serialize schema");
    std::fs::write(dir.join(name), json + "\n")
}
