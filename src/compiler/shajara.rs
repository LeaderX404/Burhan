//! شجرة الجذور المترابطة التي تمثل قضايا برهان.
//!
//! تمثل العقد قضايا أو مفاهيم لغوية، وتمثل العلاقات الروابط
//! الدلالية والمنطقية بينها. لا يعتمد هذا النموذج على ترتيب الأسطر.

use super::iraab::IraabState;

/// قطبية القضية: إثبات أو نفي.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Polarity {
    Muthbat,
    Nafi,
}

impl Polarity {
    pub fn label(self, concept: &str) -> String {
        match self {
            Self::Muthbat => concept.to_owned(),
            Self::Nafi => format!("ليس {concept}"),
        }
    }
}

/// أنواع العلاقات بين عقد شجرة برهان.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationKind {
    /// علاقة الفعل بفاعله.
    Fael,
    /// علاقة الفعل بمفعوله.
    Mafool,
    /// علاقة الإضافة.
    Mudaf,
    /// محمول كلي: كل أفراد المصدر يتصفون بالهدف.
    UniversalPredicate,
    /// انتماء فرد إلى صنف.
    InstanceOf,
    /// قضية شرطية: إذا تحقق المصدر تحقق الهدف.
    Conditional,
}

/// حافة موجهة من عقدة إلى عقدة أخرى.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relation {
    pub kind: RelationKind,
    pub target: usize,
}

/// عقدة جذرية في الرسم البرهاني.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JidhrNode {
    /// الحروف التي تمثل الجذر أو الاسم الأساس.
    pub root: Vec<char>,
    /// اللفظ أو المفهوم الذي تشير إليه العقدة.
    pub concept: String,
    /// الحالة الإعرابية للعقدة في القضية.
    pub iraab: IraabState,
    /// قطبية القضية (مثبتة أو منفية).
    pub polarity: Polarity,
    /// هل القضية مقررة الوجود/الصدق ضمن المقدمات؟
    pub is_asserted: bool,
    /// هل تمثل العقدة فعلاً يحتاج إلى فاعل؟
    pub is_verb: bool,
    /// العلاقات الخارجة من هذه العقدة.
    pub relations: Vec<Relation>,
}

impl JidhrNode {
    pub fn new(
        root: impl IntoIterator<Item = char>,
        concept: impl Into<String>,
        iraab: IraabState,
    ) -> Self {
        Self {
            root: root.into_iter().collect(),
            concept: concept.into(),
            iraab,
            polarity: Polarity::Muthbat,
            is_asserted: false,
            is_verb: false,
            relations: Vec::new(),
        }
    }

    /// تحويل القضية إلى صيغة النفي.
    pub fn as_negated(mut self) -> Self {
        self.polarity = Polarity::Nafi;
        self
    }

    /// إعلان القضية مقدمة مثبتة في الرسم.
    pub fn as_asserted(mut self) -> Self {
        self.is_asserted = true;
        self
    }

    pub fn as_verb(mut self) -> Self {
        self.is_verb = true;
        self
    }

    pub fn label(&self) -> String {
        self.polarity.label(&self.concept)
    }
}

/// الرسم البياني للقضايا والعلاقات.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JidhrGraph {
    pub nodes: Vec<JidhrNode>,
}

impl JidhrGraph {
    pub fn new() -> Self {
        Self { nodes: Vec::new() }
    }

    /// إضافة عقدة وإرجاع رقمها داخل الرسم.
    pub fn add_node(&mut self, node: JidhrNode) -> usize {
        let index = self.nodes.len();
        self.nodes.push(node);
        index
    }

    /// ربط عقدتين بعلاقة موجهة.
    pub fn add_relation(
        &mut self,
        source: usize,
        target: usize,
        kind: RelationKind,
    ) -> Result<(), String> {
        if source >= self.nodes.len() || target >= self.nodes.len() {
            return Err("خطأ شجرة: مرجع العلاقة يشير إلى عقدة غير موجودة.".to_owned());
        }

        self.nodes[source]
            .relations
            .push(Relation { kind, target });
        Ok(())
    }

    pub fn node(&self, index: usize) -> Option<&JidhrNode> {
        self.nodes.get(index)
    }
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{JidhrGraph, JidhrNode, Polarity, RelationKind};
    use crate::compiler::iraab::IraabState;

    #[test]
    fn يربط_الجذور_بعلاقات_موجهة() {
        let mut graph = JidhrGraph::new();
        let subject = graph.add_node(JidhrNode::new(
            "سقراط".chars(),
            "سقراط",
            IraabState::Marfoo,
        ));
        let class = graph.add_node(JidhrNode::new(
            "إنسان".chars(),
            "إنسان",
            IraabState::Marfoo,
        ));

        graph
            .add_relation(subject, class, RelationKind::InstanceOf)
            .unwrap();

        assert_eq!(graph.node(subject).unwrap().relations[0].target, class);
    }

    #[test]
    fn يدعم_تمثيل_القضية_المنفية() {
        let node = JidhrNode::new("أ".chars(), "أ", IraabState::Marfoo).as_negated();
        assert_eq!(node.polarity, Polarity::Nafi);
        assert_eq!(node.label(), "ليس أ");
    }
}
