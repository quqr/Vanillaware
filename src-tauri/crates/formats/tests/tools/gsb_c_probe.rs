use std::path::Path;

fn main() {
    for arg in std::env::args().skip(1) {
        let bytes = match std::fs::read(Path::new(&arg)) {
            Ok(bytes) => bytes,
            Err(err) => {
                println!("{arg}\tERROR {err}");
                continue;
            }
        };
        let lines = formats::document::gsb_c::decompile(&bytes);
        println!("===== {arg} ({} lines) =====", lines.len());
        for line in lines.iter().take(200) {
            println!("{line}");
        }
        if lines.len() > 200 {
            println!("// ... {} more lines", lines.len() - 200);
        }
    }
}
