use bstr::ByteSlice;
use gix::url::{Scheme, Url};

use std::path::{Component, Path, PathBuf};
use std::str::FromStr;

pub mod url;

#[derive(Clone)]
pub struct GitRepo {
    name: String,
    path: PathBuf,
}

impl GitRepo {
    pub fn new(name: String, path: PathBuf) -> Self {
        Self { name, path }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn relative_path(&self, root: &Path) -> &Path {
        self.path.strip_prefix(root).unwrap_or(&self.path)
    }
}

#[derive(Clone)]
pub enum GitRepoSource {
    Name(String),
    Path(String),
    Url {
        url: Url,
        host: String,
        path: String,
    },
}

impl FromStr for GitRepoSource {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let url = Url::try_from(s).map_err(|e| e.to_string())?;

        match url.scheme {
            Scheme::File => {
                let path = url.path.to_path().map_err(|e| e.to_string())?;

                for component in path.components() {
                    let Component::Normal(..) = component else {
                        return Err(format!("invalid repo: {s}"));
                    };
                }

                if s.contains('/') {
                    Ok(GitRepoSource::Path(s.into()))
                } else {
                    Ok(GitRepoSource::Name(s.into()))
                }
            }
            _ => {
                let host = url.host().ok_or(format!("invalid host for: {s}"))?;
                let relative_path =
                    normalize_path(&url).map_err(|_| format!("invalid path for: {s}"))?;

                Ok(GitRepoSource::Url {
                    url: url.clone(),
                    host: host.to_string(),
                    path: relative_path,
                })
            }
        }
    }
}

#[cfg(test)]
mod git_repo_source_tests {
    use super::GitRepoSource;
    use std::path::PathBuf;

    #[test]
    fn parse_name() {
        let repo: GitRepoSource = "friday".parse().unwrap();

        assert!(matches!(repo, GitRepoSource::Name(r) if r == "friday"));
    }

    #[test]
    fn parse_short_path() {
        let repo: GitRepoSource = "rails/rails".parse().unwrap();

        assert!(matches!(repo, GitRepoSource::Path(r) if r == "rails/rails"));
    }

    #[test]
    fn errors_on_absolute_path() {
        let result = "/opt".parse::<GitRepoSource>();

        assert!(result.is_err());
        assert_eq!("invalid repo: /opt", result.err().unwrap());
    }

    #[test]
    fn errors_on_path_traversal() {
        let result = "../evil".parse::<GitRepoSource>();

        assert!(result.is_err());
        assert_eq!("invalid repo: ../evil", result.err().unwrap());
    }

    #[test]
    fn parse_http_url() {
        let repo: GitRepoSource = "https://github.com/skipkayhil/sdev.git".parse().unwrap();

        let GitRepoSource::Url { url, host, path } = repo else {
            panic!("repo is not a GitRepoSource::Url")
        };

        assert_eq!("https://github.com/skipkayhil/sdev.git", url.to_string());
        assert_eq!("github.com", host);
        assert_eq!(PathBuf::from("skipkayhil/sdev"), path);
    }

    #[test]
    fn parse_ssh_url() {
        let repo: GitRepoSource = "git@github.com:skipkayhil/sdev.git".parse().unwrap();

        let GitRepoSource::Url { url, host, path } = repo else {
            panic!("repo is not a GitRepoSource::Url")
        };

        assert_eq!("git@github.com:skipkayhil/sdev.git", url.to_string());
        assert_eq!("github.com", host);
        assert_eq!(PathBuf::from("skipkayhil/sdev"), path);
    }
    #[test]
    fn errors_on_url_path_traversal() {
        let result = "git@github.com:../evil.git".parse::<GitRepoSource>();

        assert!(result.is_err());
        assert_eq!(
            "invalid path for: git@github.com:../evil.git",
            result.err().unwrap()
        );
    }
}

#[derive(Debug)]
pub enum PathNormalizationError {
    Encoding,
    Format,
}

pub fn normalize_path(url: &gix::Url) -> Result<String, PathNormalizationError> {
    let path = url
        .path
        .trim_suffix(b".git")
        .to_path()
        .map_err(|_| PathNormalizationError::Encoding)?;

    let mut buffer = PathBuf::new();

    for component in path.components() {
        match component {
            Component::RootDir => (),
            Component::Normal(..) => buffer.push(component),
            _ => return Err(PathNormalizationError::Format),
        };
    }

    Ok(buffer
        .to_str()
        .ok_or(PathNormalizationError::Encoding)?
        .to_string())
}

#[cfg(test)]
mod tests {
    use super::normalize_path;

    #[test]
    fn normalizes_path_of_http_url() {
        let url = gix::Url::from_bytes("https://github.com/skipkayhil/sdev.git".into())
            .expect("http url parses");

        let path = normalize_path(&url).expect("path is utf8");

        assert_eq!("skipkayhil/sdev", path);
    }

    #[test]
    fn normalizes_path_of_http_url_with_dot() {
        let url = gix::Url::from_bytes("https://github.com/rubygems/rubygems.org".into())
            .expect("http url parses");

        let path = normalize_path(&url).expect("path is utf8");

        assert_eq!("rubygems/rubygems.org", path);
    }

    #[test]
    fn normalizes_path_of_ssh_url() {
        let url = gix::Url::from_bytes("git@github.com:skipkayhil/sdev.git".into())
            .expect("http url parses");

        let path = normalize_path(&url).expect("path is utf8");

        assert_eq!("skipkayhil/sdev", path);
    }
}
