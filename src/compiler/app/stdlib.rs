//! A closed, embedded catalog. Library code runs as ordinary Burhan source.
use std::borrow::Cow;

pub(super) const PREFIX: &str = "برهان/";
const TEXT: &str = include_str!("../../../apps/lib/text.burhan");
const TABLE: &str = include_str!("../../../apps/lib/csv.burhan");
const MONEY: &str = include_str!("../../../apps/lib/money.burhan");
const LOGIC: &str = include_str!("../../../apps/lib/istidlal.burhan");
const NO_DEPS: &[&str] = &[];
const TEXT_DEP: &[&str] = &["نصوص"];

/// The release snapshot bundled into this compiler.
pub fn stdlib_version() -> &'static str {
    include_str!("../../../stdlib/VERSION").trim()
}

/// Recognize only the reserved bundled namespace; never map it to a disk path.
pub fn resolve_bundled_name(name: &str) -> Result<Option<&str>, String> {
    if let Some(module) = name.strip_prefix(PREFIX) {
        return Ok(Some(module));
    }
    let Some(pinned) = name.strip_prefix("برهان@") else {
        return Ok(None);
    };
    let (version, module) = pinned
        .split_once('/')
        .filter(|(version, module)| !version.is_empty() && !module.is_empty())
        .ok_or("صيغة الإصدار هي «برهان@إصدار/وحدة»")?;
    if version != stdlib_version() {
        return Err(format!(
            "نسخة مكتبة برهان المطلوبة «{version}» لا تطابق النسخة المضمّنة «{}»",
            stdlib_version()
        ));
    }
    Ok(Some(module))
}


/// Bundled sources and their dependency names, before user code.
pub fn bundled_module(module: &str) -> Option<(&'static str, &'static [&'static str])> {
    match module {
        "نصوص" => Some((TEXT, NO_DEPS)),
        "جداول" => Some((TABLE, NO_DEPS)),
        "مال" => Some((MONEY, TEXT_DEP)),
        "منطق" => Some((LOGIC, NO_DEPS)),
        _ => None,
    }
}

fn insert<'a>(name: &'a str, output: &mut String, seen: &mut Vec<&'a str>) -> Result<(), String> {
    let (source, deps) =
        bundled_module(name).ok_or_else(|| format!("وحدة مضمّنة غير معروفة «برهان/{name}»"))?;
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
            let module = resolve_bundled_name(name)
                .map_err(|error| format!("السطر {} — {error}", row + 1))?
                .ok_or_else(|| {
                    format!("السطر {} — استيراد الملفات المحلية متاح من سطر الأوامر فقط", row + 1)
                })?;
            insert(module, &mut expanded, &mut seen)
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
