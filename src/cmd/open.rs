pub mod file {
    use anyhow::anyhow;
    use std::env;
    use std::fs;
    use std::path::Path;

    use crate::repo::url::UrlStrategy;

    pub fn run(path: &Path) -> anyhow::Result<()> {
        let pwd = env::current_dir()?;
        let repo = gix::discover(pwd)?;

        let repo_root = repo.workdir().ok_or(anyhow!("No worktree"))?;

        let canonical_path = fs::canonicalize(path)?;

        let relative_path = canonical_path
            .strip_prefix(repo_root)
            .map_err(|_| anyhow!("Path not in worktree"))?
            .to_str()
            .ok_or(anyhow!("Path is invalid UTF-8"))?;

        let url = UrlStrategy::try_from(&repo)?.file_url(relative_path);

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
