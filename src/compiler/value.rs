//! نظام القيم الموحد في وقت تشغيل برهان.

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// عدد صحيح.
    Raqm(i32),
    /// جذر صرفي محفوظ بحروفه الأصلية.
    Jidhr(Vec<char>),
    /// كلمة عربية مشتقة وقت التشغيل.
    Kalima(String),
    /// مفهوم نصي عام.
    Mafhoom(String),
    /// حالة تراكب افتراضية تحتوي على عدة قيم ممكنة.
    Quantum(Vec<Value>),
}

impl Value {
    /// تحويل القيمة إلى نص قابل للطباعة.
    pub fn to_output_string(&self) -> Result<String, String> {
        match self {
            Value::Raqm(number) => Ok(number.to_string()),
            Value::Kalima(word) | Value::Mafhoom(word) => Ok(word.clone()),
            Value::Jidhr(_) => Err("خطأ وقت التشغيل: لا يمكن طباعة الجذر قبل اشتقاقه.".to_owned()),
            Value::Quantum(_) => Err(
                "خطأ وقت التشغيل: يجب انهيار الحالة الكمومية عبر استدعاء المتغير أولاً."
                    .to_owned()
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Value;

    #[test]
    fn يحول_القيم_القابلة_للطباعة() {
        assert_eq!(Value::Raqm(10).to_output_string().unwrap(), "10");
        assert_eq!(Value::Kalima("التحية".to_owned()).to_output_string().unwrap(), "التحية");
        assert_eq!(Value::Mafhoom("ترحيب".to_owned()).to_output_string().unwrap(), "ترحيب");
    }

    #[test]
    fn لا_يطبع_الجذر_مباشرة() {
        assert!(Value::Jidhr(vec!['ح', 'ي', 'ي']).to_output_string().is_err());
    }

    #[test]
    fn لا_يطبع_الحالة_الكمومية_قبل_انهيارها() {
        let state = Value::Quantum(vec![Value::Raqm(1), Value::Raqm(2)]);
        assert!(state.to_output_string().is_err());
    }
}
