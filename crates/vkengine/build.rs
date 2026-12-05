//! Compiles the WGSL shaders in `src/shaders` to SPIR-V for Vulkan, at build time, with naga: one
//! module for each entry point, `<file>-<entry>.spv`, since the Adreno 740's driver failed to build a
//! pipeline from a module holding several vertex entry points.

use std::{env, fs, path::Path};

fn main() {
    let out = env::var("OUT_DIR").unwrap();
    for entry in fs::read_dir("src/shaders").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "wgsl") {
            continue;
        }
        println!("cargo:rerun-if-changed={}", path.display());
        let source = fs::read_to_string(&path).unwrap();
        let module = naga::front::wgsl::parse_str(&source).unwrap_or_else(|e| panic!("{}", e.emit_to_string_with_path(&source, &path.display().to_string())));
        let info = naga::valid::Validator::new(naga::valid::ValidationFlags::all(), naga::valid::Capabilities::all())
            .validate(&module)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string_with_path(&source, &path.display().to_string())));
        let options = naga::back::spv::Options { lang_version: (1, 3), ..Default::default() };
        let name = path.file_stem().unwrap().to_str().unwrap();
        for entry in &module.entry_points {
            let pipeline = naga::back::spv::PipelineOptions { shader_stage: entry.stage, entry_point: entry.name.clone() };
            let words = naga::back::spv::write_vec(&module, &info, &options, Some(&pipeline)).unwrap();
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            fs::write(Path::new(&out).join(format!("{name}-{}.spv", entry.name)), bytes).unwrap();
        }
    }
    println!("cargo:rerun-if-changed=src/shaders");
}
