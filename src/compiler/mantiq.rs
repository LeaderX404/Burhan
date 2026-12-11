//! محرك الاستدلال البرهاني.
//!
//! يطبّق القياس الشرطي الاقتراني، والاستثنائي بإثبات المقدم،
//! والقياس الكلي، مع كشف التناقض وتسجيل كل خطوة في أثر البرهان.

use super::athar::{ProofStatus, ProofTrace};
use super::iraab::validate_graph;
use super::shajara::{JidhrGraph, Polarity, RelationKind};

/// صور القياس التي يدعمها محرك الاستدلال.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QiyasKind {
    /// إذا كان أ فإن ب، وإذا كان ب فإن ج، إذن إذا كان أ فإن ج.
    QiyasIqtirani,
    /// إذا كان أ فإن ب، وأ متحقق، إذن ب متحقق.
    QiyasIstithnai,
    /// كل أ هو ب، وكل ب هو ج، إذن كل أ هو ج.
    QiyasKulfi,
}

impl QiyasKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::QiyasIqtirani => "القياس الاقتراني الشرطي",
            Self::QiyasIstithnai => "القياس الاستثنائي بإثبات المقدم",
            Self::QiyasKulfi => "القياس الكلي",
        }
    }
}

fn relation_sentence(
    graph: &JidhrGraph,
    kind: QiyasKind,
    source: usize,
    target: usize,
) -> String {
    let source_label = graph.nodes[source].label();
    let target_label = graph.nodes[target].label();

    match kind {
        QiyasKind::QiyasIqtirani => {
            format!("إذا كان {source_label} فإن {target_label}")
        }
        QiyasKind::QiyasIstithnai => {
            format!("إذا كان {source_label} فإن {target_label}")
        }
        QiyasKind::QiyasKulfi => {
            format!("كل {source_label} هو {target_label}")
        }
    }
}

/// إغلاق العلاقات المتعدية، مع توثيق كل حافة مستنتجة.
fn close_transitive_relations(
    graph: &JidhrGraph,
    relations: &mut [Vec<bool>],
    kind: QiyasKind,
    trace: &mut ProofTrace,
    derived: &mut Vec<String>,
) {
    let count = graph.nodes.len();

    for middle in 0..count {
        for source in 0..count {
            if source == middle || !relations[source][middle] {
                continue;
            }

            for target in 0..count {
                if target == source
                    || target == middle
                    || !relations[middle][target]
                    || relations[source][target]
                {
                    continue;
                }

                let first_premise =
                    relation_sentence(graph, kind, source, middle);
                let second_premise =
                    relation_sentence(graph, kind, middle, target);
                let conclusion =
                    relation_sentence(graph, kind, source, target);

                relations[source][target] = true;
                trace.record(
                    kind.label(),
                    vec![first_premise, second_premise],
                    conclusion.clone(),
                );
                derived.push(conclusion);
            }
        }
    }
}

/// البحث عن قضية مثبتة وأخرى منفية تحملان المفهوم نفسه.
fn find_contradiction(graph: &JidhrGraph) -> Option<(String, String, String)> {
    for left in 0..graph.nodes.len() {
        for right in (left + 1)..graph.nodes.len() {
            let first = &graph.nodes[left];
            let second = &graph.nodes[right];

            if first.concept.trim() != second.concept.trim()
                || first.polarity == second.polarity
            {
                continue;
            }

            let (positive, negative) = match (first.polarity, second.polarity) {
                (Polarity::Muthbat, Polarity::Nafi) => {
                    (first.label(), second.label())
                }
                (Polarity::Nafi, Polarity::Muthbat) => {
                    (second.label(), first.label())
                }
                _ => continue,
            };

            return Some((
                first.concept.clone(),
                positive,
                negative,
            ));
        }
    }

    None
}

/// استنتاج القضايا من الرسم وإرجاع سجل كامل يبين المقدمات والقواعد والنتائج.
pub fn istidlal(shajara: &JidhrGraph) -> ProofTrace {
    let mut trace = ProofTrace::new();

    if let Err(reason) = validate_graph(shajara) {
        trace.finish(
            ProofStatus::InvalidGraph,
            None,
            Some(reason),
        );
        return trace;
    }

    if let Some((concept, positive, negative)) = find_contradiction(shajara) {
        let conclusion = format!("تناقض في القضية «{concept}»");
        trace.record(
            "كشف التناقض (اجتماع الإثبات والنفي)",
            vec![positive, negative],
            conclusion.clone(),
        );
        trace.finish(
            ProofStatus::Tanaqud,
            Some(conclusion),
            Some("لا يمكن قبول القضية ونقيضها معاً في مجموعة مقدمات متسقة.".to_owned()),
        );
        return trace;
    }

    let count = shajara.nodes.len();
    let mut derived = Vec::new();

    // بناء مصفوفة القضايا الشرطية من الحواف المصرح بها.
    let mut conditional = vec![vec![false; count]; count];
    for (source, node) in shajara.nodes.iter().enumerate() {
        for relation in &node.relations {
            if relation.kind == RelationKind::Conditional {
                conditional[source][relation.target] = true;
            }
        }
    }

    // احتفظ بالحواف الأصلية حتى يكون تطبيق الاستثنائي خطوة بعد خطوة.
    let conditional_direct = conditional.clone();

    // القياس الاقتراني: وصل مقدم الشرط بتاليه عبر حد أوسط مشترك.
    close_transitive_relations(
        shajara,
        &mut conditional,
        QiyasKind::QiyasIqtirani,
        &mut trace,
        &mut derived,
    );

    // بناء مصفوفة القضايا الكلية.
    let mut universal = vec![vec![false; count]; count];
    for (source, node) in shajara.nodes.iter().enumerate() {
        for relation in &node.relations {
            if relation.kind == RelationKind::UniversalPredicate {
                universal[source][relation.target] = true;
            }
        }
    }

    // القياس الكلي: كل أ هو ب، وكل ب هو ج، إذن كل أ هو ج.
    close_transitive_relations(
        shajara,
        &mut universal,
        QiyasKind::QiyasKulfi,
        &mut trace,
        &mut derived,
    );

    // القياس الاستثنائي: إثبات المقدم يثبت التالي.
    let mut asserted: Vec<bool> = shajara
        .nodes
        .iter()
        .map(|node| node.is_asserted)
        .collect();

    loop {
        let mut changed = false;

        for source in 0..count {
            if !asserted[source] {
                continue;
            }

            for target in 0..count {
                if !conditional_direct[source][target] || asserted[target] {
                    continue;
                }

                let conditional_premise = relation_sentence(
                    shajara,
                    QiyasKind::QiyasIstithnai,
                    source,
                    target,
                );
                let asserted_premise =
                    format!("{} متحقق ضمن المقدمات", shajara.nodes[source].label());
                let conclusion =
                    format!("{} متحقق", shajara.nodes[target].label());

                asserted[target] = true;
                changed = true;
                trace.record(
                    QiyasKind::QiyasIstithnai.label(),
                    vec![conditional_premise, asserted_premise],
                    conclusion.clone(),
                );
                derived.push(conclusion);
            }
        }

        if !changed {
            break;
        }
    }

    // تنزيل المحمول الكلي على الفرد المنتمي إلى الصنف.
    for (subject, node) in shajara.nodes.iter().enumerate() {
        for membership in node
            .relations
            .iter()
            .filter(|edge| edge.kind == RelationKind::InstanceOf)
        {
            let class = membership.target;

            for predicate in 0..count {
                if !universal[class][predicate] {
                    continue;
                }

                let universal_premise = format!(
                    "كل {} هو {}",
                    shajara.nodes[class].label(),
                    shajara.nodes[predicate].label()
                );
                let membership_premise = format!(
                    "{} فرد من {}",
                    shajara.nodes[subject].label(),
                    shajara.nodes[class].label()
                );
                let conclusion = format!(
                    "{} هو {}",
                    shajara.nodes[subject].label(),
                    shajara.nodes[predicate].label()
                );

                trace.record(
                    "القياس الكلي — تنزيل المحمول على الفرد",
                    vec![universal_premise, membership_premise],
                    conclusion.clone(),
                );
                derived.push(conclusion);
            }
        }
    }

    if derived.is_empty() {
        trace.finish(
            ProofStatus::NoConclusion,
            None,
            Some(
                "لم تتوافر سلسلة شرطية أو كلية أو مقدمة مثبتة تسمح باشتقاق نتيجة."
                    .to_owned(),
            ),
        );
    } else {
        trace.finish(
            ProofStatus::Derived,
            Some(derived.join("؛ ")),
            None,
        );
    }

    trace
}

#[cfg(all(test, feature = "unit-tests"))]
mod tests {
    use super::{istidlal, QiyasKind};
    use crate::compiler::athar::ProofStatus;
    use crate::compiler::iraab::IraabState;
    use crate::compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

    fn node(concept: &str) -> JidhrNode {
        JidhrNode::new(concept.chars(), concept, IraabState::Marfoo)
    }

    #[test]
    fn يستنتج_القياس_الاقتراني_الشرطي_ويسجل_خطوته() {
        let mut graph = JidhrGraph::new();
        let a = graph.add_node(node("أ"));
        let b = graph.add_node(node("ب"));
        let c = graph.add_node(node("ج"));
        graph.add_relation(a, b, RelationKind::Conditional).unwrap();
        graph.add_relation(b, c, RelationKind::Conditional).unwrap();

        let trace = istidlal(&graph);

        assert_eq!(trace.status, ProofStatus::Derived);
        assert!(trace.steps.iter().any(|step| {
            step.rule == QiyasKind::QiyasIqtirani.label()
                && step.conclusion == "إذا كان أ فإن ج"
        }));
        assert!(trace.conclusion.as_ref().unwrap().contains("إذا كان أ فإن ج"));
    }

    #[test]
    fn يستنتج_القياس_الاستثنائي_بإثبات_المقدم() {
        let mut graph = JidhrGraph::new();
        let a = graph.add_node(node("أ").as_asserted());
        let b = graph.add_node(node("ب"));
        graph.add_relation(a, b, RelationKind::Conditional).unwrap();

        let trace = istidlal(&graph);

        assert_eq!(trace.status, ProofStatus::Derived);
        assert!(trace.steps.iter().any(|step| {
            step.rule == QiyasKind::QiyasIstithnai.label()
                && step.conclusion == "ب متحقق"
        }));
    }

    #[test]
    fn يستنتج_الشرط_المتسلسل_خطوة_بخطوة_بالاستثناء() {
        let mut graph = JidhrGraph::new();
        let a = graph.add_node(node("أ").as_asserted());
        let b = graph.add_node(node("ب"));
        let c = graph.add_node(node("ج"));
        graph.add_relation(a, b, RelationKind::Conditional).unwrap();
        graph.add_relation(b, c, RelationKind::Conditional).unwrap();

        let trace = istidlal(&graph);

        assert!(trace.steps.iter().any(|step| {
            step.rule == QiyasKind::QiyasIstithnai.label()
                && step.conclusion == "ب متحقق"
        }));
        assert!(trace.steps.iter().any(|step| {
            step.rule == QiyasKind::QiyasIstithnai.label()
                && step.conclusion == "ج متحقق"
        }));
    }

    #[test]
    fn يكشف_اجتماع_القضية_ونقيضها() {
        let mut graph = JidhrGraph::new();
        graph.add_node(node("أ"));
        graph.add_node(node("أ").as_negated());

        let trace = istidlal(&graph);

        assert_eq!(trace.status, ProofStatus::Tanaqud);
        assert_eq!(trace.steps.len(), 1);
        assert_eq!(trace.steps[0].premises, vec!["أ".to_owned(), "ليس أ".to_owned()]);
        assert!(trace.conclusion.as_ref().unwrap().contains("تناقض"));
    }

    #[test]
    fn يحفظ_ترقيم_خطوات_البرهان_ومقدماتها() {
        let mut graph = JidhrGraph::new();
        let a = graph.add_node(node("أ"));
        let b = graph.add_node(node("ب"));
        let c = graph.add_node(node("ج"));
        graph.add_relation(a, b, RelationKind::Conditional).unwrap();
        graph.add_relation(b, c, RelationKind::Conditional).unwrap();

        let trace = istidlal(&graph);

        assert!(!trace.steps.is_empty());
        for (index, step) in trace.steps.iter().enumerate() {
            assert_eq!(step.number, index + 1);
            assert_eq!(step.premises.len(), 2);
            assert!(!step.rule.is_empty());
            assert!(!step.conclusion.is_empty());
        }
    }

    #[test]
    fn يستنتج_القياس_الكلي_من_سلسلة_الصنف_والمحمول() {
        let mut graph = JidhrGraph::new();
        let a = graph.add_node(node("أ"));
        let b = graph.add_node(node("ب"));
        let c = graph.add_node(node("ج"));
        graph
            .add_relation(a, b, RelationKind::UniversalPredicate)
            .unwrap();
        graph
            .add_relation(b, c, RelationKind::UniversalPredicate)
            .unwrap();

        let trace = istidlal(&graph);

        assert_eq!(trace.status, ProofStatus::Derived);
        assert!(trace.steps.iter().any(|step| {
            step.rule == QiyasKind::QiyasKulfi.label()
                && step.conclusion == "كل أ هو ج"
        }));
    }

    #[test]
    fn ينزل_المحمول_الكلي_على_الفرد() {
        let mut graph = JidhrGraph::new();
        let socrates = graph.add_node(node("سقراط"));
        let human = graph.add_node(node("إنسان"));
        let mortal = graph.add_node(node("فان"));
        graph
            .add_relation(socrates, human, RelationKind::InstanceOf)
            .unwrap();
        graph
            .add_relation(human, mortal, RelationKind::UniversalPredicate)
            .unwrap();

        let trace = istidlal(&graph);

        assert_eq!(trace.status, ProofStatus::Derived);
        assert!(trace.conclusion.as_ref().unwrap().contains("سقراط هو فان"));
    }

    #[test]
    fn لا_ينتج_نتيجة_عند_غياب_قواعد_الاستدلال() {
        let mut graph = JidhrGraph::new();
        graph.add_node(node("أ"));

        let trace = istidlal(&graph);

        assert_eq!(trace.status, ProofStatus::NoConclusion);
        assert!(trace.steps.is_empty());
    }

    #[test]
    fn يرفض_الشجرة_المختلة_إعرابياً() {
        let mut graph = JidhrGraph::new();
        let a = graph.add_node(node("أ"));
        let b = graph.add_node(node("ب"));
        graph.nodes[a].iraab = IraabState::Mansoob;
        graph
            .add_relation(a, b, RelationKind::Conditional)
            .unwrap();

        assert_eq!(istidlal(&graph).status, ProofStatus::InvalidGraph);
    }
}
