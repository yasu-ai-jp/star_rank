//! star_rank: rank GitHub users by the total stars of their own public repositories.
//! star_rank: GitHub の利用者を、自分の公開リポジトリのスターの合計で並べる。
//!
//! You give a list of GitHub logins (a text file, or a GitHub user search). It reads the public GitHub REST API (read only)
//! and writes a JSON data file, a standalone HTML page and/or a Markdown table.
//!
//! 目次(どこに何があるか):
//! - `cli`      入口(run)。引数の検査・集める/読む・書く・終了コード
//! - `argparse` コマンドライン(Python の argparse と同じ読み方)
//! - `http`     GitHub API の口(Client・Transport・トークンとリダイレクトの扱い)
//! - `collect`  利用者検索・1アカウントのリポジトリの集計(2回読み)
//! - `data`     Row・検査(validate_data)・順位・前回との差
//! - `render`   HTML・Markdown
//! - `output`   出力ファイルの書き出し(ロック・排他的な作成・その場で上書き)
//! - `json`     JSON の読み書き(同じキーの繰り返しは誤り)
//! - `pytext`   Python と同じ動きの小さな文字列の部品
//! - `selftest` `--selftest`(通信しない自己検査。tests/selftest.rs からも走る)
//!
//! Exit codes: 0 = done / 1 = done, but some logins were not found / 2 = bad input / 3 = API or network error (nothing written)

pub mod argparse;
pub mod cli;
pub mod collect;
pub mod data;
pub mod error;
pub mod http;
pub mod json;
pub mod output;
pub mod pytext;
pub mod render;
pub mod selftest;
pub mod selftest_io;
