//! Arabic keyboard scan-code translation core.
//!
//! Set-1 scan codes are mapped using the common Arabic 101-key layout.
//! The public no-argument handler consumes a scan code queued by a future
//! protected-mode IRQ1/IDT stub; this module intentionally does not execute
//! privileged port I/O from the hosted compiler process.

use std::sync::atomic::{AtomicU8, AtomicU32, AtomicUsize, Ordering};

/// BIOS real-mode keyboard interrupt vector (INT 09h).
pub const BIOS_KEYBOARD_INTERRUPT_VECTOR: u8 = 0x09;
/// Conventional protected-mode PIC IRQ1 vector after remapping the master PIC.
pub const PROTECTED_MODE_KEYBOARD_IRQ_VECTOR: u8 = 0x21;
/// Bare-metal UTF-32 key buffer start and capacity.
pub const BARE_METAL_KEY_BUFFER_ADDRESS: u32 = 0x0002_0000;
pub const BARE_METAL_KEY_BUFFER_CAPACITY: usize = 128;
/// Pointer cell is placed immediately after the 128 x 4-byte character buffer.
pub const BARE_METAL_KEY_BUFFER_POINTER: u32 =
    BARE_METAL_KEY_BUFFER_ADDRESS + (BARE_METAL_KEY_BUFFER_CAPACITY as u32 * 4);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyMapEntry {
    pub scan_code: u8,
    pub arabic: char,
}

/// Arabic 101-key mapping for common letter keys (Set-1 make codes).
pub const KEY_MAP: &[KeyMapEntry] = &[
    KeyMapEntry { scan_code: 0x10, arabic: 'ض' },
    KeyMapEntry { scan_code: 0x11, arabic: 'ص' },
    KeyMapEntry { scan_code: 0x12, arabic: 'ث' },
    KeyMapEntry { scan_code: 0x13, arabic: 'ق' },
    KeyMapEntry { scan_code: 0x14, arabic: 'ف' },
    KeyMapEntry { scan_code: 0x15, arabic: 'غ' },
    KeyMapEntry { scan_code: 0x16, arabic: 'ع' },
    KeyMapEntry { scan_code: 0x17, arabic: 'ه' },
    KeyMapEntry { scan_code: 0x18, arabic: 'خ' },
    KeyMapEntry { scan_code: 0x19, arabic: 'ح' },
    KeyMapEntry { scan_code: 0x1A, arabic: 'ج' },
    KeyMapEntry { scan_code: 0x1B, arabic: 'د' },
    KeyMapEntry { scan_code: 0x1E, arabic: 'ش' },
    KeyMapEntry { scan_code: 0x1F, arabic: 'س' },
    KeyMapEntry { scan_code: 0x20, arabic: 'ي' },
    KeyMapEntry { scan_code: 0x21, arabic: 'ب' },
    KeyMapEntry { scan_code: 0x22, arabic: 'ل' },
    KeyMapEntry { scan_code: 0x23, arabic: 'ا' },
    KeyMapEntry { scan_code: 0x24, arabic: 'ت' },
    KeyMapEntry { scan_code: 0x25, arabic: 'ن' },
    KeyMapEntry { scan_code: 0x26, arabic: 'م' },
    KeyMapEntry { scan_code: 0x27, arabic: 'ك' },
    KeyMapEntry { scan_code: 0x28, arabic: 'ط' },
    KeyMapEntry { scan_code: 0x2B, arabic: 'ذ' },
    KeyMapEntry { scan_code: 0x2C, arabic: 'ئ' },
    KeyMapEntry { scan_code: 0x2D, arabic: 'ء' },
    KeyMapEntry { scan_code: 0x2E, arabic: 'ؤ' },
    KeyMapEntry { scan_code: 0x2F, arabic: 'ر' },
    KeyMapEntry { scan_code: 0x30, arabic: 'ل' },
    KeyMapEntry { scan_code: 0x31, arabic: 'ى' },
    KeyMapEntry { scan_code: 0x32, arabic: 'ة' },
    KeyMapEntry { scan_code: 0x33, arabic: 'و' },
    KeyMapEntry { scan_code: 0x34, arabic: 'ز' },
    KeyMapEntry { scan_code: 0x35, arabic: 'ظ' },
];

const KEY_BUFFER_CAPACITY: usize = 128;

static PENDING_SCAN_CODE: AtomicU8 = AtomicU8::new(0);
static KEY_BUFFER: [AtomicU32; KEY_BUFFER_CAPACITY] =
    [const { AtomicU32::new(0) }; KEY_BUFFER_CAPACITY];
static KEY_BUFFER_READ: AtomicUsize = AtomicUsize::new(0);
static KEY_BUFFER_WRITE: AtomicUsize = AtomicUsize::new(0);

fn push_arabic_character(character: char) {
    let write = KEY_BUFFER_WRITE.load(Ordering::Relaxed);
    let next = (write + 1) % KEY_BUFFER_CAPACITY;
    let read = KEY_BUFFER_READ.load(Ordering::Acquire);
    if next == read {
        return; // Drop the newest character when the ring buffer is full.
    }

    KEY_BUFFER[write].store(character as u32, Ordering::Relaxed);
    KEY_BUFFER_WRITE.store(next, Ordering::Release);
}

/// Translate one Set-1 make scan code to an Arabic Unicode character.
pub fn translate_scan_code(scan_code: u8) -> Option<char> {
    if scan_code & 0x80 != 0 {
        return None; // Ignore key-release (break) codes.
    }

    KEY_MAP
        .iter()
        .find(|entry| entry.scan_code == scan_code)
        .map(|entry| entry.arabic)
}

/// Queue a scan code received by the hardware IRQ stub.
///
/// A ring-0 interrupt entry point must read port 0x60, call this function,
/// invoke the handler body, acknowledge the PIC and issue IRET.
pub fn submit_scan_code(scan_code: u8) {
    PENDING_SCAN_CODE.store(scan_code, Ordering::Release);
}

/// Process the pending key event and store its Arabic Unicode code point.
///
/// This is the high-level handler body, not a complete IDT interrupt gate.
/// The protected-mode boot stage still needs PIC remapping and an IDT assembly
/// entry stub before physical keyboard interrupts can call it.
pub fn arabic_keyboard_handler() {
    let scan_code = PENDING_SCAN_CODE.swap(0, Ordering::AcqRel);
    if let Some(character) = translate_scan_code(scan_code) {
        push_arabic_character(character);
    }
}

/// Remove the next translated Arabic character from the single-producer ring buffer.
pub fn take_next_arabic_character() -> Option<char> {
    let read = KEY_BUFFER_READ.load(Ordering::Relaxed);
    let write = KEY_BUFFER_WRITE.load(Ordering::Acquire);
    if read == write {
        return None;
    }

    let code_point = KEY_BUFFER[read].swap(0, Ordering::Relaxed);
    KEY_BUFFER_READ.store((read + 1) % KEY_BUFFER_CAPACITY, Ordering::Release);
    char::from_u32(code_point)
}

/// Backward-compatible name for consuming the next buffered key character.
pub fn take_last_arabic_character() -> Option<char> {
    take_next_arabic_character()
}

#[cfg(test)]
mod tests {
    use super::{
        arabic_keyboard_handler, submit_scan_code, take_last_arabic_character,
        translate_scan_code, BIOS_KEYBOARD_INTERRUPT_VECTOR, KEY_MAP,
        PROTECTED_MODE_KEYBOARD_IRQ_VECTOR,
    };

    #[test]
    fn maps_common_qwerty_letter_positions_to_arabic() {
        assert_eq!(translate_scan_code(0x10), Some('ض')); // Q
        assert_eq!(translate_scan_code(0x1E), Some('ش')); // A
        assert_eq!(translate_scan_code(0x20), Some('ي')); // D
        assert_eq!(translate_scan_code(0x2C), Some('ئ')); // Z
    }

    #[test]
    fn ignores_release_codes_and_unknown_keys() {
        assert_eq!(translate_scan_code(0x9E), None);
        assert_eq!(translate_scan_code(0x70), None);
    }

    #[test]
    fn no_argument_handler_consumes_queued_scan_code() {
        submit_scan_code(0x10);
        arabic_keyboard_handler();
        assert_eq!(take_last_arabic_character(), Some('ض'));
        assert_eq!(take_last_arabic_character(), None);
    }

    #[test]
    fn exposes_bios_and_protected_mode_interrupt_vectors() {
        assert_eq!(BIOS_KEYBOARD_INTERRUPT_VECTOR, 9);
        assert_eq!(PROTECTED_MODE_KEYBOARD_IRQ_VECTOR, 0x21);
        assert!(KEY_MAP.len() >= 30);
    }
}
