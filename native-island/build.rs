use std::{env, ffi::CString, fs, path::PathBuf};
use windows::{
    core::PCSTR,
    Win32::Graphics::Direct3D::{Fxc::*, ID3DBlob},
};

// Compile only our own entry points, with no runtime shader compiler,
// writable shader cache or dependence on an SDK executable on PATH.
fn shader(source: &[u8], entry: &str, profile: &str) {
    let name = CString::new(entry).unwrap();
    let target = CString::new(profile).unwrap();
    let mut bytecode = None;
    let mut messages = None;
    // SAFETY: source is counted, identifiers are terminated and all objects
    // outlive the call. No include handler or preprocessing macros are used.
    let result = unsafe {
        D3DCompile(
            source.as_ptr().cast(),
            source.len(),
            PCSTR::null(),
            None,
            None,
            PCSTR(name.as_ptr().cast()),
            PCSTR(target.as_ptr().cast()),
            D3DCOMPILE_ENABLE_STRICTNESS
                | D3DCOMPILE_IEEE_STRICTNESS
                | D3DCOMPILE_OPTIMIZATION_LEVEL3
                | D3DCOMPILE_WARNINGS_ARE_ERRORS,
            0,
            &mut bytecode,
            Some(&mut messages),
        )
    };
    if let Some(log) = messages {
        eprintln!("{entry}: {}", String::from_utf8_lossy(bytes(&log)));
    }
    result.expect("compile island shaders");
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(format!("{entry}.cso"));
    fs::write(out, bytes(&bytecode.unwrap())).expect("save island shader");
}

fn bytes(blob: &ID3DBlob) -> &[u8] {
    // SAFETY: The immutable byte range is owned by this compiler blob.
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer().cast(), blob.GetBufferSize()) }
}

fn main() {
    println!("cargo:rerun-if-changed=icon.rc");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    embed_resource::compile("icon.rc", embed_resource::NONE)
        .manifest_required()
        .expect("compile island icon");
    println!("cargo:rerun-if-changed=src/gpu/island.hlsl");
    let source = include_bytes!("src/gpu/island.hlsl");
    shader(source, "screen", "vs_5_0");
    for entry in ["compact", "gaussian", "resample", "compose"] {
        shader(source, entry, "ps_5_0");
    }
}
