//! INT 31h is enabled only for application payloads. CALL/RET and branches
//! run on x86. A separate value stack preserves operands across calls.
use super::{
    value::Value::{self, *},
    Program,
};
use crate::compiler::{
    bfs::{BfsError, BurhanFileSystem},
    emulator::{BurhanEmulator, StopReason, VirtualDisk},
    guest,
};
use std::{
    collections::BTreeMap,
    io::{BufRead, Read, Write},
    sync::Arc,
};

type Result<T> = std::result::Result<T, String>;
type Files = BurhanFileSystem<VirtualDisk>;
const IO_LIMIT: usize = 4 * 1024 * 1024;
const INDEX_ERROR: &str = "الفهرس خارج الحدود";

#[derive(Default)]
struct Frame {
    locals: Vec<Option<Value>>,
    base: usize,
    line: u32,
}

// Handles allow shared mutable collections, including cycles. The entire
// arena is dropped with one execution. Allocation work has a hard ceiling.
struct Runtime<'a> {
    program: &'a Program,
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
    files: &'a mut Files,
    frames: Vec<Frame>,
    stack: Vec<Value>,
    lists: Vec<Vec<Value>>,
    maps: Vec<BTreeMap<Arc<str>, Value>>,
    budget: usize,
    remaining_output: usize,
}

pub(super) fn execute(
    program: &Program,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    files: &mut Files,
    limit: usize,
) -> Result<()> {
    let mut machine = Runtime {
        program,
        input,
        output,
        files,
        frames: vec![Frame::default()],
        stack: vec![],
        lists: vec![],
        maps: vec![],
        budget: 128 * 1024 * 1024,
        remaining_output: IO_LIMIT,
    };
    let mut failure = None;
    let stop = BurhanEmulator::run_application(&program.code, limit, &mut |id| match machine
        .service(id)
    {
        Ok(n) => Some(n),
        Err(msg) => {
            failure = Some(if id == 40 { msg } else { machine.error(&msg) });
            None
        }
    });
    if let Some(msg) = failure {
        return Err(msg);
    }
    match stop {
        Some(StopReason::Halted) if machine.frames.len() == 1 && machine.stack.is_empty() => {
            output.flush().map_err(|e| e.to_string())
        }
        Some(StopReason::StepLimit) => Err(machine.error("تجاوز حد خطوات التنفيذ")),
        _ => Err(machine.error(&format!("توقف غير سليم للمحاكي {stop:?}"))),
    }
}

impl Runtime<'_> {
    fn error(&self, msg: &str) -> String {
        let lines = self
            .frames
            .iter()
            .rev()
            .take(8)
            .map(|f| f.line.to_string())
            .collect::<Vec<_>>()
            .join(" ← ");
        format!("السطر {lines} — {msg}")
    }
    fn charge(&mut self, bytes: usize) -> Result<()> {
        self.budget = self
            .budget
            .checked_sub(bytes)
            .ok_or("تجاوز ميزانية الذاكرة والعمل")?;
        Ok(())
    }
    fn list(&mut self, values: Vec<Value>) -> Result<Value> {
        self.charge(64 + values.len() * 32)?;
        self.lists.push(values);
        Ok(List(self.lists.len() - 1))
    }
    fn truth(&self, v: &Value) -> bool {
        match v {
            Nil => false,
            Bool(b) => *b,
            Int(i) => *i != 0,
            Real(x) => *x != 0.0,
            Text(s) => !s.is_empty(),
            List(i) => !self.lists[*i].is_empty(),
            Map(i) => !self.maps[*i].is_empty(),
        }
    }
    fn display(&self, v: &Value, out: &mut String, depth: usize) -> Result<()> {
        if depth > 32 || out.len() > IO_LIMIT {
            return Err("بنية دورية أو كبيرة".into());
        }
        match v {
            Nil => out.push_str("لاشيء"),
            Bool(b) => out.push_str(if *b { "حق" } else { "باطل" }),
            Int(n) => out.push_str(&n.to_string()),
            Real(n) => out.push_str(&n.to_string()),
            Text(s) => out.push_str(s),
            List(i) => {
                out.push('[');
                for (k, item) in self.lists[*i].iter().enumerate() {
                    if k != 0 {
                        out.push_str("، ")
                    }
                    self.display(item, out, depth + 1)?;
                }
                out.push(']');
            }
            Map(i) => {
                out.push('{');
                for (k, (key, item)) in self.maps[*i].iter().enumerate() {
                    if k != 0 {
                        out.push_str("، ")
                    }
                    out.push_str(key);
                    out.push_str(": ");
                    self.display(item, out, depth + 1)?;
                }
                out.push('}');
            }
        }
        Ok(())
    }
    fn pop(&mut self) -> Result<Value> {
        if self.stack.len() <= self.frames.last().unwrap().base {
            return Err("مكدس القيم فارغ".into());
        }
        Ok(self.stack.pop().unwrap())
    }
    fn take(&mut self, n: usize) -> Result<Vec<Value>> {
        let index = self
            .stack
            .len()
            .checked_sub(n)
            .filter(|i| *i >= self.frames.last().unwrap().base)
            .ok_or("وسائط ناقصة")?;
        Ok(self.stack.split_off(index))
    }
    fn print(&mut self, s: &str) -> Result<()> {
        self.remaining_output = self
            .remaining_output
            .checked_sub(s.len())
            .ok_or("تجاوز سعة الخرج")?;
        self.output
            .write_all(s.as_bytes())
            .map_err(|e| e.to_string())
    }
    fn read(&mut self, all: bool) -> Result<Value> {
        self.output.flush().map_err(|e| e.to_string())?;
        let mut s = String::new();
        let mut input = (&mut *self.input).take((IO_LIMIT + 1) as u64);
        let size = if all {
            input.read_to_string(&mut s)
        } else {
            input.read_line(&mut s)
        }
        .map_err(|e| e.to_string())?;
        if size > IO_LIMIT {
            return Err("المدخل كبير جدا".into());
        }
        self.charge(size + 16)?;
        if !all {
            if size == 0 {
                return Ok(Nil);
            }
            if s.ends_with('\n') {
                s.pop();
                if s.ends_with('\r') {
                    s.pop();
                }
            }
        }
        Ok(Text(s.into()))
    }
    // The high digits encode the operation, the low six encode its operand.
    // Services 0..=57 have no inline operand. See docs/SELF_HOSTING.md.
    fn service(&mut self, id: u32) -> Result<u32> {
        let n = (id % 1_000_000) as usize;
        if self.stack.len() > 65536 {
            return Err("تجاوز مكدس القيم".into());
        }
        let result = match id / 1_000_000 {
            0 => match id {
                0 => {
                    self.pop()?;
                    return Ok(0);
                }
                1 => Nil,
                2 => Bool(true),
                3 => Bool(false),
                4 => Int(0).arithmetic(17, &self.pop()?)?,
                5..=7 => {
                    let v = self.pop()?;
                    let b = self.truth(&v);
                    if id == 6 {
                        return Ok(b as u32);
                    }
                    Bool(if id == 5 { !b } else { b })
                }
                8 => {
                    let v = self.pop()?;
                    self.stack.push(v.clone());
                    v
                }
                10..=21 => {
                    let b = self.pop()?;
                    let a = self.pop()?;
                    if let (16, Text(x), Text(y)) = (id, &a, &b) {
                        if x.len() + y.len() > IO_LIMIT {
                            return Err("تجاوز ميزانية طول النص".into());
                        }
                        self.charge(x.len() + y.len() + 16)?;
                        Text(format!("{x}{y}").into())
                    } else {
                        if let (Text(x), Text(y)) = (&a, &b) {
                            self.charge(x.len().min(y.len()))?;
                        }
                        a.arithmetic(id, &b)?
                    }
                }
                22 => {
                    let key = self.pop()?;
                    match self.pop()? {
                        List(i) => self.lists[i].get(key.index()?).ok_or(INDEX_ERROR)?.clone(),
                        Map(i) => {
                            let name = key.string()?;
                            self.charge(name.len())?;
                            self.maps[i]
                                .get(name)
                                .ok_or_else(|| format!("مفتاح غير موجود «{name}»"))?
                                .clone()
                        }
                        Text(s) => {
                            self.charge(s.len())?;
                            Text(
                                s.chars()
                                    .nth(key.index()?)
                                    .ok_or(INDEX_ERROR)?
                                    .to_string()
                                    .into(),
                            )
                        }
                        _ => return Err("القيمة غير قابلة للفهرسة".into()),
                    }
                }
                23 => {
                    let value = self.pop()?;
                    let key = self.pop()?;
                    match self.pop()? {
                        List(i) => *self.lists[i].get_mut(key.index()?).ok_or(INDEX_ERROR)? = value,
                        Map(i) => {
                            let Text(name) = key else {
                                return Err("مفتاح القاموس يجب أن يكون نصا".into());
                            };
                            self.charge(128 + name.len())?;
                            self.maps[i].insert(name, value);
                        }
                        _ => return Err("الإسناد يتطلب قائمة أو قاموسا".into()),
                    }
                    return Ok(0);
                }
                25 => {
                    let mut s = String::new();
                    let v = self.pop()?;
                    self.display(&v, &mut s, 0)?;
                    self.print(&s)?;
                    return Ok(0);
                }
                26 => {
                    self.print("\n")?;
                    return Ok(0);
                }
                30..=57 => self.builtin(id)?,
                _ => return Err(format!("خدمة غير معروفة {id}")),
            },
            1 | 2 => self
                .program
                .constants
                .get(n)
                .ok_or("ثابت غير موجود")?
                .clone(),
            3 | 5 => {
                let frame = if id < 4_000_000 {
                    self.frames.last().unwrap()
                } else {
                    &self.frames[0]
                };
                frame
                    .locals
                    .get(n)
                    .and_then(Option::as_ref)
                    .ok_or("قراءة متغير قبل تهيئته")?
                    .clone()
            }
            4 => {
                let v = self.pop()?;
                let len = self.frames.last().unwrap().locals.len();
                if n >= len {
                    self.charge((n + 1 - len) * 32)?;
                    self.frames.last_mut().unwrap().locals.resize(n + 1, None);
                }
                self.frames.last_mut().unwrap().locals[n] = Some(v);
                return Ok(0);
            }
            6 => {
                let values = self.take(n)?;
                self.list(values)?
            }
            7 => {
                if self.frames.len() >= 1024 {
                    return Err("تجاوز عمق الاستدعاء".into());
                }
                let args = self.take(n)?;
                self.charge(32 * n + 32)?;
                self.frames.push(Frame {
                    locals: args.into_iter().map(Some).collect(),
                    base: self.stack.len(),
                    line: 0,
                });
                return Ok(0);
            }
            8 => {
                if self.frames.len() == 1
                    || self.stack.len() != self.frames.last().unwrap().base + 1
                {
                    return Err("عودة غير متوازنة".into());
                }
                self.frames.pop();
                return Ok(0);
            }
            9 => {
                self.frames.last_mut().unwrap().line = n as u32;
                return Ok(0);
            }
            10 => {
                self.charge(64 + n * 128)?;
                let pairs = self.take(n * 2)?;
                let mut map = BTreeMap::new();
                for p in pairs.chunks_exact(2) {
                    let Text(name) = &p[0] else {
                        return Err("مفتاح القاموس يجب أن يكون نصا".into());
                    };
                    self.charge(name.len())?;
                    map.insert(name.clone(), p[1].clone());
                }
                self.maps.push(map);
                Map(self.maps.len() - 1)
            }
            _ => return Err("رقم خدمة غير صالح".into()),
        };
        self.stack.push(result);
        Ok(0)
    }

    fn builtin(&mut self, id: u32) -> Result<Value> {
        if id == 38 || id == 39 {
            return self.read(id == 39);
        }
        let c = if matches!(id, 45 | 49) {
            self.pop()?
        } else {
            Nil
        };
        let b = if matches!(id, 33 | 35 | 37 | 42 | 44..=46 | 49 | 50) {
            self.pop()?
        } else {
            Nil
        };
        let a = self.pop()?;
        Ok(match id {
            57 => {
                let source = guest::line_terminated_source(a.string()?);
                // Budget the nested guest run independently of the app instruction counter.
                self.charge(64 * 1024 * 1024 + source.len() * 64)?;
                let bytes = guest::compile_guest_source_with_payload(
                    source.as_bytes(),
                    &guest::load_seed()?,
                    100_000_000,
                )?;
                self.list(bytes.into_iter().map(|byte| Int(i64::from(byte))).collect())?
            }
            30 => Int(match a {
                Text(s) => {
                    self.charge(s.len())?;
                    s.chars().count()
                }
                List(i) => self.lists[i].len(),
                Map(i) => self.maps[i].len(),
                _ => return Err("لا طول لهذه القيمة".into()),
            } as i64),
            31 => {
                let mut s = String::new();
                self.display(&a, &mut s, 0)?;
                self.charge(s.len() + 16)?;
                Text(s.into())
            }
            32 | 56 => {
                if let Text(s) = &a {
                    self.charge(s.len())?
                }
                let parsed = match a {
                    Int(_) | Real(_) => Ok(a),
                    Text(s) => Value::parse(&s),
                    _ => Err("تعذر التحويل إلى عدد".into()),
                };
                if id == 56 {
                    parsed.unwrap_or(Nil)
                } else {
                    parsed?
                }
            }
            33 => {
                let List(i) = a else {
                    return Err("توقعت قائمة".into());
                };
                self.charge(32)?;
                self.lists[i].push(b);
                Nil
            }
            34 => {
                let Map(i) = a else {
                    return Err("توقعت قاموسا".into());
                };
                self.list(self.maps[i].keys().cloned().map(Text).collect())?
            }
            35 => Bool(match a {
                List(i) => {
                    self.charge(self.lists[i].len())?;
                    self.lists[i].iter().any(|x| x.equal(&b))
                }
                Map(i) => {
                    let name = b.string()?;
                    self.charge(name.len())?;
                    self.maps[i].contains_key(name)
                }
                Text(s) => {
                    self.charge(s.len())?;
                    s.contains(b.string()?)
                }
                _ => return Err("توقعت قائمة أو قاموسا أو نصا".into()),
            }),
            36 | 44 => {
                let s = a.string()?;
                let sep = if id == 44 { b.string()? } else { "" };
                let count = if sep.is_empty() {
                    s.chars().count()
                } else {
                    s.split(sep).count()
                };
                self.charge(s.len() + count * 32)?;
                self.list(if sep.is_empty() {
                    s.chars().map(|ch| Text(ch.to_string().into())).collect()
                } else {
                    s.split(sep).map(Value::from).collect()
                })?
            }
            37 => {
                let List(i) = a else {
                    return Err("توقعت قائمة".into());
                };
                let sep = b.string()?;
                let mut s = String::new();
                for (k, v) in self.lists[i].iter().enumerate() {
                    if k > 0 {
                        s.push_str(sep)
                    }
                    s.push_str(v.string()?);
                    if s.len() > IO_LIMIT {
                        return Err("تجاوز طول النص".into());
                    }
                }
                self.charge(s.len() + 16)?;
                Text(s.into())
            }
            40 => return Err(a.string()?.into()),
            41 => a.kind().into(),
            42 => match a {
                List(i) => {
                    let k = b.index()?;
                    if k >= self.lists[i].len() {
                        return Err(INDEX_ERROR.into());
                    }
                    self.charge(self.lists[i].len() - k)?;
                    self.lists[i].remove(k)
                }
                Map(i) => self.maps[i].remove(b.string()?).unwrap_or(Nil),
                _ => return Err("توقعت قائمة أو قاموسا".into()),
            },
            43 => {
                let List(i) = a else {
                    return Err("توقعت قائمة".into());
                };
                let mut v = self.lists[i].clone();
                for item in &v {
                    if let Text(s) = item {
                        self.charge(s.len())?
                    }
                }
                if let Some(first) = v.first() {
                    for item in &v {
                        first.order(item)?;
                    }
                }
                v.sort_by(|x, y| x.order(y).expect("validated homogeneous ordering"));
                self.list(v)?
            }
            45 => {
                let (lo, hi) = (b.index()?, c.index()?);
                if lo > hi {
                    return Err(INDEX_ERROR.into());
                }
                match a {
                    List(i) => self.list(self.lists[i].get(lo..hi).ok_or(INDEX_ERROR)?.to_vec())?,
                    Text(s) => {
                        self.charge(s.len() + 16)?;
                        if hi > s.chars().count() {
                            return Err(INDEX_ERROR.into());
                        }
                        Text(s.chars().skip(lo).take(hi - lo).collect::<String>().into())
                    }
                    _ => return Err("توقعت قائمة أو نصا".into()),
                }
            }
            46 => {
                let (lo, hi) = (a.integer()?, b.integer()?);
                if hi.saturating_sub(lo) > 1_000_000 {
                    return Err("مدى أكبر من المسموح".into());
                }
                self.list((lo..hi).map(Int).collect())?
            }
            47 => {
                let ch = a.string()?.chars().next().ok_or("توقعت حرفا")?;
                if matches!(ch,'0'..='9'|'٠'..='٩'|'۰'..='۹') {
                    "عدد"
                } else if ch.is_alphabetic() || matches!(ch, '_' | '\u{064b}'..='\u{065f}') {
                    "اسم"
                } else {
                    "آخر"
                }
                .into()
            }
            48 => {
                let s = a.string()?.trim();
                self.charge(s.len() + 16)?;
                s.into()
            }
            49 => {
                let (s, from, to) = (a.string()?, b.string()?, c.string()?);
                self.charge(s.len() + from.len())?;
                let size = s.len().saturating_add(
                    s.matches(from)
                        .count()
                        .saturating_mul(to.len().saturating_sub(from.len())),
                );
                if size > IO_LIMIT {
                    return Err("تجاوز طول النص".into());
                }
                self.charge(size + 16)?;
                Text(s.replace(from, to).into())
            }
            50 => {
                self.charge(a.string()?.len() + b.string()?.len())?;
                self.files
                    .save(a.string()?, b.string()?)
                    .map_err(|e| e.to_string())?;
                Nil
            }
            51 | 52 => {
                self.charge(a.string()?.len())?;
                match self.files.open(a.string()?) {
                    Ok(_) if id == 52 => Bool(true),
                    Ok(s) => {
                        self.charge(s.len() + 16)?;
                        Text(s.into())
                    }
                    Err(BfsError::NotFound) if id == 52 => Bool(false),
                    Err(e) => return Err(e.to_string()),
                }
            }
            53 => Value::finite(a.real()?.sqrt())?,
            54 => match a {
                Int(i) => Int(i.checked_abs().ok_or("تجاوز مجال العدد الصحيح")?),
                _ => Value::finite(a.real()?.abs())?,
            },
            55 => match a {
                Int(_) => a,
                _ => Value::finite(a.real()?.round())?,
            },
            _ => return Err("خدمة غير معروفة".into()),
        })
    }
}
