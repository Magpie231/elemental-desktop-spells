//! Compiles every GLSL file in the repository's `shaders/` directory to
//! SPIR-V and generates `shaders.rs`, a table of (file name, words).

use std::path::{Path, PathBuf};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders");
    println!("cargo:rerun-if-changed={}", dir.display());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let compiler = shaderc::Compiler::new().expect("shaderc");
    let mut opts = shaderc::CompileOptions::new().expect("shaderc options");
    opts.set_target_env(shaderc::TargetEnv::Vulkan, shaderc::EnvVersion::Vulkan1_3 as u32);
    opts.set_optimization_level(shaderc::OptimizationLevel::Performance);
    opts.set_warnings_as_errors();
    let inc = dir.clone();
    opts.set_include_callback(move |name, _, _, _| {
        let p = inc.join(name);
        let content = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(shaderc::ResolvedInclude { resolved_name: p.display().to_string(), content })
    });
    let mut table = String::from("pub static SHADERS: &[(&str, &[u8])] = &[\n");
    let mut entries: Vec<_> = std::fs::read_dir(&dir).expect("shaders dir").flatten().map(|e| e.path()).collect();
    entries.sort();
    for path in entries {
        let kind = match path.extension().and_then(|e| e.to_str()) {
            Some("vert") => shaderc::ShaderKind::Vertex,
            Some("frag") => shaderc::ShaderKind::Fragment,
            Some("comp") => shaderc::ShaderKind::Compute,
            _ => continue,
        };
        println!("cargo:rerun-if-changed={}", path.display());
        let name = path.file_name().unwrap().to_str().unwrap().to_string();
        let src = std::fs::read_to_string(&path).unwrap();
        let art = match compiler.compile_into_spirv(&src, kind, &name, "main", Some(&opts)) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("{e}");
                panic!("shader {name} failed to compile");
            }
        };
        let spv = out.join(format!("{name}.spv"));
        std::fs::write(&spv, art.as_binary_u8()).unwrap();
        table.push_str(&format!("    ({name:?}, include_bytes!({:?})),\n", spv.display().to_string()));
    }
    table.push_str("];\n");
    std::fs::write(out.join("shaders.rs"), table).unwrap();
}
