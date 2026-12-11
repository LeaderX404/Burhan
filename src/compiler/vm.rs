//! الآلة الافتراضية المستقلة لبرهان.
//!
//! تنفذ تعليمات IR على مكدس ذي أنواع موحدة، مع سياق لغوي يحدد
//! سجل الاشتقاق: الفصحى أو العامية أو الرسمي.

use super::ir::{IRInstruction, Pattern};
use super::morphology::derive_word;
use super::value::Value;

/// السجل اللغوي المستخدم عند اشتقاق الكلمات.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    /// العربية الفصحى.
    Fusha,

    /// السجل العامي المبسط.
    Amiya,

    /// السجل الرسمي.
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

    /// اختيار تعريف الوزن الملائم للسجل الحالي.
    fn resolve_pattern(&self, default: &Pattern) -> Pattern {
        match self.register {
            Register::Fusha => default.clone(),
            Register::Amiya => Pattern::new("AlAmiya"),
            Register::Rasmi => Pattern::new("AlRasmi"),
        }
    }
}

/// آلة برهان الافتراضية.
pub struct VirtualMachine {
    /// مكدس القيم المؤقتة.
    pub stack: Vec<Value>,

    /// مؤشر التعليمة الحالية.
    pub ip: usize,

    /// السياق اللغوي لهذه الجلسة.
    pub context: ExecutionContext,

    /// جذر فعل الأمر النشط، ويستخدم للتحقق من صلاحية Print.
    active_command_root: Option<Vec<char>>,
}

impl VirtualMachine {
    /// إنشاء آلة افتراضية بسياق لغوي محدد.
    pub fn new(context: ExecutionContext) -> Self {
        Self {
            stack: Vec::new(),
            ip: 0,
            context,
            active_command_root: None,
        }
    }

    /// تنفيذ قائمة تعليمات IR وإرجاع القيم التي أخرجتها Print.
    ///
    /// تعيد الأخطاء باللغة العربية، وتعيد ضبط المكدس والمؤشر
    /// عند بدء كل برنامج جديد.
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
                            "خطأ وقت التشغيل: جذر فعل الأمر يجب أن يتكون من ثلاثة أحرف."
                                .to_owned(),
                        );
                    }

                    self.active_command_root = Some(root.clone());
                    self.stack.push(Value::Jidhr(root.clone()));
                }

                IRInstruction::DeriveWord(root, base_pattern) => {
                    let loaded_root = match self.stack.pop() {
                        Some(Value::Jidhr(root)) => root,
                        Some(other) => {
                            return Err(format!(
                                "خطأ وقت التشغيل: كان متوقعاً جذر على المكدس، ووجدنا {other:?}."
                            ));
                        }
                        None => {
                            return Err(
                                "خطأ وقت التشغيل: لا يوجد جذر محمّل قبل الاشتقاق.".to_owned()
                            );
                        }
                    };

                    if self.active_command_root.as_ref() != Some(&loaded_root) {
                        return Err(
                            "خطأ وقت التشغيل: جذر المكدس لا يطابق جذر الأمر النشط."
                                .to_owned(),
                        );
                    }

                    let selected_pattern = self.context.resolve_pattern(base_pattern);
                    let word = derive_word(root, &selected_pattern);

                    if word.starts_with("خطأ اشتقاق:") {
                        return Err(word);
                    }

                    self.stack.push(Value::Kalima(word));
                }

                IRInstruction::LoadInt(number) => {
                    self.stack.push(Value::Raqm(*number));
                }

                IRInstruction::Print => {
                    let command_root = self.active_command_root.as_deref().ok_or_else(|| {
                        "خطأ وقت التشغيل: يجب تحميل فعل أمر قبل تنفيذ الطباعة.".to_owned()
                    })?;

                    if command_root != &['ط', 'ب', 'ع'][..] {
                        return Err(
                            "خطأ وقت التشغيل: فعل الطباعة غير مدعوم في هذا الإصدار."
                                .to_owned(),
                        );
                    }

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
    use crate::compiler::codegen::generate_ir;
    use crate::compiler::lexer::tokenize;
    use crate::compiler::parser::Parser;
    use crate::compiler::semantic::analyze;

    fn compile_example() -> Vec<crate::compiler::ir::IRInstruction> {
        let tokens = tokenize("اطبع التحية 10");
        let mut parser = Parser::new(tokens);
        let ast = parser.parse().expect("يجب نجاح التحليل النحوي");
        analyze(&ast).expect("يجب نجاح التحليل الدلالي");
        generate_ir(ast)
    }

    #[test]
    fn ينفذ_السياق_الفصيح() {
        let instructions = compile_example();
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

        let output = vm.run(&instructions).expect("يجب نجاح التنفيذ");
        assert_eq!(output, vec!["التحية", "10"]);
        assert!(vm.stack.is_empty());
    }

    #[test]
    fn يطبق_القالب_العامي_المبسط() {
        let instructions = compile_example();
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Amiya));

        let output = vm.run(&instructions).expect("يجب نجاح التنفيذ");
        assert_eq!(output, vec!["تحية", "10"]);
    }

    #[test]
    fn يطبق_القالب_الرسمي() {
        let instructions = compile_example();
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Rasmi));

        let output = vm.run(&instructions).expect("يجب نجاح التنفيذ");
        assert_eq!(output, vec!["الـتحية", "10"]);
    }

    #[test]
    fn يرفض_الطباعة_دون_تحميل_فعل() {
        use crate::compiler::ir::IRInstruction;

        let instructions = vec![IRInstruction::LoadInt(7), IRInstruction::Print];
        let mut vm = VirtualMachine::new(ExecutionContext::new(Register::Fusha));

        assert!(vm.run(&instructions).is_err());
    }
}
