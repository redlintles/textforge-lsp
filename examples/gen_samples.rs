//! Compiles `samples/clean.tft` to the two bytecode extensions
//! (`samples/clean.textforgebc`, `samples/clean.tfb`) and checks that the
//! bytecode runs exactly like the text pipeline.
//!
//! ```text
//! cargo run --example gen_samples
//! ```

use std::path::Path;

use textforge::api::processor::{TextForgeProcessor, TextForgeProcessorMethods};

fn main() {
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples");
    let input = "  hello    world  ";

    let mut processor = TextForgeProcessor::new();
    let text_id = processor
        .get_pipeline_from_file(&samples.join("clean.tft"))
        .expect("clean.tft parses");
    let expected = processor
        .process_all(&text_id, input)
        .expect("clean.tft runs");

    for name in ["clean.textforgebc", "clean.tfb"] {
        let path = samples.join(name);
        // Writing replaces the file, but the writer wants an existing path or a new one.
        let _ = std::fs::remove_file(&path);
        processor
            .write_to_bytecode_file(&text_id, &path)
            .expect("bytecode written");
        let id = processor
            .read_from_bytecode_file(&path)
            .expect("bytecode read back");
        let got = processor.process_all(&id, input).expect("bytecode runs");
        assert_eq!(got, expected, "{name} differs from clean.tft");
        println!(
            "{name}: {} bytes, output {got:?}",
            std::fs::metadata(&path).unwrap().len()
        );
    }
}
