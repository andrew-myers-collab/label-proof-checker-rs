use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = label_proof_checker_rs::cli::run(&args);
    print!("{}", result.out);
    eprint!("{}", result.err);
    // Flush before exit, because process::exit skips destructors.
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    std::process::exit(result.code);
}
