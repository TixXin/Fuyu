use std::{env, error::Error, path::PathBuf};

use wasm_opt::{Feature, OptimizationOptions};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);
    let input = PathBuf::from(args.next().ok_or("missing input")?);
    let output = PathBuf::from(args.next().ok_or("missing output")?);
    let mut options = OptimizationOptions::new_optimize_for_size_aggressively();
    for feature in [
        Feature::BulkMemory,
        Feature::BulkMemoryOpt,
        Feature::CallIndirectOverlong,
        Feature::ExtendedConst,
        Feature::Multivalue,
        Feature::ReferenceTypes,
        Feature::TruncSat,
    ] {
        options.enable_feature(feature);
    }
    options.set_converge().run(input, output)?;
    Ok(())
}
