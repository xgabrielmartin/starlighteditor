#[derive(Debug, thiserror::Error)]
pub(crate) enum StoreError {
    #[error("no file name")]
    NoFileName,
    #[error("not a regular file")]
    NotRegularFile,
    #[error("no home folder")]
    NoConfigDir,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}
