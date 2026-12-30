use std::path::Path;
use std::time::Duration;

use lumen_core::{Error, Result};
use lumen_process::environment;
use reqwest::Url;

use super::run::{Command, Ending, Limits, Runs};
use super::worktree::{SETTINGS, git};

const LIMITS: Limits = Limits {
    time: Duration::from_secs(120),
    output_bytes: 16 * 1024,
};
const AGENT_OF_SSH: &str = "SSH_AUTH_SOCK";

pub struct Remote {
    address: String,
    pub shown: String,
}

impl Remote {
    pub fn of(repo: &Path) -> Result<Option<Self>> {
        let names = git(repo, &["remote"], "")?;
        let names: Vec<&str> = names.lines().collect();
        let name = match names[..] {
            [only] => only,
            _ if names.contains(&"origin") => "origin",
            _ => return Ok(None),
        };
        let setting = |end: &str| {
            let key = format!("remote.{name}.{end}");
            git(repo, &["config", "--default", "", "--get", &key], "")
        };
        let own = setting("pushurl")?;
        let address = if own.is_empty() { setting("url")? } else { own };
        Ok(Self::at(&address))
    }

    fn at(address: &str) -> Option<Self> {
        let shown = match Url::parse(address) {
            Ok(url) if ["https", "ssh"].contains(&url.scheme()) => without_secrets(url)?,
            _ if Path::new(address).is_absolute() || host_and_path(address).is_some() => {
                address.to_owned()
            }
            _ => return None,
        };
        Some(Self {
            address: address.to_owned(),
            shown,
        })
    }

    pub fn compare_page(&self, main: &str, branch: &str) -> Option<String> {
        let path = match Url::parse(&self.address) {
            Ok(url) if url.host_str() == Some("github.com") => url.path().to_owned(),
            _ => host_and_path(&self.address)
                .filter(|(host, _)| *host == "github.com")
                .map(|(_, path)| path.to_owned())?,
        };
        let path = path.trim_matches('/');
        let path = path.strip_suffix(".git").unwrap_or(path);
        let mut page = Url::parse("https://github.com").ok()?;
        page.path_segments_mut()
            .ok()?
            .extend(path.split('/'))
            .push("compare")
            .push(&format!("{main}...{branch}"));
        page.set_query(Some("expand=1"));
        Some(page.into())
    }

    pub async fn receive(&self, runs: &Runs, dir: &Path, commit: &str, branch: &str) -> Result<()> {
        let mut argv = vec!["git".to_owned()];
        let quiet = ["credential.interactive=false", "core.askPass="];
        for setting in SETTINGS.iter().chain(&quiet) {
            argv.extend(["-c".to_owned(), (*setting).to_owned()]);
        }
        let to = format!("{commit}:refs/heads/{branch}");
        argv.extend(["push", "--no-verify", "--", &self.address, &to].map(str::to_owned));
        let mut env: Vec<(String, String)> = environment::for_git()
            .into_iter()
            .chain(std::env::var_os(AGENT_OF_SSH).map(|agent| (AGENT_OF_SSH.into(), agent)))
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        let rules = [
            ("GIT_TERMINAL_PROMPT", "0"),
            ("GIT_ALLOW_PROTOCOL", "https:ssh:file"),
            ("GIT_SSH_COMMAND", "ssh -oBatchMode=yes"),
        ];
        env.extend(rules.map(|(name, value)| (name.to_owned(), value.to_owned())));
        let command = Command {
            argv,
            dir: dir.to_owned(),
            env,
        };
        let record = runs.run(&command, LIMITS, std::future::pending()).await?;
        match record.ending {
            Ending::Exited { code: Some(0) } => Ok(()),
            Ending::TimedOut => Err(Error::Upstream(format!(
                "{} did not answer in time, look there before you push again",
                self.shown
            ))),
            _ => {
                let said = record.stderr.first.replace(&self.address, &self.shown);
                let reason: Vec<&str> = said.split_whitespace().collect();
                Err(Error::Upstream(format!("git failed: {}", reason.join(" "))))
            }
        }
    }
}

fn without_secrets(mut url: Url) -> Option<String> {
    url.set_password(None).ok()?;
    if url.scheme() == "https" {
        url.set_username("").ok()?;
    }
    url.set_query(None);
    url.set_fragment(None);
    Some(url.into())
}

fn host_and_path(address: &str) -> Option<(&str, &str)> {
    let (host, path) = address.split_once(':')?;
    let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
    let is_host = host.len() > 1
        && !host.starts_with('-')
        && !path.starts_with(':')
        && !path.starts_with("//")
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || ".-_".contains(c));
    is_host.then_some((host, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_shown_without_its_secrets() {
        let shown = |address| Remote::at(address).map(|remote| remote.shown);
        let https = Some("https://github.com/ana/app.git".to_owned());
        assert_eq!(shown("https://ana:token@github.com/ana/app.git"), https);
        assert_eq!(shown("https://token@github.com/ana/app.git"), https);
        let ssh = "git@github.com:ana/app.git";
        assert_eq!(shown(ssh).as_deref(), Some(ssh));
    }

    #[test]
    fn an_address_that_could_start_a_program_or_lies_in_the_repository_is_no_remote() {
        for address in [
            "ext::sh -c whoami",
            "./inside",
            "inside",
            "http://example.com/app",
            "-oProxyCommand=x:y",
            "",
        ] {
            assert!(Remote::at(address).is_none(), "{address}");
        }
    }

    #[test]
    fn only_github_has_a_page_to_open_the_pull_request() {
        let page = |address| Remote::at(address).unwrap().compare_page("main", "lumen/7");
        let expected = Some("https://github.com/ana/app/compare/main...lumen%2F7?expand=1".into());
        assert_eq!(page("https://ana:token@github.com/ana/app.git"), expected);
        assert_eq!(page("git@github.com:ana/app.git"), expected);
        assert_eq!(page("ssh://git@github.com/ana/app"), expected);
        assert_eq!(page("https://example.com/ana/app.git"), None);
    }
}
