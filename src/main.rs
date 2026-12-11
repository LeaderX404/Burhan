//! نقطة تشغيل محرك برهان المنطقي.

mod compiler;

use compiler::iraab::IraabState;
use compiler::mantiq::istidlal;
use compiler::shajara::{JidhrGraph, JidhrNode, RelationKind};

fn main() {
    println!("برهان — محرك المنطق والاستدلال");
    println!("بناء شجرة المقدمات...");

    let mut shajara = JidhrGraph::new();

    // المقدمة الصغرى: سقراط فرد ينتمي إلى صنف الإنسان.
    let socrates = shajara.add_node(JidhrNode::new(
        "سقراط".chars(),
        "سقراط",
        IraabState::Marfoo,
    ));

    // موضوع المقدمة الكبرى: الإنسان.
    let human = shajara.add_node(JidhrNode::new(
        "إنسان".chars(),
        "إنسان",
        IraabState::Marfoo,
    ));

    // محمول المقدمة الكبرى: الفناء.
    let mortal = shajara.add_node(JidhrNode::new(
        "فان".chars(),
        "فان",
        IraabState::Marfoo,
    ));

    if let Err(error) =
        shajara.add_relation(socrates, human, RelationKind::InstanceOf)
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    if let Err(error) =
        shajara.add_relation(human, mortal, RelationKind::UniversalPredicate)
    {
        eprintln!("{error}");
        std::process::exit(1);
    }

    println!("المقدمة الكبرى: كل إنسان فان.");
    println!("المقدمة الصغرى: سقراط إنسان.");
    println!("\nتشغيل محرك الإعراب والاستدلال...");

    // istidlal يتحقق من الإعراب أولاً، ثم يطبق القياس.
    let natija = istidlal(&shajara);
    println!("{natija}");
}
