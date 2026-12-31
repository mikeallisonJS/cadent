//! `cadent-speech`: the speech worker (`--worker`), and the bench (`bench`).
//!
//! The only executable that links the speech runtime. The resident process
//! starts it, talks to it over its standard streams, and ends it to give the
//! model's memory back. `fetch` downloads one model file, so that the code
//! which speaks HTTP is never loaded into the resident process. `resident` runs the resident process from this
//! executable with itself as the worker, which is how the cost of shipping
//! one executable instead of two is measured.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = cadent::platform::helper(&args) {
        std::process::exit(code);
    }
    let code = match args.first().map(String::as_str) {
        Some("--worker") => cadent::speech::worker::serve(),
        Some("bench") => cadent::bench::run(&args[1..]),
        Some("fetch") => cadent::fetch::run(&args[1..]),
        Some("resident") => {
            std::env::set_var(
                "CADENT_SPEECH_WORKER",
                std::env::current_exe().unwrap_or_default(),
            );
            cadent::resident::run()
        }
        _ => {
            eprintln!("usage: cadent-speech --worker | cadent-speech bench --model FILE --clips A.wav,B.wav | cadent-speech resident");
            2
        }
    };
    std::process::exit(code);
}
