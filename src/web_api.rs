//! Browser-facing WebAssembly API for the Burhan compiler and emulator.

use wasm_bindgen::prelude::*;

use crate::compiler::{
    emulator::{screen_text_preview, BurhanEmulator},
    keyboard::{KeyMapEntry, KEY_ENTER, KEY_MAP},
    font::shape_text,
    guest,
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

fn assemble_stage1(source: &str) -> Result<Vec<u8>, JsValue> {
    let source = guest::line_terminated_source(source);
    guest::compile_guest_source_with_payload(source.as_bytes(), guest::SEED, 100_000_000)
        .map_err(|error| JsValue::from_str(&error))
}

/// Compile Stage-1 Arabic assembly and return the payload size and machine bytes.
#[wasm_bindgen]
pub fn compile_arabic(source: &str) -> Result<String, JsValue> {
    validate_source(source)?;

    let payload = assemble_stage1(source)?;
    let preview = payload
        .chunks(16)
        .take(100)
        .map(|row| row.iter().map(|byte| format!("{byte:02X}")).collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n");

    Ok(format!(
        "اكتمل تجميع Stage 1.\nحجم الحمولة: {} بايت\n\nبايتات x86-32:\n{}",
        payload.len(),
        preview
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

    let payload = assemble_stage1(source)?;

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
    let mut screen = emulator.vga;
    let text_preview = if emulator.console_output.is_empty() {
        screen_text_preview(&screen)
    } else {
        let text = String::from_utf8_lossy(&emulator.console_output);
        draw_terminal_preview(&mut screen, &text);
        text.chars().take(2048).collect()
    };

    Ok(EmulatorSnapshot {
        screen,
        text_preview,
        steps: emulator.steps.min(u32::MAX as usize) as u32,
        stop_reason: format!("{:?}", emulator.stop_reason),
    })
}

// INT 30h is a terminal service in the emulator. Project the captured text
// onto the preview canvas; the BIOS image uses its own hardware handler.
fn draw_terminal_preview(screen: &mut [u8], text: &str) {
    let width = VGA_WIDTH as usize;
    let columns = width / 8;
    let rows = VGA_HEIGHT as usize / 16;
    let display: String = text.chars().take(2048).collect();
    let mut row = 0;
    for line in display.split('\n') {
        if row >= rows {
            break;
        }
        let glyphs = shape_text(line);
        if glyphs.is_empty() {
            row += 1;
            continue;
        }
        for segment in glyphs.chunks(columns).take(rows - row) {
            for (column, glyph) in segment.iter().enumerate() {
                let left = width - (column + 1) * 8;
                for (y, bits) in glyph.bitmap.iter().enumerate() {
                    for x in 0..8 {
                        if bits & (0x80 >> x) != 0 {
                            screen[(row * 16 + y) * width + left + x] = 15;
                        }
                    }
                }
            }
            row += 1;
        }
    }
}

/// Run a single hosted application with captured input and a fresh BFS disk.
#[wasm_bindgen]
pub fn run_program(source: &str, input: &str) -> Result<String, JsValue> {
    validate_source(source)?;
    crate::compiler::app::compile(source)
        .and_then(|program| program.capture(input))
        .map_err(|error| JsValue::from_str(&error))
}
