use std::path::Path;

use crate::repo::url::try_file_url_from_pwd;

pub fn run(path: &Path, lines: Option<(usize, usize)>) -> anyhow::Result<()> {
    println!("{}", try_file_url_from_pwd(path, lines)?);

    Ok(())
}
