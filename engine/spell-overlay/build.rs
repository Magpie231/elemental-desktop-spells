//! Compiles every GLSL file in the repository's `shaders/` directory to
//! SPIR-V and generates `shaders.rs`, a table of (file name, words).

use std::path::{Path, PathBuf};

fn main() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../shaders");
    println!("cargo:rerun-if-changed={}", dir.display());
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    assembly(&out);
    let compiler = shaderc::Compiler::new().expect("shaderc");
    let mut opts = shaderc::CompileOptions::new().expect("shaderc options");
    opts.set_target_env(shaderc::TargetEnv::Vulkan, shaderc::EnvVersion::Vulkan1_3 as u32);
    opts.set_optimization_level(shaderc::OptimizationLevel::Performance);
    opts.set_warnings_as_errors();
    let inc = dir.clone();
    opts.set_include_callback(move |name, _, _, _| {
        let p = inc.join(name);
        let content = std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
        Ok(shaderc::ResolvedInclude {
            resolved_name: p.display().to_string(),
            content,
        })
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
fn assembly(out: &Path) {
    use std::process::Command;
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../blender_pipeline/pyre_asm");
    let shaders = source.join("solar");
    println!("cargo:rerun-if-changed={}", shaders.display());
    assert!(Command::new("python3")
        .arg(shaders.join("compile.py"))
        .arg(out.join("solar_spv.hpp"))
        .status()
        .expect("assemble Solar shaders")
        .success());
    let mut archive = Command::new("ar");
    archive.arg("crs").arg(out.join("libelemental.a"));
    println!("cargo:rerun-if-changed={}", source.join("pyre.hpp").display());
    for file in [
        "bridge.cpp",
        "solar/source.cpp",
        "solar/transport.S",
        "solar/renderer.cpp",
        "wheel.cpp",
        "wheel.S",
        "pyre.cpp",
        "elements.cpp",
        "confluence.cpp",
        "confluence.S",
        "flame.S",
        "elements.S",
    ] {
        let input = source.join(file);
        let object = out.join(format!("{}.o", file.replace('/', "_")));
        println!("cargo:rerun-if-changed={}", input.display());
        let mut compiler = Command::new("g++");
        compiler.args(["-O3", "-std=c++20", "-ffast-math", "-fopenmp", "-fPIC"]);
        compiler.arg("-I").arg(out);
        if file == "pyre.cpp" {
            compiler.arg("-march=x86-64-v3");
        }
        assert!(compiler.arg("-c").arg(input).arg("-o").arg(&object).status().unwrap().success());
        archive.arg(object);
    }
    assert!(archive.status().unwrap().success());
    println!("cargo:rustc-link-search=native={}", out.display());
    for lib in ["static=elemental", "stdc++", "gomp", "dl"] {
        println!("cargo:rustc-link-lib={lib}");
    }
}
