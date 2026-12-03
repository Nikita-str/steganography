use super::pic::PicArgs;
use super::txt::TxtArgs;
use clap::Parser;

#[derive(Parser, Debug)]
pub struct Cli {
    #[command(subcommand)]
    pub cmd: CliCmd,
}

#[derive(Parser, Debug)]
pub enum CliCmd {
    #[command(name = "txt")]
    TxtCmd(TxtArgs),

    #[command(name = "pic")]
    PicCmd(PicArgs),
}
