//! نظام القيم الموحد في وقت تشغيل برهان.

/// القيم التي يمكن تخزينها على مكدس الآلة الافتراضية.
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
}

impl Value {
    /// تحويل القيمة إلى نص قابل للطباعة.
    pub fn to_output_string(&self) -> Result<String, String> {
        match self {
            Value::Raqm(number) => Ok(number.to_string()),
            Value::Kalima(word) | Value::Mafhoom(word) => Ok(word.clone()),
            Value::Jidhr(_) => {
                Err("خطأ وقت التشغيل: لا يمكن طباعة الجذر قبل اشتقاقه.".to_owned())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Value;

    #[test]
    fn يحول_القيم_القابلة_للطباعة() {
        assert_eq!(Value::Raqm(10).to_output_string().unwrap(), "10");
        assert_eq!(
            Value::Kalima("التحية".to_owned()).to_output_string().unwrap(),
            "التحية"
        );
        assert_eq!(
            Value::Mafhoom("ترحيب".to_owned()).to_output_string().unwrap(),
            "ترحيب"
        );
    }

    #[test]
    fn لا_يطبع_الجذر_مباشرة() {
        let root = Value::Jidhr(vec!['ح', 'ي', 'ي']);
        assert!(root.to_output_string().is_err());
    }
}
