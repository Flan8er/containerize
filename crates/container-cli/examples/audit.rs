//! Compares the model with the installed CLI and prints the differences.
//!
//!     cargo run -p container-cli --example audit

use container_cli::prelude::*;

fn main() -> Result<(), CliError> {
    let caps = ContainerCli::new().read_capabilities()?;
    println!(
        "container {}\n",
        caps.version().unwrap_or("(unknown version)")
    );
    print!("{}", caps.audit(&Command::schema()));
    Ok(())
}
