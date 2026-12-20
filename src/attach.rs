use std::path::PathBuf;
use std::str::FromStr;

use eyre::{OptionExt, eyre};
use forgejo_api::Forgejo;
use forgejo_api::structs::{
    EditIssueCommentOption, EditIssueOption, IssueCreateIssueAttachmentQuery,
    IssueCreateIssueCommentAttachmentQuery,
};

use crate::repo::RepoName;

#[derive(Clone, Debug)]
pub struct Attachment {
    path: PathBuf,
    alt: Option<String>,
}

impl FromStr for Attachment {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (path, alt) = match s.rsplit_once('#') {
            _ if std::path::Path::new(s).is_file() => (s, None),
            Some((path, alt)) if !path.is_empty() => {
                (path, Some(alt.to_owned()).filter(|alt| !alt.is_empty()))
            }
            _ => (s, None),
        };
        let path = PathBuf::from(path);
        if !path.is_file() {
            return Err(format!("{} is not a file", path.display()));
        }
        Ok(Attachment { path, alt })
    }
}

impl Attachment {
    fn file_name(&self) -> eyre::Result<String> {
        Ok(self
            .path
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| eyre!("{} does not have a utf8 file name", self.path.display()))?
            .to_owned())
    }

    fn markdown(&self, name: &str, url: &url::Url) -> String {
        let alt = self.alt.as_deref().unwrap_or(name);
        let is_image = self
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "bmp"
                )
            });
        if is_image {
            format!("![{alt}]({url})")
        } else {
            format!("[{alt}]({url})")
        }
    }
}

pub fn ensure_unique(attachments: &[Attachment]) -> eyre::Result<()> {
    for (i, a) in attachments.iter().enumerate() {
        if attachments[..i].iter().any(|b| b.path == a.path) {
            eyre::bail!("{} is attached more than once", a.path.display());
        }
    }
    Ok(())
}

fn append(body: &str, links: &[String]) -> String {
    let links = links.join("\n\n");
    if body.trim().is_empty() {
        links
    } else {
        format!("{}\n\n{links}", body.trim_end())
    }
}

pub async fn to_issue(
    repo: &RepoName,
    api: &Forgejo,
    index: i64,
    attachments: &[Attachment],
) -> eyre::Result<()> {
    if attachments.is_empty() {
        return Ok(());
    }
    let mut links = Vec::with_capacity(attachments.len());
    for attachment in attachments {
        let name = attachment.file_name()?;
        let uploaded = api
            .issue_create_issue_attachment(
                repo.owner(),
                repo.name(),
                index,
                &tokio::fs::read(&attachment.path).await?,
                IssueCreateIssueAttachmentQuery {
                    name: Some(name.clone()),
                    updated_at: None,
                },
            )
            .await?;
        let url = uploaded
            .browser_download_url
            .ok_or_eyre("attachment does not have a download url")?;
        links.push(attachment.markdown(&name, &url));
    }
    let issue = api
        .issue_get_issue(repo.owner(), repo.name(), index)
        .await?;
    api.issue_edit_issue(
        repo.owner(),
        repo.name(),
        index,
        EditIssueOption {
            body: Some(append(issue.body.as_deref().unwrap_or_default(), &links)),
            #[allow(deprecated)]
            assignee: None,
            assignees: None,
            due_date: None,
            milestone: None,
            r#ref: None,
            state: None,
            title: None,
            unset_due_date: None,
            updated_at: None,
        },
    )
    .await?;
    Ok(())
}

pub async fn to_comment(
    repo: &RepoName,
    api: &Forgejo,
    id: i64,
    body: &str,
    attachments: &[Attachment],
) -> eyre::Result<()> {
    if attachments.is_empty() {
        return Ok(());
    }
    let mut links = Vec::with_capacity(attachments.len());
    for attachment in attachments {
        let name = attachment.file_name()?;
        let uploaded = api
            .issue_create_issue_comment_attachment(
                repo.owner(),
                repo.name(),
                id,
                &tokio::fs::read(&attachment.path).await?,
                IssueCreateIssueCommentAttachmentQuery {
                    name: Some(name.clone()),
                    updated_at: None,
                },
            )
            .await?;
        let url = uploaded
            .browser_download_url
            .ok_or_eyre("attachment does not have a download url")?;
        links.push(attachment.markdown(&name, &url));
    }
    api.issue_edit_comment(
        repo.owner(),
        repo.name(),
        id,
        EditIssueCommentOption {
            body: append(body, &links),
            updated_at: None,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_alt_and_hash_in_name() {
        let dir = std::env::temp_dir().join("fj-attach-parse");
        std::fs::create_dir_all(&dir).unwrap();
        let hashed = dir.join("bug#2.png");
        let plain = dir.join("plain.png");
        std::fs::write(&hashed, b"x").unwrap();
        std::fs::write(&plain, b"x").unwrap();

        let a: Attachment = hashed.to_str().unwrap().parse().unwrap();
        assert_eq!((a.path, a.alt), (hashed, None));

        let a: Attachment = format!("{}#", plain.display()).parse().unwrap();
        assert_eq!((a.path, a.alt), (plain.clone(), None));

        let a: Attachment = format!("{}#Login error", plain.display()).parse().unwrap();
        assert_eq!((a.path, a.alt), (plain, Some("Login error".to_owned())));
    }

    #[test]
    fn append_to_empty_body() {
        assert_eq!(append("  \n", &["a".into(), "b".into()]), "a\n\nb");
    }

    #[test]
    fn append_after_body() {
        assert_eq!(append("hello\n", &["a".into()]), "hello\n\na");
    }

    #[test]
    fn image_gets_inline_markdown() {
        let a = Attachment {
            path: "shot.PNG".into(),
            alt: Some("Login error".into()),
        };
        let url = url::Url::parse("https://example.com/a/1").unwrap();
        assert_eq!(
            a.markdown("shot.PNG", &url),
            "![Login error](https://example.com/a/1)"
        );
    }

    #[test]
    fn other_file_gets_link() {
        let a = Attachment {
            path: "log.txt".into(),
            alt: None,
        };
        let url = url::Url::parse("https://example.com/a/2").unwrap();
        assert_eq!(
            a.markdown("log.txt", &url),
            "[log.txt](https://example.com/a/2)"
        );
    }
}
