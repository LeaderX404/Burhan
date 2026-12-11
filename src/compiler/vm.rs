//! الآلة الافتراضية المستقلة والمتعلمة للغة برهان.

use std::collections::HashMap;

use super::ir::{IRInstruction, Pattern};
use super::memory::MemoryManager;
use super::morphology::derive_word;
use super::value::Value;

/// السجل اللغوي المستخدم عند الاشتقاق.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    Fusha,
    Amiya,
    Rasmi,
}

/// سياق تنفيذ الآلة الافتراضية.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExecutionContext {
    pub register: Register,
}

impl ExecutionContext {
    pub fn new(register: Register) -> Self {
        Self { register }
    }

    /// اختيار الوزن الموافق للسياق، ما لم يكن الوزن تعريفاً متعلماً مباشراً.
    fn resolve_pattern(&self, default: &Pattern) -> Pattern {
        if !default.template.is_empty() {
            return default.clone();
        }

        match self.register {
            Register::Fusha => default.clone(),
            Register::Amiya => Pattern::new("AlAmiya"),
            Register::Rasmi => Pattern::new("AlRasmi"),
        }
    }
}

/// آلة برهان الافتراضية.
pub struct VirtualMachine {
    /// مكدس القيم الموحد.
    pub stack: Vec<Value>,

    /// مؤشر التعليمة الحالية.
    pub ip: usize,

    /// السياق اللغوي الحالي.
    pub context: ExecutionContext,

    /// ذاكرة المتغيرات ذات النطاقات.
    pub memory: MemoryManager,

    /// سجل الأوزان التي تعلمتها الآلة أثناء الجلسة.
    learned_patterns: HashMap<String, Pattern>,

    /// جذر الأمر النشط الذي يسبق تعليمات الاشتقاق.
    active_command_root: Option<Vec<char>>,
}

impl VirtualMachine {
    /// إنشاء آلة جديدة بسياق لغوي محدد.
    pub fn new(context: ExecutionContext) -> Self {
        Self {
            stack: Vec::new(),
            ip: 0,
            context,
            memory: MemoryManager::new(),
            learned_patterns: HashMap::new(),
            active_command_root: None,
        }
    }

    /// فتح نطاق متغيرات جديد.
    pub fn enter_scope(&mut self) {
        self.memory.enter_scope();
    }

    /// إغلاق نطاق المتغيرات الحالي.
    pub fn exit_scope(&mut self) -> Result<(), String> {
        self.memory.exit_scope()
    }

    /// التحقق من وجود وزن في سجل الآلة المكتسب أثناء الجلسة.
    pub fn has_learned_pattern(&self, name: &str) -> bool {
        self.learned_patterns.contains_key(name)
    }

    /// تنفيذ تعليمات IR وإرجاع القيم التي أخرجتها Print.
    ///
    /// الذاكرة وسجل الأوزان يبقيان بين استدعاءات run داخل الآلة نفسها،
    /// بينما يبدأ كل برنامج بمكدس ومؤشر تعليمات جديدين.
    pub fn run(&mut self, instructions: &[IRInstruction]) -> Result<Vec<String>, String> {
        self.stack.clear();
        self.ip = 0;
        self.active_command_root = None;

        let mut output = Vec::new();

        while self.ip < instructions.len() {
            match &instructions[self.ip] {
                IRInstruction::LoadRoot(root) => {
                    if root.len() != 3 {
                        return Err(
                            "خطأ وقت التشغيل: الجذر المحمّل يجب أن يتكون من ثلاثة أحرف."
                                .to_owned(),
                        );
                    }

                    self.active_command_root = Some(root.clone());
                    self.stack.push(Value::Jidhr(root.clone()));
                }

                IRInstruction::DeriveWord(root, requested_pattern) => {
                    let loaded_root = match self.stack.pop() {
                        Some(Value::Jidhr(root)) => root,
                        Some(other) => {
                            return Err(format!(
                                "خطأ وقت التشغيل: كان متوقعاً جذر على المكدس، ووجدنا {other:?}."
                            ));
                        }
                        None => {
                            return Err(
                                "خطأ وقت التشغيل: يجب تحميل جذر الأمر قبل الاشتقاق."
                                    .to_owned(),
                            );
                        }
                    };

                    if self.active_command_root.as_ref() != Some(&loaded_root) {
                        return Err(
                            "خطأ وقت التشغيل: جذر المكدس لا يطابق جذر الأمر النشط."
                                .to_owned(),
                        );
                    }

                    let selected_pattern = self
                        .learned_patterns
                        .get(&requested_pattern.name)
                        .cloned()
                        .unwrap_or_else(|| self.context.resolve_pattern(requested_pattern));

                    let word = derive_word(root, &selected_pattern);
                    if word.starts_with("خطأ اشتقاق:") {
                        return Err(word);
                    }

                    self.stack.push(Value::Kalima(word));
                }

                IRInstruction::LoadInt(number) => {
                    self.stack.push(Value::Raqm(*number));
                }

                IRInstruction::Tareef(name, value) => {
                    self.memory.define(name.clone(), value.clone())?;
                }

                IRInstruction::Iskhaas(name) => {
                    let value = self.memory.get(name).cloned().ok_or_else(|| {
                        format!("خطأ ذاكرة: المتغير «{name}» غير معرّف.")
                    })?;
                    self.stack.push(value);
                }

                IRInstruction::Tahdeeth(name, value) => {
                    self.memory.update(name, value.clone())?;
                }

                IRInstruction::Ta3leemPattern(name, payload) => {
                    let learned = Pattern::from_registry_payload(name.clone(), payload)?;
                    self.learned_patterns.insert(name.clone(), learned);
                }

                IRInstruction::Print => {
                    let value = self.stack.pop().ok_or_else(|| {
                        "خطأ وقت التشغيل: لا توجد قيمة في المكدس للطباعة.".to_owned()
                    })?;

                    output.push(value.to_output_string()?);
                }

                IRInstruction::Halt => {
                    return Ok(output);
                }
            }

            self.ip += 1;
        }

        Err("خطأ وقت التشغيل: انتهت التعليمات دون الوصول إلى Halt.".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{ExecutionContext, Register, VirtualMachine};
    use crate::compiler::ir::{IRInstruction, Pattern};
    use crate::compiler::learner::learn_pattern;
    use crate::compiler::value::Value;

    #[test]
    fn يعرف_المتغير_ويستدعيه_ويحدثه() {
        let instructions = vec![
            IRInstruction::Tareef("العدد".to_owned(), Value::Raqm(10)),
            IRInstruction::Iskhaas("العدد".to_owned()),
            IRInstruction::Print,
            IRInstruction::Tahdeeth("العدد".to_owned(), Value::Raqm(20)),
            IRInstruction::Iskhaas("العدد".to_owned()),
            IRInstruction::Print,
            IRInstruction::Halt,
        ];

        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));
        let output = vm.run(&instructions).expect("يجب نجاح تعليمات المتغيرات");

        assert_eq!(output, vec!["10", "20"]);
        assert_eq!(vm.memory.get("العدد"), Some(&Value::Raqm(20)));
    }

    #[test]
    fn يعزل_المتغيرات_بين_النطاقات() {
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

        vm.memory
            .define("عام", Value::Raqm(1))
            .expect("تعريف المتغير العام");
        vm.enter_scope();
        vm.memory
            .define("محلي", Value::Raqm(2))
            .expect("تعريف المتغير المحلي");

        assert_eq!(vm.memory.get("محلي"), Some(&Value::Raqm(2)));
        vm.exit_scope().expect("إغلاق النطاق المحلي");
        assert!(vm.memory.get("محلي").is_none());
        assert_eq!(vm.memory.get("عام"), Some(&Value::Raqm(1)));
    }

    #[test]
    fn يتعلم_مفعول_ويعممه_على_جذر_جديد() {
        let pattern = learn_pattern(&['ع', 'ل', 'م'], "معلوم")
            .expect("يجب استنتاج وزن مفعول");
        let name = pattern.name.clone();
        let payload = pattern.to_registry_payload();

        let instructions = vec![
            IRInstruction::Ta3leemPattern(name.clone(), payload),
            IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
            IRInstruction::DeriveWord(
                vec!['ع', 'ل', 'م'],
                Pattern::new(name.clone()),
            ),
            IRInstruction::Print,
            IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
            IRInstruction::DeriveWord(
                vec!['ك', 'ت', 'ب'],
                Pattern::new(name.clone()),
            ),
            IRInstruction::Print,
            IRInstruction::Halt,
        ];

        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));
        let output = vm.run(&instructions).expect("يجب نجاح تنفيذ الوزن المتعلم");

        assert_eq!(output, vec!["معلوم", "مكتوب"]);
        assert!(vm.has_learned_pattern("مفعول"));
    }

    #[test]
    fn يحتفظ_بالأوزان_المتعلمة_بين_عمليتي_تشغيل() {
        let pattern = learn_pattern(&['ع', 'ل', 'م'], "معلوم").unwrap();
        let name = pattern.name.clone();
        let payload = pattern.to_registry_payload();

        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));
        vm.run(&[
            IRInstruction::Ta3leemPattern(name.clone(), payload),
            IRInstruction::Halt,
        ])
        .unwrap();

        let output = vm.run(&[
            IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
            IRInstruction::DeriveWord(vec!['ك', 'ت', 'ب'], Pattern::new(name)),
            IRInstruction::Print,
            IRInstruction::Halt,
        ])
        .expect("يجب استعمال الوزن المتعلم في تشغيل لاحق");

        assert_eq!(output, vec!["مكتوب"]);
    }
}
