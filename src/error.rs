//! Errors shared by every part. `Input` ends the run with exit code 2, `Api` with exit code 3.
//! 誤りの型。Input = 入力の誤り(終了コード 2)、Api = API・通信の誤り(終了コード 3)。

use std::fmt;
use std::io;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// bad input or a file problem (exit 2) / 入力やファイルの誤り
    Input(String),
    /// API or network error (exit 3) / API・通信の誤り
    Api(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Input(s) | Error::Api(s) => f.write_str(s),
        }
    }
}

impl std::error::Error for Error {}

pub type Res<T> = Result<T, Error>;

pub fn input<T>(msg: impl Into<String>) -> Res<T> {
    Err(Error::Input(msg.into()))
}

pub fn api<T>(msg: impl Into<String>) -> Res<T> {
    Err(Error::Api(msg.into()))
}

/// The name of the error class an OS error would have in the Python version (shown in messages).
/// Python 版で同じ誤りが持つクラス名(メッセージに出る)。
pub fn io_name(e: &io::Error) -> &'static str {
    use io::ErrorKind::*;
    match e.kind() {
        NotFound => "FileNotFoundError",
        PermissionDenied => "PermissionError",
        AlreadyExists => "FileExistsError",
        IsADirectory => "IsADirectoryError",
        NotADirectory => "NotADirectoryError",
        _ => "OSError",
    }
}
