//! محرك الإعراب والتحقق من اتساق العلاقات في شجرة برهان.

use super::shajara::{JidhrGraph, RelationKind};

/// الحالات الإعرابية المعتمدة في النموذج الأولي.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IraabState {
    Marfoo,
    Mansoob,
    Majroor,
}

/// فحص الشجرة قبل إجراء الاستدلال.
pub fn validate_graph(graph: &JidhrGraph) -> Result<(), String> {
    if graph.nodes.is_empty() {
        return Err("خطأ إعراب: شجرة الجذور فارغة.".to_owned());
    }

    for (index, node) in graph.nodes.iter().enumerate() {
        if node.root.is_empty() || node.concept.trim().is_empty() {
            return Err(format!(
                "خطأ إعراب: العقدة رقم {index} تفتقد الجذر أو المفهوم."
            ));
        }

        let mut has_valid_fael = false;

        for relation in &node.relations {
            let target = graph.node(relation.target).ok_or_else(|| {
                format!("خطأ إعراب: علاقة العقدة رقم {index} تشير إلى هدف غير موجود.")
            })?;

            match relation.kind {
                RelationKind::Fael => {
                    if target.iraab != IraabState::Marfoo {
                        return Err(format!(
                            "خطأ إعراب: فاعل الفعل «{}» يجب أن يكون مرفوعاً.",
                            target.concept
                        ));
                    }
                    has_valid_fael = true;
                }
                RelationKind::Mafool => {
                    if target.iraab != IraabState::Mansoob {
                        return Err(format!(
                            "خطأ إعراب: مفعول الفعل «{}» يجب أن يكون منصوباً.",
                            target.concept
                        ));
                    }
                }
                RelationKind::Mudaf => {
                    if target.iraab != IraabState::Majroor {
                        return Err(format!(
                            "خطأ إعراب: المضاف إليه «{}» يجب أن يكون مجروراً.",
                            target.concept
                        ));
                    }
                }
                RelationKind::UniversalPredicate => {
                    if node.iraab != IraabState::Marfoo
                        || target.iraab != IraabState::Marfoo
                    {
                        return Err(
                            "خطأ إعراب: طرفا القضية الكلية يجب أن يكونا مرفوعين.".to_owned()
                        );
                    }
                }
                RelationKind::InstanceOf => {
                    if node.iraab != IraabState::Marfoo
                        || target.iraab != IraabState::Marfoo
                    {
                        return Err(
                            "خطأ إعراب: طرفا علاقة الإسناد والانتماء يجب أن يكونا مرفوعين."
                                .to_owned()
                        );
                    }
                }
                RelationKind::Conditional => {
                    if node.iraab != IraabState::Marfoo
                        || target.iraab != IraabState::Marfoo
                    {
                        return Err(
                            "خطأ إعراب: طرفا القضية الشرطية يجب أن يكونا مرفوعين.".to_owned()
                        );
                    }
                }
            }
        }

        if node.is_verb && !has_valid_fael {
            return Err(format!(
                "خطأ إعراب: الفعل «{}» لا يملك فاعلاً مرفوعاً.",
                node.concept
            ));
        }
    }

    Ok(())
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{validate_graph, IraabState};
    use crate::compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

    #[test]
    fn يقبل_فاعلاً_مرفوعاً() {
        let mut graph = JidhrGraph::new();
        let verb = graph.add_node(
            JidhrNode::new("كتب".chars(), "كتب", IraabState::Marfoo).as_verb()
        );
        let subject = graph.add_node(JidhrNode::new(
            "الطالب".chars(),
            "الطالب",
            IraabState::Marfoo,
        ));
        graph.add_relation(verb, subject, RelationKind::Fael).unwrap();

        assert_eq!(validate_graph(&graph), Ok(()));
    }

    #[test]
    fn يرفض_فعلاً_بلا_فاعل() {
        let mut graph = JidhrGraph::new();
        graph.add_node(
            JidhrNode::new("كتب".chars(), "كتب", IraabState::Marfoo).as_verb()
        );

        assert!(validate_graph(&graph).unwrap_err().contains("لا يملك فاعلاً"));
    }

    #[test]
    fn يرفض_المفعول_غير_المنصوب() {
        let mut graph = JidhrGraph::new();
        let verb = graph.add_node(
            JidhrNode::new("قرأ".chars(), "قرأ", IraabState::Marfoo).as_verb()
        );
        let subject = graph.add_node(JidhrNode::new(
            "القارئ".chars(),
            "القارئ",
            IraabState::Marfoo,
        ));
        let object = graph.add_node(JidhrNode::new(
            "الكتاب".chars(),
            "الكتاب",
            IraabState::Marfoo,
        ));
        graph.add_relation(verb, subject, RelationKind::Fael).unwrap();
        graph.add_relation(verb, object, RelationKind::Mafool).unwrap();

        assert!(validate_graph(&graph).unwrap_err().contains("يجب أن يكون منصوباً"));
    }
}
