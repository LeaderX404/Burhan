//! Hosted Burhan programs. The frontend is itself a Burhan application.
//! Only Stage-1 assembly, its literal pool and the host ABI cross this boundary.
mod package;
pub use package::MAX_PACKAGE;
mod runtime;
mod stdlib;
pub use stdlib::{bundled_module, resolve_bundled_name, stdlib_version};
mod value;

use super::{
    bfs::BurhanFileSystem,
    emulator::{VirtualDisk, STAGE1_MAX_SOURCE_SIZE},
    guest,
};
use std::{
    io::{BufRead, Cursor, Write},
    sync::OnceLock,
};
use value::Value;

const SEED: &str = include_str!("../../../apps/compiler.stage1");
pub const SOURCE: &str = include_str!("../../../apps/compiler.burhan");
const COMPILE_LIMIT: usize = 100_000_000;
const PROGRAM_LIMIT: usize = 20_000_000;
pub type Disk = BurhanFileSystem<VirtualDisk>;

#[derive(Debug, PartialEq)]
pub struct Program {
    code: Vec<u8>,
    constants: Vec<Value>,
}

fn unescape(raw: &str) -> Result<String, String> {
    let mut s = String::new();
    let mut chars = raw.chars();
    while let Some(ch) = chars.next() {
        s.push(if ch == '\\' {
            match chars.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('"') => '"',
                Some('\\') => '\\',
                _ => return Err("تهريب غير صالح".into()),
            }
        } else {
            ch
        });
    }
    Ok(s)
}

fn assemble(assembly: &str) -> Result<Program, String> {
    let code =
        guest::compile_guest_source_with_payload(assembly.as_bytes(), &guest::load_seed()?, COMPILE_LIMIT)?;
    let mut constants = vec![];
    let mut line = 0;
    let mut lines = assembly.split('\n');
    while let Some(row) = lines.next() {
        if let Some(at) = row.strip_prefix("خدمة 9") {
            line = at.parse().unwrap_or(0);
        }
        if let Some(raw) = row.strip_prefix("#=") {
            let id = lines
                .next()
                .and_then(|s| s.strip_prefix("خدمة "))
                .and_then(|s| s.parse::<usize>().ok())
                .ok_or("ثابت بلا تعليمة")?;
            if id % 1_000_000 != constants.len() {
                return Err("ترتيب الثوابت غير صحيح".into());
            }
            constants.push(match id / 1_000_000 {
                1 => Value::Text(
                    unescape(
                        raw.strip_prefix('"')
                            .and_then(|s| s.strip_suffix('"'))
                            .ok_or("نص ثابت غير مغلق")?,
                    )?
                    .into(),
                ),
                2 => Value::parse(raw).map_err(|msg| format!("السطر {line} — {msg}"))?,
                _ => return Err("نوع ثابت غير معروف".into()),
            });
        }
    }
    let program = Program { code, constants };
    program.validate()?;
    Ok(program)
}

fn frontend() -> Result<&'static Program, String> {
    static FRONTEND: OnceLock<Result<Program, String>> = OnceLock::new();
    FRONTEND
        .get_or_init(|| assemble(SEED))
        .as_ref()
        .map_err(Clone::clone)
}

pub fn memory_disk() -> Disk {
    Disk::new(VirtualDisk::new()).expect("fixed-size Burhan disk")
}

fn translate(compiler: &Program, source: &str) -> Result<String, String> {
    if source.len() > STAGE1_MAX_SOURCE_SIZE || source.contains('\0') {
        return Err("حجم المصدر يتجاوز الحد أو يحتوي محرف الصفر".into());
    }
    let mut output = vec![];
    runtime::execute(
        compiler,
        &mut Cursor::new(source),
        &mut output,
        &mut memory_disk(),
        COMPILE_LIMIT,
    )?;
    String::from_utf8(output).map_err(|e| e.to_string())
}

pub fn lower(source: &str) -> Result<String, String> {
    if source.len() > STAGE1_MAX_SOURCE_SIZE || source.contains('\0') {
        return Err("حجم المصدر يتجاوز الحد أو يحتوي محرف الصفر".into());
    }
    translate(frontend()?, &stdlib::expand(source)?)
}
pub fn compile(source: &str) -> Result<Program, String> {
    assemble(&lower(source)?)
}

impl Program {
    pub fn bytes(&self) -> &[u8] {
        &self.code
    }
    pub fn run(
        &self,
        input: &mut dyn BufRead,
        output: &mut dyn Write,
        files: &mut Disk,
    ) -> Result<(), String> {
        runtime::execute(self, input, output, files, PROGRAM_LIMIT)
    }
    pub fn capture(&self, input: &str) -> Result<String, String> {
        let mut output = vec![];
        self.run(&mut Cursor::new(input), &mut output, &mut memory_disk())?;
        String::from_utf8(output).map_err(|e| e.to_string())
    }
}

/// Every successor must compile the frontend and a separate executable probe.
pub fn verify() -> Result<usize, String> {
    let mut current = frontend()?;
    let mut successor;
    let mut previous = None;
    for generation in 1..=3 {
        let probe = assemble(&translate(
            current,
            "دالة ضعف(س)\nأرجع س * ٢\nنهاية\nاطبع ضعف(٢١)",
        )?)?;
        if probe.capture("")? != "42" || previous.as_ref().is_some_and(|p| p != &probe) {
            return Err(format!("فشل اختبار التطبيق بالجيل {generation}"));
        }
        previous = Some(probe);
        let text = translate(current, SOURCE)?;
        if text != SEED {
            let at = text
                .bytes()
                .zip(SEED.bytes())
                .take_while(|(a, b)| a == b)
                .count();
            return Err(format!("اختلف نص الجيل {generation} عند البايت {at}"));
        }
        successor = assemble(&text)?;
        if successor.pack() != frontend()?.pack() {
            return Err(format!("اختلفت الحمولة أو الثوابت بعد الجيل {generation}"));
        }
        current = &successor;
    }
    Ok(current.code.len())
}
