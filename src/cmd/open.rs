pub mod file {
    use std::path::Path;

    use crate::repo::url::try_file_url_from_pwd;

    pub fn run(path: &Path) -> anyhow::Result<()> {
        let url = try_file_url_from_pwd(path, None)?;

        println!("Opening {url}");

        opener::open(url)?;

        Ok(())
    }
}

pub mod pr {
    use gix::remote::Direction;
    use std::env;

    use crate::shell;

    use crate::repo::url::{ORIGIN, UrlStrategy};

    pub fn run(target: &Option<String>) -> anyhow::Result<()> {
        let pwd = env::current_dir()?;
        let repo = gix::discover(pwd)?;

        let head = repo.head_ref()?.ok_or(anyhow::anyhow!("detached head"))?;
        let branch = head.name().file_name();

        let url = UrlStrategy::try_from(&repo)?.pull_request_url(branch, target.as_deref());

        if let Some(remote) = head.remote(Direction::Fetch) {
            // TODO: it would be cool if a "git status" type check could be added here which ensure
            // the local branch is up to date with the remote branch
            remote?.name().expect("remote name not persisted?");
        } else {
            shell::new!("git", "push", "--set-upstream", ORIGIN, &branch.to_string()).run(true)?;
        }

        println!("Opening {url}");

        opener::open(url)?;

        Ok(())
    }
}
