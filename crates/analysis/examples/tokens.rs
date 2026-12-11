//! Prints the tokens of each analyzer for a text: `cargo run -p analysis --example tokens -- "rue de la loi"`.
fn main() {
    let text = std::env::args().nth(1).unwrap_or_default();
    for a in [analysis::Analyzer::Query, analysis::Analyzer::Street, analysis::Analyzer::Admin, analysis::Analyzer::Phrase] {
        let t: Vec<String> = analysis::analyze(a, &text).into_iter().map(|t| format!("{}@{}", t.text, t.position)).collect();
        println!("{a:?}: {t:?}");
    }
}
