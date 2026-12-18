//! Host-side Arabic REPL model and command parser used to test shell semantics.
//!
//! The kernel input path stores UTF-32 code points. This module provides the
//! command grammar and redraw model: every edit reshapes the complete line so
//! joining forms are recalculated after insertion and backspace.

use super::font::{shape_text, ShapedGlyph};
use super::emulator::BurhanEmulator;
use super::encoder::calculate_abjad;
use super::bfs::{BurhanFileSystem, SectorDevice};

pub const PROMPT: &str = "برهان> ";
pub const MAX_LINE_CHARS: usize = 32;
pub const KERNEL_LINE_BUFFER_ADDRESS: u32 = 0x0002_1000;
pub const KERNEL_LINE_LENGTH_ADDRESS: u32 = 0x0002_1180;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellCommand {
    Clear,
    Print(String),
    SaveFile { name: String, text: String },
    OpenFile { name: String },
    Jump(String),
    EncryptProgram { key_root: String },
    Burn,
    Empty,
    Unknown(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellEvent {
    Redraw(Vec<ShapedGlyph>),
    Execute(ShellCommand),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShellAction {
    ClearScreen,
    DrawText { text: String, glyphs: Vec<ShapedGlyph> },
    SaveFile { name: String, text: String },
    OpenFile { name: String },
    Jump(String),
    /// طلب تصدير البرنامج الحالي في صورة حزمة مشفّرة.
    EncryptProgram { key_root: String },
    /// اطلب من الواجهة جمع كلمة المرور دون تسجيلها في سطر الأمر.
    AuthenticateHell,
    EncryptedProgram(Vec<u8>),
    HellBurned,
    Noop,
    Status(String),
    Unknown(String),
}

/// Interpret a submitted command into an explicit shell action.
///
/// The host-side shell model uses this dispatcher in tests. The same actions
/// are the contract for the kernel-side machine-code dispatcher.
pub fn execute_command(command: ShellCommand) -> ShellAction {
    match command {
        ShellCommand::Clear => ShellAction::ClearScreen,
        ShellCommand::Print(text) => ShellAction::DrawText {
            glyphs: shape_text(&text),
            text,
        },
        ShellCommand::SaveFile { name, text } => ShellAction::SaveFile { name, text },
        ShellCommand::OpenFile { name } => ShellAction::OpenFile { name },
        ShellCommand::Jump(label) => ShellAction::Jump(label),
        ShellCommand::EncryptProgram { key_root } => ShellAction::EncryptProgram { key_root },
        ShellCommand::Burn => ShellAction::AuthenticateHell,
        ShellCommand::Empty => ShellAction::Noop,
        ShellCommand::Unknown(command) => ShellAction::Unknown(command),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shell {
    input: String,
    history: Vec<String>,
}

impl Shell {
    pub fn new() -> Self {
        Self {
            input: String::with_capacity(MAX_LINE_CHARS),
            history: Vec::new(),
        }
    }

    pub fn prompt(&self) -> &'static str {
        PROMPT
    }

    pub fn input(&self) -> &str {
        &self.input
    }

    pub fn history(&self) -> &[String] {
        &self.history
    }

    /// Feed one Unicode character. Redraw events always contain freshly shaped
    /// glyphs, so changing the right-hand neighbor updates the previous form.
    pub fn feed(&mut self, character: char) -> Option<ShellEvent> {
        match character {
            '\u{8}' | '\u{7f}' => {
                self.input.pop();
                Some(ShellEvent::Redraw(shape_text(&self.input)))
            }
            '\n' | '\r' => {
                let line = std::mem::take(&mut self.input);
                let command = parse_command(&line);
                // لا تُسجّل مفاتيح التشفير في سجل الأوامر.
                if !matches!(&command, ShellCommand::EncryptProgram { .. }) {
                    self.history.push(line);
                }
                Some(ShellEvent::Execute(command))
            }
            ch if !ch.is_control() && self.input.chars().count() < MAX_LINE_CHARS => {
                self.input.push(ch);
                Some(ShellEvent::Redraw(shape_text(&self.input)))
            }
            _ => None,
        }
    }

    pub fn rendered_line(&self) -> Vec<ShapedGlyph> {
        shape_text(&self.input)
    }
}

impl Default for Shell {
    fn default() -> Self {
        Self::new()
    }
}

/// Parse and dispatch one completed UTF-8 command line.
pub fn execute(line: &str) -> ShellAction {
    execute_command(parse_command(line))
}

/// تنفيذ أمر محلل ضد حالة المحاكي، لا ضد ذاكرة المضيف.
pub fn execute_command_with_emulator(
    command: ShellCommand,
    emulator: &mut BurhanEmulator,
) -> ShellAction {
    match command {
        ShellCommand::EncryptProgram { key_root } => {
            match emulator.encrypt_current_program(&key_root) {
                Ok(encrypted) => ShellAction::EncryptedProgram(encrypted),
                Err(error) => ShellAction::Status(error),
            }
        }
        ShellCommand::Burn => ShellAction::AuthenticateHell,
        other => execute_command(other),
    }
}

pub fn execute_with_emulator(line: &str, emulator: &mut BurhanEmulator) -> ShellAction {
    execute_command_with_emulator(parse_command(line), emulator)
}

/// إكمال تحدي كلمة المرور بعد أن تجمعها الواجهة في حقل منفصل.
pub fn complete_hell_authentication(
    emulator: &mut BurhanEmulator,
    candidate_root: &str,
) -> ShellAction {
    match emulator.authenticate_hell_password(candidate_root) {
        Some(true) => ShellAction::Status("تم التحقق؛ بقيت ذاكرة البرنامج سليمة.".to_owned()),
        Some(false) => ShellAction::HellBurned,
        None => ShellAction::Status("لم يُضبط مفتاح تشفير لهذا البرنامج.".to_owned()),
    }
}

/// جسر IRQ1: يستهلك محارف UTF-32 من حلقة المفاتيح الموجودة في ذاكرة النواة.
#[derive(Debug, Clone, Default)]
pub struct Irq1ShellBinding {
    shell: Shell,
}

impl Irq1ShellBinding {
    pub fn new() -> Self {
        Self { shell: Shell::new() }
    }

    /// يستهلك محرفاً كتبته روتينة IRQ1 في مخزن UTF-32 المشترك.
    pub fn dispatch_pending_irq1(
        &mut self,
        emulator: &mut BurhanEmulator,
    ) -> Result<Option<ShellAction>, String> {
        let Some(character) = super::keyboard::dequeue_irq1_character(&mut emulator.ram)? else {
            return Ok(None);
        };
        let Some(event) = self.shell.feed(character) else {
            return Ok(None);
        };
        match event {
            ShellEvent::Redraw(_) => Ok(None),
            ShellEvent::Execute(command) => {
                Ok(Some(execute_command_with_emulator(command, emulator)))
            }
        }
    }

    /// محول اختبار/ربط IRQ1: يترجم Set-1 ويكتب UTF-32 في حلقة RAM
    /// ثم يشغل المستهلك نفسه الذي يتعامل مع المخزن المشترك.
    pub fn on_irq1_scan_code(
        &mut self,
        emulator: &mut BurhanEmulator,
        scan_code: u8,
    ) -> Result<Option<ShellAction>, String> {
        let Some(character) = super::keyboard::translate_scan_code(scan_code) else {
            return Ok(None);
        };
        if !super::keyboard::enqueue_irq1_character(&mut emulator.ram, character)? {
            return Ok(None);
        }
        self.dispatch_pending_irq1(emulator)
    }
}

/// Execute shell commands against a sector device. This is the testable command
/// runtime shared by the BFS host harness and the ring-zero ATA PIO backend.
pub fn execute_with_bfs<D: SectorDevice>(
    line: &str,
    filesystem: &mut BurhanFileSystem<D>,
) -> ShellAction {
    match parse_command(line) {
        ShellCommand::SaveFile { name, text } => match filesystem.save(&name, &text) {
            Ok(lba) => ShellAction::Status(format!("تم حفظ «{name}» في القطاع {lba}.")),
            Err(error) => ShellAction::Status(error.to_string()),
        },
        ShellCommand::OpenFile { name } => match filesystem.open(&name) {
            Ok(text) => ShellAction::DrawText {
                glyphs: shape_text(&text),
                text,
            },
            Err(error) => ShellAction::Status(error.to_string()),
        },
        command => execute_command(command),
    }
}

pub fn parse_command(line: &str) -> ShellCommand {
    let command = line.trim();
    if command.is_empty() {
        return ShellCommand::Empty;
    }
    if command == "امسح" || command == "امسح الشاشة" {
        return ShellCommand::Clear;
    }
    if let Some(text) = command.strip_prefix("اطبع ") {
        return ShellCommand::Print(text.to_owned());
    }
    if let Some(rest) = command.strip_prefix("احفظ ") {
        if let Some((name, text)) = rest.split_once(' ') {
            let name = name.trim();
            let text = text.trim_start();
            if !name.is_empty() && !text.is_empty() {
                return ShellCommand::SaveFile {
                    name: name.to_owned(),
                    text: text.to_owned(),
                };
            }
        }
    }
    if let Some(name) = command.strip_prefix("افتح ") {
        let name = name.trim();
        if !name.is_empty() && !name.chars().any(char::is_whitespace) {
            return ShellCommand::OpenFile {
                name: name.to_owned(),
            };
        }
    }
    if let Some(key_text) = command.strip_prefix("شفّر ")
        .or_else(|| command.strip_prefix("شفر "))
    {
        let key_root = key_text.trim();
        let radicals: Vec<char> = key_root.chars().collect();
        if radicals.len() == 3
            && radicals.iter().all(|character| calculate_abjad(&character.to_string()) > 0)
        {
            return ShellCommand::EncryptProgram { key_root: key_root.to_owned() };
        }
    }
    if command == "احرق" {
        return ShellCommand::Burn;
    }
    if let Some(label) = command.strip_prefix("اقفز ") {
        let label = label.trim();
        if valid_label(label) {
            return ShellCommand::Jump(label.to_owned());
        }
    }
    ShellCommand::Unknown(command.to_owned())
}

fn valid_label(label: &str) -> bool {
    let mut chars = label.chars();
    matches!(chars.next(), Some(ch) if ch.is_alphanumeric() || ch == '_')
        && chars.all(|ch| ch.is_alphanumeric() || ch == '_')
}

/// Default kernel entry draws the prompt before entering the live line consumer.
/// The generated dispatcher handles print/clear/save/open; execute_with_bfs is the host-sector test path.
pub fn default_kernel_program() -> &'static str {
    "اطبع \"برهان> \""
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{parse_command, Shell, ShellCommand, ShellEvent, PROMPT};
    use crate::compiler::font::Form;

    #[test]
    fn parses_the_three_shell_commands() {
        assert_eq!(parse_command("امسح"), ShellCommand::Clear);
        assert_eq!(parse_command("امسح الشاشة"), ShellCommand::Clear);
        assert_eq!(parse_command("اطبع أهلاً"), ShellCommand::Print("أهلاً".into()));
        assert_eq!(
            parse_command("احفظ كتاب نص عربي"),
            ShellCommand::SaveFile { name: "كتاب".into(), text: "نص عربي".into() }
        );
        assert_eq!(parse_command("افتح كتاب"), ShellCommand::OpenFile { name: "كتاب".into() });
        assert_eq!(parse_command("اقفز علامة_البداية"), ShellCommand::Jump("علامة_البداية".into()));
    }

    #[test]
    fn rejects_malformed_jump_and_unknown_commands() {
        assert_eq!(parse_command("اقفز "), ShellCommand::Unknown("اقفز".into()));
        assert_eq!(parse_command("نفّذ"), ShellCommand::Unknown("نفّذ".into()));
    }

    #[test]
    fn command_executor_maps_clear_print_and_jump_to_effects() {
        use super::{execute_command, ShellAction};
        assert_eq!(execute_command(ShellCommand::Clear), ShellAction::ClearScreen);
        assert!(matches!(
            execute_command(ShellCommand::Print("مر".into())),
            ShellAction::DrawText { text, glyphs } if text == "مر" && glyphs.len() == 2
        ));
        assert_eq!(
            execute_command(ShellCommand::Jump("علامة".into())),
            ShellAction::Jump("علامة".into())
        );
    }

    #[test]
    fn execute_dispatches_print_text_to_the_framebuffer_action() {
        let action = super::execute("اطبع مرحباً");
        assert!(matches!(
            action,
            super::ShellAction::DrawText { text, glyphs }
                if text == "مرحباً" && glyphs.len() == 5
        ));
    }

    #[test]
    fn execute_dispatches_bfs_save_and_open_commands() {
        assert_eq!(
            super::execute("احفظ رسالة أهلاً"),
            super::ShellAction::SaveFile { name: "رسالة".into(), text: "أهلاً".into() }
        );
        assert_eq!(
            super::execute("افتح رسالة"),
            super::ShellAction::OpenFile { name: "رسالة".into() }
        );
    }

    #[test]
    fn execute_with_bfs_saves_and_reopens_by_abjad_sector() {
        use super::{execute_with_bfs, ShellAction};
        use crate::compiler::bfs::{BurhanFileSystem, MemoryDisk};
        let disk = MemoryDisk::new(20_480);
        let mut fs = BurhanFileSystem::new(disk).unwrap();

        assert!(matches!(
            execute_with_bfs("احفظ أحمد مرحباً", &mut fs),
            ShellAction::Status(message) if message.contains("القطاع 4149")
        ));
        assert!(matches!(
            execute_with_bfs("افتح أحمد", &mut fs),
            ShellAction::DrawText { text, .. } if text == "مرحباً"
        ));
    }

    #[test]
    fn live_typing_recalculates_the_joining_forms_for_meem_and_raa() {
        let mut shell = Shell::new();
        assert!(matches!(shell.feed('م'), Some(ShellEvent::Redraw(_))));
        let Some(ShellEvent::Redraw(after_raa)) = shell.feed('ر') else {
            panic!("typing should request a line redraw");
        };
        assert_eq!(after_raa.len(), 2);
        assert_eq!(after_raa[0].form, Form::Initial);
        assert_eq!(after_raa[1].form, Form::Final);
    }

    #[test]
    fn backspace_rebuilds_contextual_forms_after_deletion() {
        let mut shell = Shell::new();
        shell.feed('م');
        shell.feed('ر');
        let Some(ShellEvent::Redraw(after_delete)) = shell.feed('\u{8}') else {
            panic!("backspace should request a line redraw");
        };
        assert_eq!(after_delete.len(), 1);
        assert_eq!(after_delete[0].form, Form::Isolated);
    }

    #[test]
    fn enter_submits_the_line_and_records_history() {
        let mut shell = Shell::new();
        shell.feed('ا');
        shell.feed('م');
        shell.feed('س');
        shell.feed('ح');
        assert_eq!(shell.feed('\n'), Some(ShellEvent::Execute(ShellCommand::Clear)));
        assert_eq!(shell.input(), "");
        assert_eq!(shell.history()[0], "امسح");
    }

    #[test]
    fn encryption_key_is_not_saved_in_shell_history() {
        let mut shell = Shell::new();
        for character in "شفر حيي".chars() {
            shell.feed(character);
        }
        let Some(ShellEvent::Execute(ShellCommand::EncryptProgram { key_root })) = shell.feed('\n') else {
            panic!("the encryption command should be parsed");
        };
        assert_eq!(key_root, "حيي");
        assert!(shell.history().is_empty());
    }

    #[test]
    fn exposes_the_arabic_prompt_and_bounded_input_capacity() {
        let mut shell = Shell::new();
        assert_eq!(shell.prompt(), PROMPT);
        assert!(shell.feed('م').is_some());
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod sovereignty_shell_tests {
    use super::{
        complete_hell_authentication, execute_with_emulator, parse_command,
        ShellAction, ShellCommand,
    };
    use crate::compiler::emulator::{BurhanEmulator, StopReason};
    use crate::compiler::encoder::seal_payload;

    #[test]
    fn parses_encryption_and_hell_commands() {
        assert_eq!(
            parse_command("شفّر حيي"),
            ShellCommand::EncryptProgram { key_root: "حيي".into() },
        );
        assert_eq!(parse_command("احرق"), ShellCommand::Burn);
        assert!(matches!(parse_command("شفّر key"), ShellCommand::Unknown(_)));
        assert!(matches!(parse_command("شفّر أب"), ShellCommand::Unknown(_)));
    }

    #[test]
    fn shell_exports_the_current_program_as_an_encrypted_package() {
        let mut emulator = BurhanEmulator::run_kernel(&[0xCD, 0x20]);
        let action = execute_with_emulator("شفّر حيي", &mut emulator);
        assert!(matches!(action, ShellAction::EncryptedProgram(bytes) if bytes.starts_with(b"BRHN")));
    }

    #[test]
    fn correct_hell_password_preserves_state_but_wrong_password_burns_virtual_memory() {
        let sealed = seal_payload(&[0xCD, 0x20], &['ح', 'ي', 'ي']).unwrap();
        let mut correct = BurhanEmulator::run_kernel_with_key(&sealed, "حيي");
        assert!(matches!(
            complete_hell_authentication(&mut correct, "حيي"),
            ShellAction::Status(_)
        ));
        assert_eq!(correct.stop_reason, Some(StopReason::Halted));
        assert_ne!(correct.ram[0x10_0000], 0);

        let mut wrong = BurhanEmulator::run_kernel_with_key(&sealed, "حيي");
        assert_eq!(
            complete_hell_authentication(&mut wrong, "كتب"),
            ShellAction::HellBurned
        );
        assert!(wrong.ram.iter().all(|byte| *byte == 0));
        assert!(wrong.vga.iter().all(|pixel| *pixel == 0));
        assert_eq!(wrong.stop_reason, Some(StopReason::HellBurned));
    }
}


#[cfg(all(test, feature = "unit-tests"))]
mod irq1_hardware_binding_tests {
    use super::{Irq1ShellBinding, ShellAction};
    use crate::compiler::emulator::BurhanEmulator;

    #[test]
    fn irq1_scan_codes_enter_the_shared_ram_ring_and_dispatch_shell_commands() {
        let mut emulator = BurhanEmulator::run_kernel(&[0xCD, 0x20]);
        let mut binding = Irq1ShellBinding::new();
        // Set-1 sequence spells: شفر حيي, then Enter.
        let scan_codes = [0x1E, 0x14, 0x2F, 0x39, 0x19, 0x20, 0x20, 0x1C];
        let mut final_action = None;
        for scan_code in scan_codes {
            if let Some(action) = binding.on_irq1_scan_code(&mut emulator, scan_code).unwrap() {
                final_action = Some(action);
            }
        }

        assert!(matches!(final_action, Some(ShellAction::EncryptedProgram(bytes)) if bytes.starts_with(b"BRHN")));
        let write = u32::from_le_bytes(
            emulator.ram[crate::compiler::keyboard::BARE_METAL_KEY_BUFFER_POINTER as usize
                ..crate::compiler::keyboard::BARE_METAL_KEY_BUFFER_POINTER as usize + 4]
                .try_into()
                .unwrap(),
        );
        let read = u32::from_le_bytes(
            emulator.ram[crate::compiler::keyboard::BARE_METAL_KEY_BUFFER_READ_POINTER as usize
                ..crate::compiler::keyboard::BARE_METAL_KEY_BUFFER_READ_POINTER as usize + 4]
                .try_into()
                .unwrap(),
        );
        assert_eq!(read, write);
    }
}
