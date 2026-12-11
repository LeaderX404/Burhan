//! الآلة الافتراضية المستقلة والمتعلمة للغة برهان.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use super::ir::{IRInstruction, Pattern};
use super::memory::MemoryManager;
use super::morphology::derive_word;
use super::value::Value;

static MUTATION_COUNTER: AtomicU64 = AtomicU64::new(0);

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

/// أحداث قابلة للمراجعة تسجل تغييرات الحالات داخل الآلة.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditEvent {
    /// انهيار حالة كمومية عند استدعاء متغير.
    QuantumCollapse {
        variable: String,
        previous_state: Vec<Value>,
        selected_value: Value,
    },
}

/// آلة برهان الافتراضية.
pub struct VirtualMachine {
    pub stack: Vec<Value>,
    pub ip: usize,
    pub context: ExecutionContext,
    pub memory: MemoryManager,
    learned_patterns: HashMap<String, Pattern>,
    active_command_root: Option<Vec<char>>,
    /// سجل تدقيق تراكمي لا يمسح بين عمليات التشغيل.
    pub audit_log: Vec<AuditEvent>,
}

impl VirtualMachine {
    pub fn new(context: ExecutionContext) -> Self {
        Self {
            stack: Vec::new(),
            ip: 0,
            context,
            memory: MemoryManager::new(),
            learned_patterns: HashMap::new(),
            active_command_root: None,
            audit_log: Vec::new(),
        }
    }

    pub fn enter_scope(&mut self) {
        self.memory.enter_scope();
    }

    pub fn exit_scope(&mut self) -> Result<(), String> {
        self.memory.exit_scope()
    }

    pub fn has_learned_pattern(&self, name: &str) -> bool {
        self.learned_patterns.contains_key(name)
    }

    /// تنفيذ البرنامج الأصلي. تعليمات Mutate ممنوعة في هذا المسار.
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

                IRInstruction::Qubit(values) => {
                    if values.is_empty() {
                        return Err(
                            "خطأ كمومي: لا يمكن إنشاء حالة تراكب فارغة.".to_owned()
                        );
                    }
                    if values.iter().any(|value| matches!(value, Value::Quantum(_))) {
                        return Err(
                            "خطأ كمومي: حالات التراكب المتداخلة غير مدعومة.".to_owned()
                        );
                    }
                    self.stack.push(Value::Quantum(values.clone()));
                }

                IRInstruction::Mutate(_) => {
                    return Err(
                        "خطأ صندوق: تعليمة Mutate مسموحة فقط داخل execute_sandboxed."
                            .to_owned()
                    );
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

                    match value {
                        Value::Quantum(previous_state) => {
                            let selected_value = previous_state.first().cloned().ok_or_else(|| {
                                format!("خطأ كمومي: حالة المتغير «{name}» فارغة.")
                            })?;

                            if matches!(&selected_value, Value::Quantum(_)) {
                                return Err(
                                    "خطأ كمومي: لا يمكن انهيار حالة تراكب متداخلة."
                                        .to_owned()
                                );
                            }

                            // تحديث الذاكرة إلى القيمة المختارة يجعل الانهيار دائماً.
                            self.memory.update(name, selected_value.clone())?;
                            self.audit_log.push(AuditEvent::QuantumCollapse {
                                variable: name.clone(),
                                previous_state,
                                selected_value: selected_value.clone(),
                            });
                            self.stack.push(selected_value);
                        }
                        ordinary_value => self.stack.push(ordinary_value),
                    }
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

                IRInstruction::Halt => return Ok(output),
            }

            self.ip += 1;
        }

        Err("خطأ وقت التشغيل: انتهت التعليمات دون الوصول إلى Halt.".to_owned())
    }

    /// تنفيذ نسخة معزولة من التعليمات تسمح بتجارب التحوير.
    ///
    /// لا تعدل هذه الدالة شريحة التعليمات الأصلية؛ تُطبّق Mutate على نسخة
    /// محلية، ثم تزيل تعليمات التحكم قبل تمرير النسخة إلى run.
    pub fn execute_sandboxed(
        &mut self,
        instructions: &[IRInstruction],
    ) -> Result<Vec<String>, String> {
        let mut sandbox = instructions.to_vec();

        let mutation_directives: Vec<(usize, usize)> = sandbox
            .iter()
            .enumerate()
            .filter_map(|(directive_index, instruction)| match instruction {
                IRInstruction::Mutate(target_index) => {
                    Some((directive_index, *target_index))
                }
                _ => None,
            })
            .collect();

        for (directive_index, target_index) in mutation_directives {
            if target_index >= sandbox.len() {
                return Err(format!(
                    "خطأ صندوق: مؤشر التحوير {target_index} خارج حدود البرنامج."
                ));
            }
            if target_index == directive_index
                || matches!(&sandbox[target_index], IRInstruction::Mutate(_))
            {
                return Err(
                    "خطأ صندوق: لا يمكن تحوير تعليمة تحوير أو الإشارة إلى التعليمة نفسها."
                        .to_owned()
                );
            }

            let seed = mutation_seed(target_index);
            let replacement = safe_mutation(&sandbox[target_index], seed).ok_or_else(|| {
                format!(
                    "خطأ صندوق: التعليمة عند المؤشر {target_index} ليست ضمن مجموعة التحوير الآمنة."
                )
            })?;

            sandbox[target_index] = replacement;
        }

        // تُحذف تعليمات Mutate الوصفية بعد تطبيقها.
        sandbox.retain(|instruction| !matches!(instruction, IRInstruction::Mutate(_)));

        self.run(&sandbox)
    }
}

/// قيمة شبه عشوائية للاختيار بين تحويرات تعليمية آمنة.
/// لا تستخدم هذه الآلية للأمان التشفيري أو العشوائية عالية المخاطر.
fn mutation_seed(index: usize) -> u64 {
    let time_seed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos() as u64)
        .unwrap_or(0);
    let counter = MUTATION_COUNTER.fetch_add(1, Ordering::Relaxed);
    time_seed ^ counter.rotate_left(17) ^ index as u64
}

/// لا يسمح صندوق التجارب إلا بتحوير مجموعة صغيرة من تعليمات التحكم.
/// كل نتيجة بديلة تبقى تعليمة IR صالحة.
fn safe_mutation(instruction: &IRInstruction, seed: u64) -> Option<IRInstruction> {
    let choose_first = seed & 1 == 0;

    match instruction {
        IRInstruction::Print => {
            if choose_first {
                Some(IRInstruction::Halt)
            } else {
                Some(IRInstruction::LoadInt(0))
            }
        }
        IRInstruction::LoadInt(_) => {
            if choose_first {
                Some(IRInstruction::Halt)
            } else {
                Some(IRInstruction::Print)
            }
        }
        IRInstruction::Halt => {
            if choose_first {
                Some(IRInstruction::Print)
            } else {
                Some(IRInstruction::LoadInt(0))
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{AuditEvent, ExecutionContext, Register, VirtualMachine};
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
        vm.memory.define("عام", Value::Raqm(1)).unwrap();
        vm.enter_scope();
        vm.memory.define("محلي", Value::Raqm(2)).unwrap();

        assert_eq!(vm.memory.get("محلي"), Some(&Value::Raqm(2)));
        vm.exit_scope().unwrap();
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
            IRInstruction::DeriveWord(vec!['ع', 'ل', 'م'], Pattern::new(name.clone())),
            IRInstruction::Print,
            IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
            IRInstruction::DeriveWord(vec!['ك', 'ت', 'ب'], Pattern::new(name.clone())),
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
        ]).unwrap();

        let output = vm.run(&[
            IRInstruction::LoadRoot(vec!['ط', 'ب', 'ع']),
            IRInstruction::DeriveWord(vec!['ك', 'ت', 'ب'], Pattern::new(name)),
            IRInstruction::Print,
            IRInstruction::Halt,
        ]).expect("يجب استعمال الوزن المتعلم في تشغيل لاحق");

        assert_eq!(output, vec!["مكتوب"]);
    }

    #[test]
    fn تنهار_الحالة_الكمومية_عند_استدعاء_المتغير_وتسجل_السابق() {
        let previous_state = vec![
            Value::Mafhoom("القيمة الأولى".to_owned()),
            Value::Mafhoom("القيمة الثانية".to_owned()),
        ];
        let instructions = vec![
            IRInstruction::Tareef(
                "الحالة".to_owned(),
                Value::Quantum(previous_state.clone()),
            ),
            IRInstruction::Iskhaas("الحالة".to_owned()),
            IRInstruction::Print,
            IRInstruction::Halt,
        ];

        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));
        let output = vm.run(&instructions).expect("يجب نجاح انهيار التراكب");

        assert_eq!(output, vec!["القيمة الأولى"]);
        assert_eq!(
            vm.memory.get("الحالة"),
            Some(&Value::Mafhoom("القيمة الأولى".to_owned()))
        );
        assert_eq!(
            vm.audit_log,
            vec![AuditEvent::QuantumCollapse {
                variable: "الحالة".to_owned(),
                previous_state,
                selected_value: Value::Mafhoom("القيمة الأولى".to_owned()),
            }]
        );
    }

    #[test]
    fn تعليمة_qubit_تحمل_حالة_تراكب_إلى_المكدس() {
        let instructions = vec![
            IRInstruction::Qubit(vec![Value::Raqm(3), Value::Raqm(8)]),
            IRInstruction::Halt,
        ];
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

        vm.run(&instructions).expect("يجب تحميل التراكب");
        assert_eq!(
            vm.stack.last(),
            Some(&Value::Quantum(vec![Value::Raqm(3), Value::Raqm(8)]))
        );
    }

    #[test]
    fn التحوير_يعمل_على_نسخة_ولا_يغير_البرنامج_الأصلي() {
        let original = vec![
            IRInstruction::LoadInt(42),
            IRInstruction::Print,
            IRInstruction::Halt,
            IRInstruction::Mutate(1),
        ];
        let snapshot = original.clone();
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

        let sandbox_output = vm
            .execute_sandboxed(&original)
            .expect("يجب أن ينتهي التحوير المعزول دون انهيار الآلة");

        assert!(sandbox_output.is_empty());
        assert_eq!(original, snapshot);

        let normal_output = vm
            .run(&original[..3])
            .expect("يجب أن يبقى البرنامج الأصلي سليماً");
        assert_eq!(normal_output, vec!["42"]);
    }

    #[test]
    fn يرفض_التحوير_خارج_الصندوق_المعزول() {
        let instructions = vec![
            IRInstruction::Mutate(0),
            IRInstruction::Halt,
        ];
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

        assert!(vm.run(&instructions).unwrap_err().contains("execute_sandboxed"));
    }
}
