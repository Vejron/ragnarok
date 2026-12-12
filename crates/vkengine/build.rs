//! Compiles the WGSL shaders in `src/shaders` to SPIR-V for Vulkan, at build time, with naga: one
//! module for each entry point, `<file>-<entry>.spv`, since the Adreno 740's driver failed to build a
//! pipeline from a module holding several vertex entry points. A fragment shader's floats are marked
//! for half precision where that is safe (`relaxed`), which naga does not do: the headset's GPU
//! works half floats out faster.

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
            // `VK_PRECISE=1` leaves every float whole, to measure what the half ones save.
            let words = if entry.stage == naga::ShaderStage::Fragment && env::var("VK_PRECISE").is_err() { relaxed(&words) } else { words };
            let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
            fs::write(Path::new(&out).join(format!("{name}-{}.spv", entry.name)), bytes).unwrap();
        }
    }
    println!("cargo:rerun-if-changed=src/shaders");
    println!("cargo:rerun-if-env-changed=VK_PRECISE");
}

/// The SPIR-V module `words` with the 32-bit floats its functions work out marked `RelaxedPrecision`
/// (GLSL's `mediump`: the GPU may keep them in 16 bits), but for those that something needing every
/// bit is made from, however far back: a place in a texture, a depth compared, a float cut to its
/// whole or its fraction or made an integer (the hashes), an angle, an exponent, a length, a dot
/// product or a slope across the screen. A half float holds three digits and nothing past 65,504, so
/// metres, texture coordinates and hashes stay whole, and what is left is the arithmetic of colours
/// and light. A value is followed through variables, and into and out of the functions called.
fn relaxed(words: &[u32]) -> Vec<u32> {
    use std::collections::{HashMap, HashSet};
    // The ids of every type, and of those that are 32-bit floats or vectors and matrices of them.
    let (mut types, mut floats) = (HashSet::new(), HashSet::new());
    // What each value is made from; each function's parameters and what it returns; each call.
    let mut needs: HashMap<u32, Vec<u32>> = HashMap::new();
    let (mut params, mut returns): (HashMap<u32, Vec<u32>>, HashMap<u32, Vec<u32>>) = (HashMap::new(), HashMap::new());
    // The values that need every bit, and every float a function works out.
    let (mut calls, mut exact, mut worked) = (Vec::new(), Vec::new(), Vec::new());
    let (mut at, mut first_type, mut function) = (5, None, None);
    while at < words.len() {
        let (count, op) = ((words[at] >> 16) as usize, words[at] & 0xffff);
        let w = &words[at..at + count];
        if (19..=33).contains(&op) {
            types.insert(w[1]);
            first_type = first_type.or(Some(at));
        }
        match (op, function) {
            // OpTypeFloat, OpTypeVector and OpTypeMatrix; OpFunction and OpFunctionEnd; OpStore and OpReturnValue.
            (22, _) if w[2] == 32 => drop(floats.insert(w[1])),
            (23 | 24, _) if floats.contains(&w[2]) => drop(floats.insert(w[1])),
            (54, _) => function = Some(w[2]),
            (56, _) => function = None,
            (62, Some(_)) => needs.entry(w[1]).or_default().push(w[2]),
            (254, Some(function)) => returns.entry(function).or_default().push(w[1]),
            // Anything else with a result: its type comes first, then its id, then what it is made from.
            (_, Some(function)) if count >= 3 && types.contains(&w[1]) => {
                let made = w[2];
                if floats.contains(&w[1]) {
                    worked.push(made);
                }
                match op {
                    // OpFunctionParameter, OpFunctionCall and OpExtInst (GLSL's functions).
                    55 => params.entry(function).or_default().push(made),
                    57 => calls.push((made, w[3], w[4..].to_vec())),
                    12 => {
                        needs.entry(made).or_default().extend(&w[5..]);
                        // Rounding, the fraction, angles, powers of e, lengths and unit vectors.
                        if matches!(w[4], 1..=3 | 8..=10 | 13..=18 | 25 | 27..=30 | 35 | 36 | 66 | 67 | 69) {
                            exact.extend(&w[5..]);
                        }
                    }
                    _ => {
                        needs.entry(made).or_default().extend(&w[3..]);
                        match op {
                            // A part of a variable is the variable, written as it is read.
                            65 | 66 => needs.entry(w[3]).or_default().push(made),
                            // Reading a texture, a float made an integer or a remainder, a slope
                            // across the screen, and OpDot.
                            87..=98 => exact.extend(&w[4..]),
                            109 | 110 | 140 | 141 | 207..=215 => exact.extend(&w[3..]),
                            148 => exact.push(made),
                            _ => {}
                        }
                    }
                }
            }
            _ => {}
        }
        at += count;
    }
    for (made, function, given) in calls {
        needs.entry(made).or_default().extend(returns.get(&function).into_iter().flatten());
        for (param, value) in params.get(&function).into_iter().flatten().zip(given) {
            needs.entry(*param).or_default().push(value);
        }
    }
    // Everything a value that needs every bit is made from needs every bit.
    let mut kept: HashSet<u32> = HashSet::new();
    while let Some(id) = exact.pop() {
        if kept.insert(id) {
            exact.extend(needs.get(&id).into_iter().flatten());
        }
    }
    // An OpDecorate for each of the rest, put before the first type, where decorations end.
    let marks: Vec<u32> = worked.iter().filter(|id| !kept.contains(id)).flat_map(|&id| [(3 << 16) | 71, id, 0]).collect();
    let first = first_type.unwrap();
    [&words[..first], &marks, &words[first..]].concat()
}
