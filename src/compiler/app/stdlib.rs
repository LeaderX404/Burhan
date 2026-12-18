//! A closed, embedded catalog. Library code runs as ordinary Burhan source.
use std::borrow::Cow;

pub(super) const PREFIX: &str = "برهان/";
const TEXT: &str = include_str!("../../../apps/lib/text.burhan");
const TABLE: &str = include_str!("../../../apps/lib/csv.burhan");
const MONEY: &str = include_str!("../../../apps/lib/money.burhan");
const LOGIC: &str = include_str!("../../../apps/lib/istidlal.burhan");
const NO_DEPS: &[&str] = &[];
const TEXT_DEP: &[&str] = &["برهان/نصوص"];

/// Bundled sources and their dependency names, before user code.
pub fn bundled_module(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    match name {
        "برهان/نصوص" => Some((TEXT, NO_DEPS)),
        "برهان/جداول" => Some((TABLE, NO_DEPS)),
        "برهان/مال" => Some((MONEY, TEXT_DEP)),
        "برهان/منطق" => Some((LOGIC, NO_DEPS)),
        _ => None,
    }
}

fn insert<'a>(name: &'a str, output: &mut String, seen: &mut Vec<&'a str>) -> Result<(), String> {
    let (source, deps) =
        bundled_module(name).ok_or_else(|| format!("وحدة مضمّنة غير معروفة «{name}»"))?;
    if seen.contains(&name) {
        return Ok(());
    }
    seen.push(name);
    for dependency in deps {
        insert(dependency, output, seen)?;
    }
    output.push_str(source);
    output.push('\n');
    Ok(())
}

pub(super) fn expand(source: &str) -> Result<Cow<'_, str>, String> {
    if !source.contains("استورد") {
        return Ok(Cow::Borrowed(source));
    }
    let mut expanded = String::new();
    let mut seen = Vec::new();
    let mut header = true;
    for (row, line) in source.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(tail) = trimmed
            .strip_prefix("استورد")
            .filter(|s| s.starts_with(char::is_whitespace))
        {
            let invalid = || {
                format!(
                    "السطر {} — الاستيراد يتطلب اسم وحدة مقتبسًا في بداية الملف",
                    row + 1
                )
            };
            let (name, rest) = tail
                .trim_start()
                .strip_prefix('"')
                .and_then(|s| s.split_once('"'))
                .ok_or_else(invalid)?;
            if !header || name.is_empty()
                || !(rest.trim().is_empty() || rest.trim_start().starts_with('#'))
            {
                return Err(invalid());
            }
            if !name.starts_with(PREFIX) {
                return Err(format!("السطر {} — استيراد الملفات المحلية متاح من سطر الأوامر فقط", row + 1));
            }
            insert(name, &mut expanded, &mut seen)
                .map_err(|error| format!("السطر {} — {error}", row + 1))?;
        } else {
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                header = false;
            }
            expanded.push_str(line);
            expanded.push('\n');
        }
    }
    if seen.is_empty() {
        return Ok(Cow::Borrowed(source));
    }
    Ok(Cow::Owned(expanded))
}
