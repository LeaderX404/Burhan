//! سجل خطوات الاستدلال ونتيجته النهائية.

use std::fmt;

/// الحالة النهائية لتشغيل محرك الاستدلال.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProofStatus {
    Derived,
    Tanaqud,
    NoConclusion,
    InvalidGraph,
}

/// خطوة واحدة قابلة للمراجعة في سلسلة البرهان.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofStep {
    /// رقم الخطوة، ويبدأ من واحد.
    pub number: usize,
    /// اسم القاعدة المنطقية التي استُخدمت.
    pub rule: String,
    /// القضايا التي اعتمدت عليها هذه الخطوة.
    pub premises: Vec<String>,
    /// القضية المستنتجة في هذه الخطوة.
    pub conclusion: String,
}

/// سجل متسلسل لكل الخطوات والنتيجة النهائية.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofTrace {
    pub steps: Vec<ProofStep>,
    pub status: ProofStatus,
    pub conclusion: Option<String>,
    pub message: Option<String>,
}

impl ProofTrace {
    pub fn new() -> Self {
        Self {
            steps: Vec::new(),
            status: ProofStatus::NoConclusion,
            conclusion: None,
            message: None,
        }
    }

    /// إضافة خطوة مع توليد رقمها تلقائياً.
    pub fn record(
        &mut self,
        rule: impl Into<String>,
        premises: Vec<String>,
        conclusion: impl Into<String>,
    ) {
        self.steps.push(ProofStep {
            number: self.steps.len() + 1,
            rule: rule.into(),
            premises,
            conclusion: conclusion.into(),
        });
    }

    /// إغلاق السجل بنتيجة الاستدلال.
    pub fn finish(
        &mut self,
        status: ProofStatus,
        conclusion: Option<String>,
        message: Option<String>,
    ) {
        self.status = status;
        self.conclusion = conclusion;
        self.message = message;
    }
}

impl Default for ProofTrace {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ProofTrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "سجل البرهان — أثر البرهان")?;

        if self.steps.is_empty() {
            writeln!(f, "└─ لم تُسجّل خطوات استدلالية.")?;
        } else {
            for (index, step) in self.steps.iter().enumerate() {
                let branch = if index + 1 == self.steps.len() { "└─" } else { "├─" };
                writeln!(f, "{branch} الخطوة {}: {}", step.number, step.rule)?;
                for premise in &step.premises {
                    writeln!(f, "│  مقدمة: {premise}")?;
                }
                writeln!(f, "│  النتيجة: {}", step.conclusion)?;
            }
        }

        let status = match self.status {
            ProofStatus::Derived => "استدلال ناجح",
            ProofStatus::Tanaqud => "تناقض منطقي",
            ProofStatus::NoConclusion => "لم تُستخرج نتيجة",
            ProofStatus::InvalidGraph => "شجرة غير صالحة",
        };
        writeln!(f, "الحكم النهائي: {status}")?;

        if let Some(conclusion) = &self.conclusion {
            writeln!(f, "الخلاصة: {conclusion}")?;
        }
        if let Some(message) = &self.message {
            writeln!(f, "البيان: {message}")?;
        }

        Ok(())
    }
}
