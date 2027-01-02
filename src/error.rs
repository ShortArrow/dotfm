use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("config not found at {path}. run `dotfm init` first")]
    ConfigMissing { path: PathBuf },

    #[error("{path}: `enabled` must be an array of strings, but {found}")]
    EnabledNotStrings { path: PathBuf, found: String },

    #[error("config already exists at {path}. use --force to overwrite")]
    ConfigExists { path: PathBuf },

    #[error("dotfiles root {path} does not contain dotfm.toml")]
    RegistryMissing { path: PathBuf },

    #[error(
        "no dotfm.toml in {path}. run `dotfm init` in your dotfiles folder, the one that holds dotfm.toml, or pass --dotfiles <path>"
    )]
    NotADotfilesFolder { path: PathBuf },

    #[error(
        "the config {path} does not name your dotfiles folder. set `dotfiles_root` in it to the full path of that folder, or pass --dotfiles <path>"
    )]
    DotfilesRootMissing { path: PathBuf },

    #[error(
        "in the file {path}, `dotfiles_root` is \"{value}\", which is not a full path; write the full path, or one that begins with ~/ or $HOME"
    )]
    DotfilesRootRelative { path: PathBuf, value: String },

    #[error(
        "in the file {registry}, the destination \"{value}\" does not give a full path; write the full path, or one that begins with ~/ or with a variable that is set to a full path"
    )]
    DestinationRelative { registry: PathBuf, value: String },

    #[error(
        "the variable {name} is not set or is empty; set it, or change the path; if the path has a folder with a $ in its name, write $$ for that sign"
    )]
    VariableNotSet { name: String },

    #[error(
        "the `${{` in \"{written}\" has no name or no closing `}}`; complete it, or write `$${{` if a folder has `${{` in its name"
    )]
    VariableNotComplete { written: String },

    #[error("unknown tool `{name}`. available: {available}")]
    UnknownTool { name: String, available: String },

    #[error("tool `{name}` is not enabled on this machine")]
    NotEnabled { name: String },

    #[error("tool `{name}` has no configuration for the current OS")]
    UnsupportedOs { name: String },

    #[error(
        "destination {path} exists and is not a symlink managed by dotfm; use --force to back it up and replace"
    )]
    DestinationOccupied { path: PathBuf },

    #[error("cannot back up {path}: {backup} already exists. move or delete {backup}, then rerun")]
    BackupOccupied { path: PathBuf, backup: PathBuf },

    #[error(
        "cannot create {path}: {blocker} is not a directory. move or delete {blocker}, then rerun"
    )]
    ParentNotDirectory { path: PathBuf, blocker: PathBuf },

    #[error(
        "replacing destination {path} would take away the source {src}; change the destination in dotfm.toml"
    )]
    DestinationHoldsSource { path: PathBuf, src: PathBuf },

    #[error(
        "destination {path} is in the dotfiles folder because it is reached through a linked folder; dotfm does not replace it; change the destination in dotfm.toml"
    )]
    DestinationInDotfiles { path: PathBuf },

    #[error(
        "destination {path} is in the dotfiles folder because it is reached through a linked folder; dotfm does not replace it; change the destination in dotfm.toml, or, if dotfm made the link, delete the link and run `dotfm apply` again"
    )]
    LinkInDotfiles { path: PathBuf },

    #[error(
        "two links go to {path}: one to {src}, and one of the tool `{tool}` to {other}; keep one of them in dotfm.toml, or change a destination"
    )]
    TwoSources {
        path: PathBuf,
        src: PathBuf,
        tool: String,
        other: PathBuf,
    },
}
