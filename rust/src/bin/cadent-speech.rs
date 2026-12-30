//! `cadent-speech`: the speech worker (`--worker`), and the bench (`bench`).
//!
//! The only executable that links the speech runtime. The resident process
//! starts it, talks to it over its standard streams, and ends it to give the
//! model's memory back.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--worker") => cadent::speech::worker::serve(),
        Some("bench") => cadent::bench::run(&args[1..]),
        _ => {
            eprintln!("usage: cadent-speech --worker | cadent-speech bench --model FILE --clips A.wav,B.wav");
            2
        }
    };
    std::process::exit(code);
}
