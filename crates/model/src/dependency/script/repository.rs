use std::fmt::{self, Write};

use super::{
    IvyRepository, IvyRoot, Repository,
    config::{FILE_SCHEME, GOOGLE_URL, MAVEN_CENTRAL_URL, PATH_SEPARATORS, PLUGIN_PORTAL_URL, URI_SEPARATOR},
};

pub fn described<'a>(repository: &'a Repository, name: &'a str) -> impl fmt::Display + 'a {
    fmt::from_fn(move |f| {
        let path = match repository {
            Repository::Remote(url, _)
                if [MAVEN_CENTRAL_URL, GOOGLE_URL, PLUGIN_PORTAL_URL].contains(&url.as_str()) =>
            {
                return f.write_str(name);
            }
            Repository::Remote(url, _)
            | Repository::Ivy(IvyRepository {
                root: IvyRoot::Url(url),
                ..
            }) => return write!(f, "{name}({url})"),
            Repository::FlatDir(dirs) => {
                write!(f, "{name}(")?;
                dirs.iter().enumerate().try_for_each(|(index, dir)| {
                    let separator = if index == 0 { "" } else { ", " };
                    write!(f, "{separator}{}", dir.display())
                })?;
                return f.write_char(')');
            }
            Repository::MavenLocal => return f.write_str(name),
            Repository::Maven(path)
            | Repository::Ivy(IvyRepository {
                root: IvyRoot::Path(path),
                ..
            }) => path.to_string_lossy(),
        };
        write!(f, "{name}({FILE_SCHEME}")?;
        path.split(PATH_SEPARATORS)
            .filter(|part| !part.is_empty())
            .try_for_each(|part| write!(f, "{part}{URI_SEPARATOR}"))?;
        f.write_char(')')
    })
}
