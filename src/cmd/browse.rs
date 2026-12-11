use std::path::Path;

use crate::repo::url::try_file_url_from_pwd;

pub fn run(path: &Path) -> anyhow::Result<()> {
    println!("{}", try_file_url_from_pwd(path)?);

    Ok(())
}
