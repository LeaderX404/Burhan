//! Stage-0 entry point for rebuilding the self-hosted compiler seed.
use std::collections::HashMap;
use super::baremetal_compat::{
    conditional_jump_opcode, encode_baremetal_instruction, parse_program_with_options,
    patch_rel32, Statement,
};

// Retain the legacy path only for the emulator parity tests.
#[cfg(all(test, feature = "unit-tests"))]
pub(super) use super::baremetal_compat::compile_baremetal_program;

/// Compile the Burhan Stage-1 seed with the Rust Stage-0 compiler.
/// The source contains a two-pass guest compiler that reads a UTF-8 source
/// buffer and emits x86-32 code into a separate output region. The Stage-1
/// self-hosting path separately verifies Seed-1, Seed-2, and Seed-3 behavior.
pub fn compile_bootstrap_compiler(source: &str) -> Result<Vec<u8>, String> {
    let required_fragments = [
        "احمل 0x00040000 في المسجل_الخامس",
        "احمل 0x00070000 في المسجل_السادس",
        "بحث_عن_أمر:",
        "قارن المسجل_الأول بـ 0xB7D8A7D8",
        "قارن المسجل_الأول بـ 0xB9D8A8D8",
        "أزح 8 في المسجل_الثالث",
        "احمل 0x30CD00B2 في المسجل_الأول",
        "مقاطعة 0x20",
    ];
    for fragment in required_fragments {
        if !source.contains(fragment) {
            return Err(format!(
                "ملف Stage 1 يفتقد جزء قارئ المصدر ومولّد x86 وقت التشغيل: «{fragment}»."
            ));
        }
    }

    // The boot driver owns the IDT and the emulator owns the guest RAM.
    // A shell preamble here would replace the INT 20h/30h handlers, write to
    // the output window and make the seed depend on its load address.
    let (statements, _, _) = parse_program_with_options(source, true)?;
    let mut labels = HashMap::new();
    let mut fixups = Vec::new();
    let mut code = Vec::new();
    for statement in &statements {
        let target = match statement {
            Statement::Label(name) => {
                if labels.insert(name, code.len()).is_some() {
                    return Err(format!("العلامة «{name}» مكررة."));
                }
                continue;
            }
            Statement::Instruction(instruction) => {
                code.extend(encode_baremetal_instruction(instruction)?);
                continue;
            }
            Statement::Return => {
                code.push(0xC3);
                continue;
            }
            Statement::Exit => {
                // Same terminating INT as the guest compiler.
                code.extend_from_slice(&[0xCD, 0x20]);
                continue;
            }
            Statement::Call(name) | Statement::Jump(name) => {
                code.push(if matches!(statement, Statement::Call(_)) { 0xE8 } else { 0xE9 });
                name
            }
            Statement::ConditionalJump { mnemonic, label } => {
                code.extend_from_slice(&conditional_jump_opcode(mnemonic)?);
                label
            }
            _ => return Err(format!("تعليمة غير مدعومة في بذرة المترجم: {statement:?}")),
        };
        fixups.push((code.len(), target));
        code.extend_from_slice(&[0; 4]);
    }
    for (at, target) in fixups {
        let offset = labels.get(target)
            .ok_or_else(|| format!("العلامة «{target}» غير معرّفة."))?;
        patch_rel32(&mut code, at, 0, *offset)?;
    }
    Ok(code)
}

/// Temporary Stage-0 for the independent WASM seed. The existing x86 host
/// executes the linked Burhan compiler once. Burhan chooses the Wasm
/// instructions; Stage-0 only decodes the artifact and frames its metadata.
pub fn compile_bootstrap_wasm(linked_source: &str) -> Result<Vec<u8>, String> {
    let transport = super::app::compile(linked_source)?.capture(linked_source)?;
    let (hex, constants) = transport
        .split_once('\n')
        .ok_or("يفتقد خرج بذرة WebAssembly قسم الثوابت.")?;
    if hex.len() < 16 || hex.len() % 2 != 0 || hex.len() > 2 * 1024 * 1024
        || constants.len() > 1024 * 1024 || !hex.is_ascii() {
        return Err("خرج بذرة WebAssembly خارج الحدود.".into());
    }
    let mut bytes = Vec::with_capacity(hex.len() / 2 + constants.len() + 32);
    for pair in hex.as_bytes().chunks_exact(2) {
        let pair = std::str::from_utf8(pair).map_err(|e| e.to_string())?;
        bytes.push(u8::from_str_radix(pair, 16).map_err(|e| e.to_string())?);
    }
    if !bytes.starts_with(b"\0asm\x01\0\0\0") {
        return Err("ترويسة بذرة WebAssembly غير صالحة.".into());
    }
    fn leb(out: &mut Vec<u8>, mut n: usize) {
        loop {
            let rest = n >> 7;
            out.push(((n & 127) as u8) | if rest == 0 { 0 } else { 128 });
            if rest == 0 { return; }
            n = rest;
        }
    }
    let name = b"burhan.constants";
    bytes.push(0);
    leb(&mut bytes, 1 + name.len() + constants.len());
    leb(&mut bytes, name.len());
    bytes.extend(name);
    bytes.extend(constants.as_bytes());
    Ok(bytes)
}
