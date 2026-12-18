//! Compare the Burhan inference library with the pre-migration Rust oracle.
use super::{
    app,
    iraab::IraabState,
    mantiq::istidlal,
    shajara::{JidhrGraph, JidhrNode, Polarity, Relation, RelationKind},
};
use std::fmt::Write as _;

fn text(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\r', "\\r")
            .replace('\t', "\\t")
    )
}

fn boolean(value: bool) -> &'static str {
    if value {
        "حق"
    } else {
        "باطل"
    }
}

fn emit_fixture(graph: &JidhrGraph, source: &mut String, expected: &mut String) {
    source.push_str("اطبع_البرهان(استدل([\n");
    for (index, node) in graph.nodes.iter().enumerate() {
        let case = match node.iraab {
            IraabState::Marfoo => "مرفوع",
            IraabState::Mansoob => "منصوب",
            IraabState::Majroor => "مجرور",
        };
        if index > 0 {
            source.push_str(",\n");
        }
        write!(
            source,
            "عقدة({}, {}, {}, {}, {}, {}, [",
            text(&node.root.iter().collect::<String>()),
            text(&node.concept),
            text(case),
            boolean(node.polarity == Polarity::Nafi),
            boolean(node.is_asserted),
            boolean(node.is_verb),
        )
        .unwrap();
        for (index, edge) in node.relations.iter().enumerate() {
            if index > 0 {
                source.push_str(", ");
            }
            let kind = match edge.kind {
                RelationKind::Fael => "فاعل",
                RelationKind::Mafool => "مفعول",
                RelationKind::Mudaf => "إضافة",
                RelationKind::UniversalPredicate => "كلي",
                RelationKind::InstanceOf => "انتماء",
                RelationKind::Conditional => "شرطي",
            };
            write!(source, "[{}, {}]", text(kind), edge.target).unwrap();
        }
        source.push_str("])");
    }
    source.push_str("]))\nاطبع_سطر \"===\"\n");
    writeln!(expected, "{}===", istidlal(graph)).unwrap();
}

fn nodes(labels: &[&str]) -> JidhrGraph {
    let mut graph = JidhrGraph::new();
    for &label in labels {
        graph.add_node(JidhrNode::new(label.chars(), label, IraabState::Marfoo));
    }
    graph
}

#[test]
fn burhan_inference_matches_the_rust_trace_for_all_rule_families() {
    let mut source = include_str!("../../apps/lib/istidlal.burhan").to_owned();
    let mut expected = String::new();

    let mut chain = nodes(&["ج", "ب", "أ"]);
    chain.nodes[2].is_asserted = true;
    chain.add_relation(2, 1, RelationKind::Conditional).unwrap();
    chain.add_relation(1, 0, RelationKind::Conditional).unwrap();
    emit_fixture(&chain, &mut source, &mut expected);
    chain.add_relation(0, 2, RelationKind::Conditional).unwrap();
    emit_fixture(&chain, &mut source, &mut expected);

    let mut universal = nodes(&["سقراط", "إنسان", "حي", "فان"]);
    universal.add_relation(0, 1, RelationKind::InstanceOf).unwrap();
    universal.add_relation(1, 2, RelationKind::UniversalPredicate).unwrap();
    universal.add_relation(2, 3, RelationKind::UniversalPredicate).unwrap();
    emit_fixture(&universal, &mut source, &mut expected);

    let mut contradiction = nodes(&[" مطر ", "مطر"]);
    contradiction.nodes[0] = contradiction.nodes[0].clone().as_negated();
    emit_fixture(&contradiction, &mut source, &mut expected);
    emit_fixture(&nodes(&["مقدمة منفردة"]), &mut source, &mut expected);
    emit_fixture(&JidhrGraph::new(), &mut source, &mut expected);

    let mut invalid_target = nodes(&["أ"]);
    invalid_target.nodes[0].relations.push(Relation {
        kind: RelationKind::Conditional,
        target: 2,
    });
    emit_fixture(&invalid_target, &mut source, &mut expected);

    let mut grammar = nodes(&["كتب", "زيد", "رسالة", "عمرو"]);
    grammar.nodes[0] = grammar.nodes[0].clone().as_verb();
    emit_fixture(&grammar, &mut source, &mut expected);
    grammar.nodes[2].iraab = IraabState::Mansoob;
    grammar.nodes[3].iraab = IraabState::Majroor;
    grammar.add_relation(0, 1, RelationKind::Fael).unwrap();
    grammar.add_relation(0, 2, RelationKind::Mafool).unwrap();
    grammar.add_relation(2, 3, RelationKind::Mudaf).unwrap();
    emit_fixture(&grammar, &mut source, &mut expected);
    grammar.nodes[1].iraab = IraabState::Mansoob;
    emit_fixture(&grammar, &mut source, &mut expected);

    let actual = app::compile(&source).unwrap().capture("").unwrap();
    assert_eq!(actual, expected);
}
