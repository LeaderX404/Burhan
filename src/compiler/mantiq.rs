//! محرك الاستدلال البرهاني.
//!
//! يطبق قياساً صورياً بسيطاً:
//! كل A هو B، و X هو A، إذن X هو B.

use super::iraab::validate_graph;
use super::shajara::{JidhrGraph, RelationKind};

/// نتيجة الاستدلال على الرسم.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Natija {
    Qiyas {
        subject: String,
        predicate: String,
        statement: String,
        proof: Vec<String>,
    },
    NoConclusion {
        reason: String,
    },
    InvalidGraph {
        reason: String,
    },
}

impl std::fmt::Display for Natija {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Natija::Qiyas { statement, proof, .. } => {
                writeln!(f, "النتيجة: {statement}")?;
                for step in proof {
                    writeln!(f, "{step}")?;
                }
                Ok(())
            }
            Natija::NoConclusion { reason } => write!(f, "لم يُستنتج حكم: {reason}"),
            Natija::InvalidGraph { reason } => write!(f, "شجرة غير صحيحة: {reason}"),
        }
    }
}

/// استنتاج النتيجة من علاقات الجذور دون تنفيذ تعليمات متسلسلة.
pub fn istidlal(shajara: &JidhrGraph) -> Natija {
    if let Err(reason) = validate_graph(shajara) {
        return Natija::InvalidGraph { reason };
    }

    // المقدمة الكبرى: كل عنصر من الصنف A يتصف بالمحمول B.
    for (class_index, class_node) in shajara.nodes.iter().enumerate() {
        for universal in class_node
            .relations
            .iter()
            .filter(|edge| edge.kind == RelationKind::UniversalPredicate)
        {
            let Some(predicate_node) = shajara.node(universal.target) else {
                continue;
            };

            // المقدمة الصغرى: الفرد X عضو في الصنف A.
            for (subject_index, subject_node) in shajara.nodes.iter().enumerate() {
                let belongs_to_class = subject_node.relations.iter().any(|edge| {
                    edge.kind == RelationKind::InstanceOf && edge.target == class_index
                });

                if belongs_to_class {
                    let statement = format!(
                        "{} {}",
                        subject_node.concept,
                        predicate_node.concept
                    );

                    return Natija::Qiyas {
                        subject: subject_node.concept.clone(),
                        predicate: predicate_node.concept.clone(),
                        statement,
                        proof: vec![
                            format!(
                                "المقدمة الكبرى: كل {} {}.",
                                class_node.concept, predicate_node.concept
                            ),
                            format!(
                                "المقدمة الصغرى: {} {}.",
                                subject_node.concept, class_node.concept
                            ),
                            format!(
                                "قاعدة القياس: إذا انتمى الفرد إلى الصنف، انتقل إليه محموله الكلي."
                            ),
                        ],
                    };
                }
            }
        }
    }

    Natija::NoConclusion {
        reason: "لم نجد مقدمة كلية ومقدمة جزئية تربطهما علاقة انتماء.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{istidlal, Natija};
    use crate::compiler::iraab::IraabState;
    use crate::compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

    fn socrates_graph() -> JidhrGraph {
        let mut graph = JidhrGraph::new();
        let socrates = graph.add_node(JidhrNode::new(
            "سقراط".chars(),
            "سقراط",
            IraabState::Marfoo,
        ));
        let human = graph.add_node(JidhrNode::new(
            "إنسان".chars(),
            "إنسان",
            IraabState::Marfoo,
        ));
        let mortal = graph.add_node(JidhrNode::new(
            "فان".chars(),
            "فان",
            IraabState::Marfoo,
        ));

        graph
            .add_relation(socrates, human, RelationKind::InstanceOf)
            .unwrap();
        graph
            .add_relation(human, mortal, RelationKind::UniversalPredicate)
            .unwrap();

        graph
    }

    #[test]
    fn يستنتج_سقراط_فان_بالقياس() {
        let result = istidlal(&socrates_graph());

        match result {
            Natija::Qiyas { statement, proof, .. } => {
                assert_eq!(statement, "سقراط فان");
                assert!(proof.iter().any(|step| step.contains("المقدمة الكبرى")));
                assert!(proof.iter().any(|step| step.contains("المقدمة الصغرى")));
            }
            other => panic!("نتيجة غير متوقعة: {other:?}"),
        }
    }

    #[test]
    fn يعيد_لا_نتيجة_عند_غياب_المقدمة_الصغرى() {
        let mut graph = JidhrGraph::new();
        let human = graph.add_node(JidhrNode::new(
            "إنسان".chars(),
            "إنسان",
            IraabState::Marfoo,
        ));
        let mortal = graph.add_node(JidhrNode::new(
            "فان".chars(),
            "فان",
            IraabState::Marfoo,
        ));
        graph
            .add_relation(human, mortal, RelationKind::UniversalPredicate)
            .unwrap();

        assert!(matches!(istidlal(&graph), Natija::NoConclusion { .. }));
    }

    #[test]
    fn لا_يستدل_من_شجرة_مختلة_إعرابياً() {
        let mut graph = socrates_graph();
        graph.nodes[0].iraab = IraabState::Mansoob;

        assert!(matches!(istidlal(&graph), Natija::InvalidGraph { .. }));
    }
}
