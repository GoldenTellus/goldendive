//! goldendive CLI entry point.
#![forbid(unsafe_code)]

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match gd_cli::run(&args) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
        }
        Err(gd_cli::CliError::Report {
            exit_code, output, ..
        }) => {
            if !output.is_empty() {
                println!("{output}");
            }
            std::process::exit(exit_code);
        }
        Err(err) => {
            let json = args.iter().any(|arg| arg == "--json");
            if json {
                eprintln!("{}", err.to_json());
            } else {
                eprintln!("goldendive: {err}");
            }
            std::process::exit(err.exit_code());
        }
    }
}
