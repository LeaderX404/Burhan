//! مدير الذاكرة والمتغيرات في وقت تشغيل برهان.
//!
//! يدعم النطاقات المتداخلة، وحجب المتغيرات، وتحديث أقرب تعريف ظاهر.

use std::collections::HashMap;

use super::value::Value;

/// مدير ذاكرة بسيط قائم على مكدس النطاقات.
#[derive(Debug, Clone)]
pub struct MemoryManager {
    scopes: Vec<HashMap<String, Value>>,
}

impl Default for MemoryManager {
    fn default() -> Self {
        Self::new()
    }
}

impl MemoryManager {
    /// إنشاء الذاكرة بنطاق عام واحد.
    pub fn new() -> Self {
        Self {
            scopes: vec![HashMap::new()],
        }
    }

    /// تعريف متغير جديد في النطاق الحالي.
    ///
    /// لا يسمح بتكرار الاسم في النطاق نفسه، لكنه يسمح بحجب متغير
    /// موجود في نطاق أعلى.
    pub fn define(
        &mut self,
        name: impl Into<String>,
        value: Value,
    ) -> Result<(), String> {
        let name = name.into();
        let current = self
            .scopes
            .last_mut()
            .expect("يجب أن يوجد نطاق عام دائماً");

        if current.contains_key(&name) {
            return Err(format!(
                "خطأ ذاكرة: المتغير «{name}» معرّف مسبقاً في هذا النطاق."
            ));
        }

        current.insert(name, value);
        Ok(())
    }

    /// البحث من النطاق الأعمق إلى النطاق العام.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.scopes.iter().rev().find_map(|scope| scope.get(name))
    }

    /// تحديث أقرب تعريف ظاهر للمتغير.
    pub fn update(
        &mut self,
        name: &str,
        value: Value,
    ) -> Result<(), String> {
        for scope in self.scopes.iter_mut().rev() {
            if let Some(existing) = scope.get_mut(name) {
                *existing = value;
                return Ok(());
            }
        }

        Err(format!("خطأ ذاكرة: المتغير «{name}» غير معرّف."))
    }

    /// فتح نطاق متداخل جديد.
    pub fn enter_scope(&mut self) {
        self.scopes.push(HashMap::new());
    }

    /// إغلاق النطاق الحالي وإزالة متغيراته.
    ///
    /// لا يمكن إغلاق النطاق العام.
    pub fn exit_scope(&mut self) -> Result<(), String> {
        if self.scopes.len() <= 1 {
            return Err("خطأ ذاكرة: لا يمكن إغلاق النطاق العام.".to_owned());
        }

        self.scopes.pop();
        Ok(())
    }

    /// عدد النطاقات النشطة، بما فيها النطاق العام.
    pub fn scope_depth(&self) -> usize {
        self.scopes.len()
    }
}

#[cfg(test)]
mod tests {
    use super::MemoryManager;
    use crate::compiler::value::Value;

    #[test]
    fn يعرف_المتغير_ويستدعيه_ويحدثه() {
        let mut memory = MemoryManager::new();

        memory
            .define("العدد", Value::Raqm(10))
            .expect("يجب تعريف المتغير");

        assert_eq!(memory.get("العدد"), Some(&Value::Raqm(10)));

        memory
            .update("العدد", Value::Raqm(20))
            .expect("يجب تحديث المتغير");

        assert_eq!(memory.get("العدد"), Some(&Value::Raqm(20)));
    }

    #[test]
    fn يعزل_المتغيرات_داخل_النطاقات() {
        let mut memory = MemoryManager::new();

        memory
            .define("الاسم", Value::Mafhoom("أحمد".to_owned()))
            .unwrap();

        memory.enter_scope();
        memory
            .define("المؤقت", Value::Raqm(7))
            .unwrap();

        assert_eq!(memory.get("المؤقت"), Some(&Value::Raqm(7)));
        assert!(memory.get("الاسم").is_some());

        memory.exit_scope().unwrap();

        assert!(memory.get("المؤقت").is_none());
        assert!(memory.get("الاسم").is_some());
    }

    #[test]
    fn يدعم_حجب_المتغير_في_نطاق_داخلي() {
        let mut memory = MemoryManager::new();
        memory.define("س", Value::Raqm(1)).unwrap();

        memory.enter_scope();
        memory.define("س", Value::Raqm(2)).unwrap();

        assert_eq!(memory.get("س"), Some(&Value::Raqm(2)));

        memory.exit_scope().unwrap();
        assert_eq!(memory.get("س"), Some(&Value::Raqm(1)));
    }
}
