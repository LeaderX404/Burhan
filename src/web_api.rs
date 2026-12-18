//! Browser-facing WebAssembly API for the Burhan compiler and emulator.

use wasm_bindgen::prelude::*;

use crate::compiler::{
    emulator::{screen_text_preview, BurhanEmulator},
    keyboard::{KeyMapEntry, KEY_ENTER, KEY_MAP},
    baremetal_compat::{compile_baremetal_program, translate_to_asm},
};

const MAX_SOURCE_BYTES: usize = 32 * 1024;
const MAX_TYPED_INPUT_CHARS: usize = 96;
const VGA_WIDTH: u32 = 320;
const VGA_HEIGHT: u32 = 200;

fn validate_source(source: &str) -> Result<(), JsValue> {
    if source.trim().is_empty() {
        return Err(JsValue::from_str("اكتب برنامجاً عربياً أولاً."));
    }
    if source.len() > MAX_SOURCE_BYTES {
        return Err(JsValue::from_str("حجم البرنامج أكبر من الحد المسموح به في واجهة المتصفح."));
    }
    Ok(())
}

fn find_key(character: char) -> Option<&'static KeyMapEntry> {
    let character = if character == '\r' { KEY_ENTER } else { character };
    KEY_MAP.iter().find(|entry| entry.arabic == character)
}

/// Compile an Arabic Burhan program and return its assembly listing and payload size.
#[wasm_bindgen]
pub fn compile_arabic(source: &str) -> Result<String, JsValue> {
    validate_source(source)?;

    let payload = compile_baremetal_program(source)
        .map_err(|error| JsValue::from_str(&error))?;
    let assembly = translate_to_asm(source);
    let assembly_preview = assembly.lines().take(100).collect::<Vec<_>>().join("\n");

    Ok(format!(
        "اكتمل التجميع بنجاح.\nحجم حمولة النواة: {} بايت\n\nتمثيل Assembly:\n{}",
        payload.len(),
        assembly_preview
    ))
}

/// Result returned by the virtual x86-32 emulator.
#[wasm_bindgen]
pub struct EmulatorSnapshot {
    screen: Vec<u8>,
    text_preview: String,
    steps: u32,
    stop_reason: String,
}

#[wasm_bindgen]
impl EmulatorSnapshot {
    /// Copy the 320x200 VGA Mode 13h framebuffer as 64,000 palette indices.
    #[wasm_bindgen(getter)]
    pub fn screen(&self) -> Vec<u8> {
        self.screen.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn text_preview(&self) -> String {
        self.text_preview.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn steps(&self) -> u32 {
        self.steps
    }

    #[wasm_bindgen(getter)]
    pub fn stop_reason(&self) -> String {
        self.stop_reason.clone()
    }

    #[wasm_bindgen(getter)]
    pub fn screen_width(&self) -> u32 {
        VGA_WIDTH
    }

    #[wasm_bindgen(getter)]
    pub fn screen_height(&self) -> u32 {
        VGA_HEIGHT
    }
}

/// Compile and execute a program in Burhan's in-browser x86-32 emulator.
///
/// typed_input is optional text delivered through the emulated Arabic Set-1 keyboard.
#[wasm_bindgen]
pub fn run_emulator(source: &str, typed_input: &str) -> Result<EmulatorSnapshot, JsValue> {
    validate_source(source)?;

    if typed_input.chars().count() > MAX_TYPED_INPUT_CHARS {
        return Err(JsValue::from_str(
            "مدخلات لوحة المفاتيح تتجاوز 96 محرفاً في التشغيل الواحد.",
        ));
    }

    let payload = compile_baremetal_program(source)
        .map_err(|error| JsValue::from_str(&error))?;

    let mut scan_codes = Vec::with_capacity(typed_input.chars().count());
    for character in typed_input.chars() {
        let entry = find_key(character).ok_or_else(|| {
            JsValue::from_str(&format!(
                "لا يوجد مفتاح عربي/Set-1 مقابل المحرف «{character}».",
            ))
        })?;
        scan_codes.push(entry.scan_code);
    }

    let emulator = BurhanEmulator::run_kernel_with_scan_codes(&payload, &scan_codes);
    let text_preview = screen_text_preview(&emulator.vga);

    Ok(EmulatorSnapshot {
        screen: emulator.vga,
        text_preview,
        steps: emulator.steps.min(u32::MAX as usize) as u32,
        stop_reason: format!("{:?}", emulator.stop_reason),
    })
}

/// Run a single hosted application with captured input and a fresh BFS disk.
#[wasm_bindgen]
pub fn run_program(source: &str, input: &str) -> Result<String, JsValue> {
    validate_source(source)?;
    crate::compiler::app::compile(source)
        .and_then(|program| program.capture(input))
        .map_err(|error| JsValue::from_str(&error))
}
