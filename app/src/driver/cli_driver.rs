use clap::Parser;

#[derive(Parser)]
#[command(
    name = "vib",
    version,
    about = "Manage a shell and editor setup from one git repository",
    arg_required_else_help = true
)]
pub struct Cli {}

#[cfg(test)]
mod tests {
    use clap::error::ErrorKind;
    use clap::Parser;

    use super::Cli;

    #[test]
    fn the_version_flag_prints_the_binary_name_and_the_crate_version() {
        let shown = Cli::try_parse_from(["vib", "--version"]).err().unwrap();

        assert_eq!(shown.kind(), ErrorKind::DisplayVersion);
        assert_eq!(
            shown.to_string(),
            concat!("vib ", env!("CARGO_PKG_VERSION"), "\n")
        );
    }
}
