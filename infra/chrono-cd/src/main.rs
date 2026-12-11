use chrono_app_infra::{deploy, release, scope};

// verus-boundary fa1969ee7af9545b62f0ebf8ce688887ae969893e6353618fd2e74f1763149ff Dispatch CLI arguments to the registered Rust command and map its result to the process exit status.
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.split_first() {
        Some((command, rest)) if command == "deploy" => deploy::run(rest),
        Some((command, rest)) if command == "release" => release::run(rest),
        Some((command, rest)) if command == "scope" => scope::run(rest),
        _ => Err(anyhow::anyhow!("Expected release, deploy or scope")),
    };
    if let Err(error) = result {
        eprintln!("{error:#}");
        std::process::exit(1);
    }
}
