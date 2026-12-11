//! نقطة تشغيل مترجم ووقت تشغيل برهان المتعلم.

mod compiler;

use std::io::{self, Write};

use compiler::ir::{IRInstruction, Pattern};
use compiler::learner::learn_pattern;
use compiler::value::Value;
use compiler::vm::{ExecutionContext, Register, VirtualMachine};

fn read_input(prompt: &str, fallback: &str) -> String {
    print!("{prompt}");
    let _ = io::stdout().flush();

    let mut input = String::new();
    match io::stdin().read_line(&mut input) {
        Ok(0) => fallback.to_owned(),
        Ok(_) => {
            let value = input.trim().to_owned();
            if value.is_empty() {
                fallback.to_owned()
            } else {
                value
            }
        }
        Err(_) => fallback.to_owned(),
    }
}

fn main() {
    println!("برهان — محرك التعلم الصرفي ووقت التشغيل");

    let root_text = read_input("أدخل الجذر الثلاثي (مثال: علم): ", "علم");
    let target_word = read_input("أدخل الكلمة المشتقة المعروفة (مثال: معلوم): ", "معلوم");
    let root: Vec<char> = root_text.chars().filter(|ch| !ch.is_whitespace()).collect();

    if root.len() != 3 {
        eprintln!("خطأ إدخال: يجب أن يتكون الجذر من ثلاثة أحرف.");
        std::process::exit(1);
    }

    // استنتاج الوزن من الجذر والكلمة التي قدمها المستخدم.
    let learned_pattern = match learn_pattern(&root, &target_word) {
        Some(pattern) => pattern,
        None => {
            eprintln!("تعذر استنتاج وزن يعيد بناء الكلمة المدخلة من الجذر.");
            std::process::exit(1);
        }
    };

    println!(
        "تم استنتاج الوزن: {} — {}",
        learned_pattern.name,
        learned_pattern.template
    );

    let pattern_name = learned_pattern.name.clone();
    let pattern_payload = learned_pattern.to_registry_payload();

    // إنشاء آلة واحدة تحتفظ بالذاكرة والأوزان المتعلمة طوال الجلسة.
    let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

    // تعليم الوزن أولاً، ثم استخدامه مع الجذر المقدم ومع جذر آخر.
    let learning_program = vec![
        IRInstruction::Ta3leemPattern(pattern_name.clone(), pattern_payload),
        IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
        IRInstruction::DeriveWord(root, Pattern::new(pattern_name.clone())),
        IRInstruction::Print,
        IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
        IRInstruction::DeriveWord(
            vec!['ك', 'ت', 'ب'],
            Pattern::new(pattern_name.clone()),
        ),
        IRInstruction::Print,
        IRInstruction::Halt,
    ];

    println!("\nنتائج الاشتقاق بالوزن المتعلم:");
    match vm.run(&learning_program) {
        Ok(output) => {
            for (index, word) in output.iter().enumerate() {
                let label = if index == 0 {
                    "إعادة بناء الكلمة المدخلة"
                } else {
                    "تعميم الوزن على الجذر كتب"
                };
                println!("{label}: {word}");
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }

    // تجربة نظام المتغيرات: تعريف، استدعاء، تحديث، ثم استدعاء جديد.
    let memory_program = vec![
        IRInstruction::Tareef(
            "عدد_التجارب".to_owned(),
            Value::Raqm(1),
        ),
        IRInstruction::Iskhaas("عدد_التجارب".to_owned()),
        IRInstruction::Print,
        IRInstruction::Tahdeeth(
            "عدد_التجارب".to_owned(),
            Value::Raqm(2),
        ),
        IRInstruction::Iskhaas("عدد_التجارب".to_owned()),
        IRInstruction::Print,
        IRInstruction::Halt,
    ];

    println!("\nاختبار الذاكرة والمتغيرات:");
    match vm.run(&memory_program) {
        Ok(output) => {
            for (index, value) in output.iter().enumerate() {
                println!("قيمة المتغير بعد المرحلة {}: {value}", index + 1);
            }
        }
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
