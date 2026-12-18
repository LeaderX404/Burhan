//! BRHAPP1 stores the x86 payload followed by typed, length-prefixed constants.
//! Validate instruction boundaries and CALL/RET pairing before admitting code.
use super::{Program, Value};
use crate::compiler::emulator::STAGE1_MAX_OUTPUT_SIZE;

const HEADER: &[u8] = b"BRHAPP1\n";
const INVALID: &str = "حزمة تطبيق برهان غير صالحة";
pub const MAX_PACKAGE: usize = 1024 * 1024;

fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Result<&'a [u8], String> {
    let (part, rest) = bytes.split_at_checked(n).ok_or(INVALID)?;
    *bytes = rest;
    Ok(part)
}
fn word(bytes: &mut &[u8]) -> Result<u32, String> {
    Ok(u32::from_le_bytes(take(bytes, 4)?.try_into().unwrap()))
}

impl Program {
    pub fn pack(&self) -> Vec<u8> {
        let mut out = HEADER.to_vec();
        out.extend((self.code.len() as u32).to_le_bytes());
        out.extend(&self.code);
        for v in &self.constants {
            match v {
                Value::Text(s) => {
                    out.push(1);
                    out.extend((s.len() as u32).to_le_bytes());
                    out.extend(s.as_bytes());
                }
                Value::Int(i) => {
                    out.push(2);
                    out.extend(i.to_le_bytes());
                }
                Value::Real(x) => {
                    out.push(3);
                    out.extend(x.to_le_bytes());
                }
                _ => unreachable!("only numeric and text literals are pooled"),
            }
        }
        out
    }

    pub fn unpack(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() > MAX_PACKAGE {
            return Err(INVALID.into());
        }
        let mut rest = bytes.strip_prefix(HEADER).ok_or(INVALID)?;
        let len = word(&mut rest)? as usize;
        if len > STAGE1_MAX_OUTPUT_SIZE {
            return Err(INVALID.into());
        }
        let code = take(&mut rest, len)?.to_vec();
        let mut constants = vec![];
        while !rest.is_empty() {
            if constants.len() >= len / 7 {
                return Err(INVALID.into());
            }
            constants.push(match take(&mut rest, 1)?[0] {
                1 => {
                    let n = word(&mut rest)? as usize;
                    std::str::from_utf8(take(&mut rest, n)?)
                        .map_err(|_| INVALID)?
                        .into()
                }
                2 => Value::Int(i64::from_le_bytes(take(&mut rest, 8)?.try_into().unwrap())),
                3 => Value::finite(f64::from_le_bytes(take(&mut rest, 8)?.try_into().unwrap()))?,
                _ => return Err(INVALID.into()),
            })
        }
        let program = Self { code, constants };
        program.validate()?;
        Ok(program)
    }

    pub(super) fn validate(&self) -> Result<(), String> {
        let mut rest = self.code.as_slice();
        let mut starts = vec![false; rest.len()];
        let mut entries = vec![false; rest.len()];
        let mut jumps = vec![];
        let mut literals = 0;
        let mut after_jump = false;
        while rest != [0xcd, 0x20] {
            let pc = self.code.len() - rest.len();
            let opcode = take(&mut rest, 1)?[0];
            starts[pc] = true;
            match opcode {
                0xb8 => {
                    let id = word(&mut rest)?;
                    if take(&mut rest, 2)? != [0xcd, 0x31] {
                        return Err(INVALID.into());
                    }
                    match id / 1_000_000 {
                        0 if matches!(id, 0..=8 | 10..=23 | 25..=26 | 30..=56) => (),
                        1 | 2 => {
                            if id as usize % 1_000_000 != literals
                                || !matches!(
                                    (id / 1_000_000, self.constants.get(literals)),
                                    (1, Some(Value::Text(_)))
                                        | (2, Some(Value::Int(_) | Value::Real(_)))
                                )
                            {
                                return Err(INVALID.into());
                            }
                            literals += 1;
                        }
                        3..=6 | 9 | 10 => (),
                        7 if after_jump => entries[pc] = true,
                        8 if id == 8_000_000 && take(&mut rest, 1)? == [0xc3] => (),
                        _ => return Err(INVALID.into()),
                    }
                }
                0xe8 | 0xe9 | 0x81 => {
                    if opcode == 0x81
                        && !matches!(take(&mut rest, 7)?, [0xf8, 0, 0, 0, 0, 0x0f, 0x84 | 0x85])
                    {
                        return Err(INVALID.into());
                    }
                    let delta = word(&mut rest)? as i32;
                    let dest = (self.code.len() - rest.len())
                        .checked_add_signed(delta as isize)
                        .ok_or(INVALID)?;
                    jumps.push((dest, opcode == 0xe8));
                }
                _ => return Err(INVALID.into()),
            }
            after_jump = opcode == 0xe9;
        }
        starts[self.code.len() - 2] = true;
        for (dest, call) in jumps {
            if starts.get(dest) != Some(&true) || entries[dest] != call {
                return Err(INVALID.into());
            }
        }
        if literals != self.constants.len() {
            return Err(INVALID.into());
        }
        Ok(())
    }
}
