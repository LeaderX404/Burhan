//! Native-only file handling. Imported modules are restricted to the source
//! tree or the embedded Burhan standard library. Guest programs see only a dedicated BFS image, never native paths.
use burhan_web::compiler::{
    app::{self, Disk, Program},
    emulator::{VirtualDisk, STAGE1_MAX_SOURCE_SIZE, VIRTUAL_DISK_SIZE},
};
use std::{
    collections::HashSet,
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

const USAGE:&str="run file.burhan [--disk data.bfs] | check file.burhan | lower file.burhan | compile file.burhan file.brh | exec file.brh [--disk data.bfs] | verify-apps";
const MAGIC: &[u8] = b"BurhanAppDisk1\n";

fn read(path: &Path, max: usize) -> Result<Vec<u8>, String> {
    let file = fs::File::open(path).map_err(|e| format!("{} — {e}", path.display()))?;
    if !file.metadata().map_err(|e| e.to_string())?.is_file() {
        return Err("توقعت ملفا عاديا".into());
    }
    let mut data = vec![];
    file.take(max as u64 + 1)
        .read_to_end(&mut data)
        .map_err(|e| e.to_string())?;
    if data.len() > max {
        return Err(format!("{} أكبر من {max} بايت", path.display()));
    }
    Ok(data)
}

#[derive(Default)]
struct Sources {
    text: String,
    lines: Vec<(usize, usize)>,
    paths: Vec<PathBuf>,
    active: HashSet<PathBuf>,
    seen: HashSet<PathBuf>,
    bundled: HashSet<String>,
    bytes: usize,
}

impl Sources {
    fn load_bundled(&mut self, name: &str) -> Result<(), String> {
        let (source, dependencies) =
            app::bundled_module(name).ok_or_else(|| format!("وحدة مضمّنة غير معروفة «برهان/{name}»"))?;
        if !self.bundled.insert(name.to_owned()) {
            return Ok(());
        }
        for dependency in dependencies {
            self.load_bundled(dependency)?;
        }
        if self.paths.len() >= 256 || source.len() > STAGE1_MAX_SOURCE_SIZE - self.bytes {
            return Err("تجاوز حد الوحدات أو مساحة المصدر".into());
        }
        let index = self.paths.len();
        self.paths.push(PathBuf::from("برهان").join(name));
        self.bytes += source.len();
        for (row, line) in source.lines().enumerate() {
            self.text.push_str(line);
            self.text.push('\n');
            self.lines.push((index, row + 1));
        }
        Ok(())
    }

    fn load(&mut self, root: &Path, path: PathBuf) -> Result<(), String> {
        if !path.starts_with(root) || path.extension().and_then(|p| p.to_str()) != Some("burhan") {
            return Err("ملف المصدر يجب أن يكون بامتداد .burhan داخل مجلد المشروع".into());
        }
        if self.seen.contains(&path) {
            return Ok(());
        }
        if self.active.len() >= 32 || self.paths.len() >= 256 {
            return Err("تجاوز حد الوحدات".into());
        }
        if !self.active.insert(path.clone()) {
            return Err(format!("استيراد دائري في {}", path.display()));
        }
        let index = self.paths.len();
        self.paths.push(path.clone());
        let data = read(&path, STAGE1_MAX_SOURCE_SIZE - self.bytes)?;
        self.bytes += data.len();
        let text = std::str::from_utf8(&data).map_err(|e| format!("{} — {e}", path.display()))?;
        let mut header = true;
        for (row, line) in text.lines().enumerate() {
            let trimmed = line.trim();
            if let Some(tail) = trimmed
                .strip_prefix("استورد")
                .filter(|s| s.starts_with(char::is_whitespace))
            {
                let invalid = || {
                    format!(
                        "{}:{} — الاستيراد يتطلب مسارا مقتبسا في بداية الملف",
                        path.display(),
                        row + 1
                    )
                };
                let (name, rest) = tail
                    .trim_start()
                    .strip_prefix('"')
                    .and_then(|s| s.split_once('"'))
                    .ok_or_else(invalid)?;
                if !header
                    || name.is_empty()
                    || Path::new(name).is_absolute()
                    || !(rest.trim().is_empty() || rest.trim_start().starts_with('#'))
                {
                    return Err(invalid());
                }
                let bundled = app::resolve_bundled_name(name)
                    .map_err(|e| format!("{}:{} — {e}", path.display(), row + 1))?;
                if let Some(module) = bundled {
                    self.load_bundled(module)
                        .map_err(|e| format!("{}:{} — {e}", path.display(), row + 1))?;
                    continue;
                }
                let child = path
                    .parent()
                    .unwrap()
                    .join(name)
                    .canonicalize()
                    .map_err(|e| format!("{}:{} — {name} — {e}", path.display(), row + 1))?;
                self.load(root, child)?;
                continue;
            }
            if !trimmed.is_empty() && !trimmed.starts_with('#') {
                header = false
            }
            self.text.push_str(line);
            self.text.push('\n');
            self.lines.push((index, row + 1));
        }
        self.active.remove(&path);
        self.seen.insert(path);
        Ok(())
    }
    fn diagnostic(&self, message: String) -> String {
        if let Some(n) = message
            .strip_prefix("السطر ")
            .and_then(|s| s.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|s| s.parse::<usize>().ok())
        {
            if let Some(&(file, row)) = self.lines.get(n.saturating_sub(1)) {
                return format!("{}:{} — {message}", self.paths[file].display(), row);
            }
        }
        message
    }
}

fn execute(program: &Program, options: &[String]) -> Result<(), String> {
    let path = match options {
        [] => None,
        [flag, name] if flag == "--disk" => Some(Path::new(name)),
        _ => return Err(USAGE.into()),
    };
    let mut disk = app::memory_disk();
    if let Some(path) = path {
        match fs::symlink_metadata(path) {
            Ok(metadata) => {
                if !metadata.is_file() {
                    return Err("قرص التطبيقات يتطلب ملفا عاديا".into());
                }
                let data = read(path, VIRTUAL_DISK_SIZE)?;
                if !data.starts_with(MAGIC) {
                    return Err("رفض الكتابة فوق ملف ليس قرص تطبيقات برهان".into());
                }
                disk = Disk::new(VirtualDisk::from_image(&data)?).map_err(|e| e.to_string())?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let mut sector = [0; 512];
                sector[..MAGIC.len()].copy_from_slice(MAGIC);
                disk.device_mut().write_sector(0, &sector);
            }
            Err(e) => return Err(e.to_string()),
        }
    }
    program.run(&mut io::stdin().lock(), &mut io::stdout().lock(), &mut disk)?;
    if let Some(path) = path {
        let tmp = path.with_extension(format!("bfs.{}.tmp", std::process::id()));
        let mut file = fs::File::create_new(&tmp).map_err(|e| e.to_string())?;
        let result = file
            .write_all(disk.device().as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = result.and_then(|_| fs::rename(&tmp, path)) {
            let _ = fs::remove_file(tmp);
            return Err(e.to_string());
        }
    }
    Ok(())
}

pub fn command(args: &[String]) -> Result<(), String> {
    if args == ["verify-apps"] {
        let size = app::verify()?;
        println!("تطابقت الأجيال الثلاثة لمترجم التطبيقات في النص والثوابت و{size} بايت من x86 وأعطت جميعها 42.");
        return Ok(());
    }
    let [op, name, options @ ..] = args else {
        return Err(USAGE.into());
    };
    if op == "exec" {
        return execute(
            &Program::unpack(&read(Path::new(name), app::MAX_PACKAGE)?)?,
            options,
        );
    }
    let path = Path::new(name)
        .canonicalize()
        .map_err(|e| format!("{name} — {e}"))?;
    let mut source = Sources::default();
    source.load(path.parent().ok_or(USAGE)?, path.clone())?;
    if op == "lower" && options.is_empty() {
        let output = app::lower(&source.text).map_err(|e| source.diagnostic(e))?;
        return io::stdout()
            .write_all(output.as_bytes())
            .map_err(|e| e.to_string());
    }
    let program = app::compile(&source.text).map_err(|e| source.diagnostic(e))?;
    match (op.as_str(), options) {
        ("run", options) => execute(&program, options).map_err(|e| source.diagnostic(e)),
        ("check", []) => {
            println!("نجحت الترجمة إلى {} بايت من x86.", program.bytes().len());
            Ok(())
        }
        ("compile", [dest]) if dest.ends_with(".brh") => {
            let mut f = fs::File::create_new(dest).map_err(|e| format!("{dest} — {e}"))?;
            f.write_all(&program.pack()).map_err(|e| e.to_string())
        }
        _ => Err(USAGE.into()),
    }
}
