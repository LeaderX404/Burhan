//! شجرة الجذور المترابطة التي تمثل قضايا برهان.
//!
//! تمثل العقد مفاهيم أو أعياناً لغوية، وتمثل العلاقات الروابط
//! الدلالية والإعرابية بينها. لا يعتمد هذا النموذج على ترتيب الأسطر.

use super::iraab::IraabState;

/// أنواع العلاقات بين عقد شجرة برهان.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RelationKind {
    /// علاقة الفعل بفاعله.
    Fael,
    /// علاقة الفعل بمفعوله.
    Mafool,
    /// علاقة الإضافة.
    Mudaf,
    /// محمول كلي: كل أفراد العقدة المصدر يتصفون بالعقدة الهدف.
    UniversalPredicate,
    /// انتماء فرد إلى صنف.
    InstanceOf,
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
            is_verb: false,
            relations: Vec::new(),
        }
    }

    pub fn as_verb(mut self) -> Self {
        self.is_verb = true;
        self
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

#[cfg(test)]
mod tests {
    use super::{JidhrGraph, JidhrNode, RelationKind};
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
}
