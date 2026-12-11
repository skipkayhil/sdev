use std::env;
use std::fs;
use std::path::Component;
use std::path::Path;

use anyhow::anyhow;
use bstr::ByteSlice;
use gix::remote::Direction;

pub const ORIGIN: &str = "origin";
const UPSTREAM: &str = "upstream";

pub fn try_file_url_from_pwd(path: &Path, lines: Option<(usize, usize)>) -> anyhow::Result<String> {
    let pwd = env::current_dir()?;
    let repo = gix::discover(pwd)?;

    let git_ref = lines
        .map(|_| repo.head_commit().map(|commit| commit.id().to_string()))
        .transpose()?;

    let repo_root = repo.workdir().ok_or(anyhow!("No worktree"))?;

    let canonical_path = fs::canonicalize(path)?;

    let relative_path = canonical_path
        .strip_prefix(repo_root)
        .map_err(|_| anyhow!("Path not in worktree"))?
        .to_str()
        .ok_or(anyhow!("Path is invalid UTF-8"))?;

    Ok(UrlStrategy::try_from(&repo)?.file_url(relative_path, git_ref, lines))
}

#[derive(thiserror::Error, Debug)]
#[error("error inspecting repository")]
pub enum Error {
    MissingOriginForFork,
    MissingRemoteHost,
    MissingRemoteUrl(Remote),
    MissingTargetRemote,
    PathEncoding(#[source] bstr::Utf8Error),
    PathFormat,
    UnsupportedHost(String),
}

#[derive(Clone, Copy, Debug)]
pub enum Remote {
    Origin,
    Upstream,
}

pub enum UrlStrategy {
    GithubOrigin {
        host: String,
        path: String,
    },
    GithubUpstream {
        host: String,
        path: String,
        source: String,
    },
}

impl TryFrom<&gix::Repository> for UrlStrategy {
    type Error = Error;

    fn try_from(repo: &gix::Repository) -> Result<Self, Error> {
        let (target_remote, remote_type) = if let Ok(upstream) = repo.find_remote(UPSTREAM) {
            (upstream, Remote::Upstream)
        } else if let Ok(origin) = repo.find_remote(ORIGIN) {
            (origin, Remote::Origin)
        } else {
            Err(Error::MissingTargetRemote)?
        };

        let target_git_url = target_remote
            .url(Direction::Fetch)
            .ok_or(Error::MissingRemoteUrl(remote_type))?;
        let target_host = target_git_url.host().ok_or(Error::MissingRemoteHost)?;

        let target_path =
            crate::repo::normalize_path(target_git_url).map_err(|_| Error::PathFormat)?;

        Ok(match target_host {
            "github.com" => match remote_type {
                Remote::Origin => Self::GithubOrigin {
                    host: target_host.into(),
                    path: target_path,
                },
                Remote::Upstream => {
                    let origin = repo
                        .find_remote(ORIGIN)
                        .map_err(|_| Error::MissingOriginForFork)?;

                    let url = origin
                        .url(Direction::Fetch)
                        .ok_or(Error::MissingRemoteUrl(Remote::Origin))?;

                    let source = {
                        let path = url.path.to_path().map_err(Error::PathEncoding)?;

                        path.with_extension("")
                            .components()
                            .find_map(|c| match c {
                                Component::Normal(s) => Some(s),
                                _ => None,
                            })
                            .ok_or(Error::PathFormat)?
                            .to_str()
                            .ok_or(Error::PathFormat)?
                            .to_string()
                    };

                    Self::GithubUpstream {
                        host: target_host.into(),
                        path: target_path,
                        source,
                    }
                }
            },
            _ => return Err(Error::UnsupportedHost(target_host.into())),
        })
    }
}

impl UrlStrategy {
    pub fn pull_request_url(&self, branch: &bstr::BStr, target: Option<&str>) -> String {
        match self {
            Self::GithubOrigin { host, path } => {
                let target_string = target.map(|name| format!("{name}...")).unwrap_or_default();

                format!("https://{host}/{path}/pull/{target_string}{branch}")
            }
            Self::GithubUpstream { host, path, source } => {
                let target_string = target.map(|name| format!("{name}...")).unwrap_or_default();

                format!("https://{host}/{path}/pull/{target_string}{source}:{branch}")
            }
        }
    }

    fn file_url(
        &self,
        relative_path: &str,
        maybe_ref: Option<String>,
        lines: Option<(usize, usize)>,
    ) -> String {
        match self {
            Self::GithubOrigin { host, path } | Self::GithubUpstream { host, path, .. } => {
                let git_ref = maybe_ref.unwrap_or_else(|| "-".into());

                let line_trailer = match lines {
                    Some((start, end)) if start == end => format!("#L{start}"),
                    Some((start, end)) => format!("#L{start}-L{end}"),
                    None => String::new(),
                };

                format!("https://{host}/{path}/blob/{git_ref}/{relative_path}{line_trailer}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::UrlStrategy;

    #[test]
    fn github_origin_pull_request_url_without_target() {
        let url_strategy = UrlStrategy::GithubOrigin {
            host: "github.com".into(),
            path: "skipkayhil/sdev".into(),
        };

        assert_eq!(
            "https://github.com/skipkayhil/sdev/pull/hm-asdf",
            url_strategy.pull_request_url("hm-asdf".into(), None)
        );
    }

    #[test]
    fn github_origin_pull_request_url_with_target() {
        let url_strategy = UrlStrategy::GithubOrigin {
            host: "github.com".into(),
            path: "rails/rails".into(),
        };

        assert_eq!(
            "https://github.com/rails/rails/pull/8-1-stable...hm-asdf",
            url_strategy.pull_request_url("hm-asdf".into(), Some("8-1-stable"))
        );
    }
}
