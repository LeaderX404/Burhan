//! Arabic keyboard scan-code translation core.
//!
//! Set-1 scan codes are mapped using the common Arabic 101-key layout.
//! The bare-metal compiler serializes KEY_MAP into a 32-bit IRQ1 handler and
//! installs it at protected-mode vector 0x21. The no-argument Rust handler is
//! a safe host-side dispatcher for tests; it never performs privileged I/O.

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
/// Consumer pointer, followed by the live text cursor coordinates.
pub const BARE_METAL_KEY_BUFFER_READ_POINTER: u32 = BARE_METAL_KEY_BUFFER_POINTER + 4;
pub const BARE_METAL_CURSOR_X_ADDRESS: u32 = BARE_METAL_KEY_BUFFER_READ_POINTER + 4;
pub const BARE_METAL_CURSOR_Y_ADDRESS: u32 = BARE_METAL_CURSOR_X_ADDRESS + 4;
pub const BARE_METAL_CURSOR_START_X: u32 = 256;
/// Keyboard Set-1 control keys carried through the same UTF-32 ring.
pub const KEY_BACKSPACE: char = '\u{8}';
pub const KEY_ENTER: char = '\n';
pub const BARE_METAL_CURSOR_START_Y: u32 = 8;
/// PIT timer state used by the IRQ0 blinking cursor handler.
pub const BARE_METAL_BLINK_COUNTER_ADDRESS: u32 = 0x0002_0210;
pub const BARE_METAL_BLINK_VISIBLE_ADDRESS: u32 = 0x0002_0214;
/// UTF-32 shell line buffer and runtime state used by the generated kernel.
pub const BARE_METAL_SHELL_BUFFER_ADDRESS: u32 = 0x0002_1000;
pub const BARE_METAL_SHELL_BUFFER_CAPACITY: u32 = 32;
pub const BARE_METAL_SHELL_BUFFER_STORAGE_CHARS: u32 = 96;
pub const BARE_METAL_SHELL_LENGTH_ADDRESS: u32 = 0x0002_1180;
pub const BARE_METAL_SHELL_FLAGS_TEMP_ADDRESS: u32 = 0x0002_1184;
pub const BARE_METAL_SHELL_CHAR_TEMP_ADDRESS: u32 = 0x0002_1188;
pub const BARE_METAL_SHELL_START_X_ADDRESS: u32 = 0x0002_118C;
pub const BARE_METAL_SHELL_INPUT_START_X: u32 = 256;
pub const BARE_METAL_SHELL_INPUT_CLEAR_WIDTH: u32 = 264;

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
    KeyMapEntry { scan_code: 0x39, arabic: ' ' },
    KeyMapEntry { scan_code: 0x0E, arabic: KEY_BACKSPACE },
    KeyMapEntry { scan_code: 0x1C, arabic: KEY_ENTER },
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

/// Queue a scan code for the host-side handler harness.
///
/// The emitted bare-metal IRQ1 machine-code stub reads port 0x60 directly.
pub fn submit_scan_code(scan_code: u8) {
    PENDING_SCAN_CODE.store(scan_code, Ordering::Release);
}

/// Process a queued scan code and store its Arabic Unicode code point in the
/// host-side ring buffer. The emitted bare-metal image has a separate native
/// 32-bit IRQ1 entry stub generated from the same KEY_MAP.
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

/// قراءة مؤشر حلقة المفاتيح من الذاكرة المشتركة للنواة.
fn read_guest_pointer(memory: &[u8], address: u32) -> Result<usize, String> {
    let start = address as usize;
    let end = start.checked_add(4).ok_or_else(|| "عنوان مؤشر لوحة المفاتيح تجاوز المجال.".to_owned())?;
    let bytes = memory.get(start..end)
        .ok_or_else(|| format!("خلية مؤشر لوحة المفاتيح خارج الذاكرة عند {address:#x}."))?;
    Ok(u32::from_le_bytes(bytes.try_into().map_err(|_| "خلية مؤشر لوحة المفاتيح تالفة.".to_owned())?) as usize)
}

fn write_guest_pointer(memory: &mut [u8], address: u32, value: usize) -> Result<(), String> {
    let value = u32::try_from(value)
        .map_err(|_| "مؤشر لوحة المفاتيح لا يلائم العنوان 32-bit.".to_owned())?;
    let start = address as usize;
    let end = start.checked_add(4).ok_or_else(|| "عنوان مؤشر لوحة المفاتيح تجاوز المجال.".to_owned())?;
    let cell = memory.get_mut(start..end)
        .ok_or_else(|| format!("خلية مؤشر لوحة المفاتيح خارج الذاكرة عند {address:#x}."))?;
    cell.copy_from_slice(&value.to_le_bytes());
    Ok(())
}

/// إدراج محرف وصل من IRQ1 في حلقة UTF-32 الموجودة في ذاكرة النواة.
/// ترجع false عندما تكون الحلقة ممتلئة، ولا تكتب خارج مساحة المخزن.
pub fn enqueue_irq1_character(memory: &mut [u8], character: char) -> Result<bool, String> {
    let base = BARE_METAL_KEY_BUFFER_ADDRESS as usize;
    let end = base.checked_add(BARE_METAL_KEY_BUFFER_CAPACITY * 4)
        .ok_or_else(|| "نطاق مخزن IRQ1 تجاوز المجال.".to_owned())?;
    if end > memory.len() {
        return Err("ذاكرة النواة المقدمة لا تحتوي مخزن IRQ1 كاملاً.".to_owned());
    }

    let mut write = read_guest_pointer(memory, BARE_METAL_KEY_BUFFER_POINTER)?;
    let mut read = read_guest_pointer(memory, BARE_METAL_KEY_BUFFER_READ_POINTER)?;
    if write == 0 && read == 0 {
        write = base;
        read = base;
        write_guest_pointer(memory, BARE_METAL_KEY_BUFFER_POINTER, write)?;
        write_guest_pointer(memory, BARE_METAL_KEY_BUFFER_READ_POINTER, read)?;
    }

    let valid_pointer = |pointer: usize| {
        pointer >= base && pointer < end && (pointer - base) % 4 == 0
    };
    if !valid_pointer(write) || !valid_pointer(read) {
        return Err("مؤشرات حلقة IRQ1 غير مصطفّة أو خارج المخزن.".to_owned());
    }

    let next = if write + 4 == end { base } else { write + 4 };
    if next == read {
        return Ok(false);
    }

    memory[write..write + 4].copy_from_slice(&(character as u32).to_le_bytes());
    write_guest_pointer(memory, BARE_METAL_KEY_BUFFER_POINTER, next)?;
    Ok(true)
}

/// سحب المحرف التالي من مخزن IRQ1 المشترك وتحديث مؤشر القراءة.
pub fn dequeue_irq1_character(memory: &mut [u8]) -> Result<Option<char>, String> {
    let base = BARE_METAL_KEY_BUFFER_ADDRESS as usize;
    let end = base.checked_add(BARE_METAL_KEY_BUFFER_CAPACITY * 4)
        .ok_or_else(|| "نطاق مخزن IRQ1 تجاوز المجال.".to_owned())?;
    if end > memory.len() {
        return Err("ذاكرة النواة المقدمة لا تحتوي مخزن IRQ1 كاملاً.".to_owned());
    }

    let mut write = read_guest_pointer(memory, BARE_METAL_KEY_BUFFER_POINTER)?;
    let mut read = read_guest_pointer(memory, BARE_METAL_KEY_BUFFER_READ_POINTER)?;
    if write == 0 && read == 0 {
        write = base;
        read = base;
        write_guest_pointer(memory, BARE_METAL_KEY_BUFFER_POINTER, write)?;
        write_guest_pointer(memory, BARE_METAL_KEY_BUFFER_READ_POINTER, read)?;
    }

    let valid_pointer = |pointer: usize| {
        pointer >= base && pointer < end && (pointer - base) % 4 == 0
    };
    if !valid_pointer(write) || !valid_pointer(read) {
        return Err("مؤشرات حلقة IRQ1 غير مصطفّة أو خارج المخزن.".to_owned());
    }
    if read == write {
        return Ok(None);
    }

    let code_point = u32::from_le_bytes(
        memory[read..read + 4].try_into().map_err(|_| "مدخل IRQ1 مبتور.".to_owned())?,
    );
    memory[read..read + 4].fill(0);
    let next = if read + 4 == end { base } else { read + 4 };
    write_guest_pointer(memory, BARE_METAL_KEY_BUFFER_READ_POINTER, next)?;
    let character = char::from_u32(code_point)
        .ok_or_else(|| "مخزن IRQ1 يحتوي قيمة Unicode غير صالحة.".to_owned())?;
    Ok(Some(character))
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{
        arabic_keyboard_handler, submit_scan_code, take_last_arabic_character,
        translate_scan_code, BIOS_KEYBOARD_INTERRUPT_VECTOR, KEY_MAP,
        BARE_METAL_KEY_BUFFER_ADDRESS, BARE_METAL_KEY_BUFFER_CAPACITY,
        BARE_METAL_KEY_BUFFER_POINTER, BARE_METAL_KEY_BUFFER_READ_POINTER,
        BARE_METAL_CURSOR_X_ADDRESS, BARE_METAL_CURSOR_Y_ADDRESS,
        PROTECTED_MODE_KEYBOARD_IRQ_VECTOR, KEY_BACKSPACE, KEY_ENTER,
        BARE_METAL_BLINK_COUNTER_ADDRESS, BARE_METAL_BLINK_VISIBLE_ADDRESS,
        BARE_METAL_SHELL_BUFFER_ADDRESS, BARE_METAL_SHELL_BUFFER_STORAGE_CHARS, BARE_METAL_SHELL_LENGTH_ADDRESS,
        BARE_METAL_SHELL_FLAGS_TEMP_ADDRESS, BARE_METAL_SHELL_CHAR_TEMP_ADDRESS,
        BARE_METAL_SHELL_START_X_ADDRESS, BARE_METAL_SHELL_INPUT_CLEAR_WIDTH,
        BARE_METAL_SHELL_INPUT_START_X,
    };

    #[test]
    fn writes_and_consumes_irq1_characters_through_the_shared_kernel_memory_ring() {
        use super::{dequeue_irq1_character, enqueue_irq1_character};
        let mut memory = vec![0u8; 0x30_000];
        assert!(enqueue_irq1_character(&mut memory, 'م').unwrap());
        assert!(enqueue_irq1_character(&mut memory, 'ر').unwrap());
        assert_eq!(dequeue_irq1_character(&mut memory).unwrap(), Some('م'));
        assert_eq!(dequeue_irq1_character(&mut memory).unwrap(), Some('ر'));
        assert_eq!(dequeue_irq1_character(&mut memory).unwrap(), None);
    }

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
    fn bare_metal_key_buffer_pointer_is_outside_the_data_ring() {
        assert_eq!(
            BARE_METAL_KEY_BUFFER_POINTER,
            BARE_METAL_KEY_BUFFER_ADDRESS + (BARE_METAL_KEY_BUFFER_CAPACITY as u32 * 4)
        );
        assert_eq!(BARE_METAL_KEY_BUFFER_READ_POINTER, BARE_METAL_KEY_BUFFER_POINTER + 4);
        assert_eq!(BARE_METAL_CURSOR_X_ADDRESS, BARE_METAL_KEY_BUFFER_READ_POINTER + 4);
        assert_eq!(BARE_METAL_CURSOR_Y_ADDRESS, BARE_METAL_CURSOR_X_ADDRESS + 4);
        assert_eq!(BARE_METAL_BLINK_COUNTER_ADDRESS, BARE_METAL_CURSOR_Y_ADDRESS + 4);
        assert_eq!(BARE_METAL_BLINK_VISIBLE_ADDRESS, BARE_METAL_BLINK_COUNTER_ADDRESS + 4);
        assert_eq!(BARE_METAL_SHELL_LENGTH_ADDRESS, BARE_METAL_SHELL_BUFFER_ADDRESS + BARE_METAL_SHELL_BUFFER_STORAGE_CHARS * 4);
        assert_eq!(BARE_METAL_SHELL_FLAGS_TEMP_ADDRESS, BARE_METAL_SHELL_LENGTH_ADDRESS + 4);
        assert_eq!(BARE_METAL_SHELL_START_X_ADDRESS, BARE_METAL_SHELL_CHAR_TEMP_ADDRESS + 4);
        assert_eq!(BARE_METAL_SHELL_INPUT_CLEAR_WIDTH, BARE_METAL_SHELL_INPUT_START_X + 8);
    }

    #[test]
    fn exposes_bios_and_protected_mode_interrupt_vectors() {
        assert_eq!(BIOS_KEYBOARD_INTERRUPT_VECTOR, 9);
        assert_eq!(PROTECTED_MODE_KEYBOARD_IRQ_VECTOR, 0x21);
        assert!(KEY_MAP.len() >= 30);
        assert_eq!(translate_scan_code(0x39), Some(' '));
        assert_eq!(translate_scan_code(0x0E), Some(KEY_BACKSPACE));
        assert_eq!(translate_scan_code(0x1C), Some(KEY_ENTER));
    }
}
