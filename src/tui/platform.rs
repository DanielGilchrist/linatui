use std::io::Write;
use std::process::{Command, Stdio};

use anyhow::{Context, Result};

use crate::api::WebUrl;

#[derive(Debug, Clone, Copy)]
pub struct Platform {
    opener: &'static str,
    clipboard: &'static str,
    clipboard_args: &'static [&'static str],
    pub github: &'static str,
}

impl Platform {
    #[cfg(target_os = "macos")]
    pub fn host() -> Self {
        Self {
            opener: "open",
            clipboard: "pbcopy",
            clipboard_args: &[],
            github: "gh",
        }
    }

    #[cfg(target_os = "linux")]
    pub fn host() -> Self {
        Self {
            opener: "xdg-open",
            clipboard: "xclip",
            clipboard_args: &["-selection", "clipboard"],
            github: "gh",
        }
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    pub fn host() -> Self {
        compile_error!("linear-tui supports macOS and Linux only")
    }

    #[cfg(test)]
    pub fn inert() -> Self {
        Self {
            opener: "true",
            clipboard: "true",
            clipboard_args: &[],
            github: "true",
        }
    }

    #[cfg(test)]
    pub fn broken() -> Self {
        Self {
            opener: "linear-tui-no-such-opener",
            clipboard: "linear-tui-no-such-clipboard",
            clipboard_args: &[],
            github: "linear-tui-no-such-gh",
        }
    }

    pub fn edit(&self, path: &std::path::Path) -> Result<()> {
        let editor = ["VISUAL", "EDITOR"]
            .into_iter()
            .filter_map(|variable| std::env::var(variable).ok())
            .find(|editor| !editor.trim().is_empty())
            .unwrap_or_else(|| "vi".to_string());
        let mut words = editor.split_whitespace();
        let program = words.next().unwrap_or("vi");

        let status = Command::new(program)
            .args(words)
            .arg(path)
            .status()
            .with_context(|| format!("Could not run {program}"))?;

        anyhow::ensure!(status.success(), "{program} ended with an error");

        Ok(())
    }

    pub fn open_url(&self, url: &WebUrl) -> Result<()> {
        Command::new(self.opener)
            .arg(url.as_str())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("failed to launch {}", self.opener))?;

        Ok(())
    }

    pub fn copy_to_clipboard(&self, text: &str) -> Result<()> {
        let mut child = Command::new(self.clipboard)
            .args(self.clipboard_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("failed to launch {}", self.clipboard))?;

        child
            .stdin
            .take()
            .context("clipboard stdin unavailable")?
            .write_all(text.as_bytes())?;
        child.wait()?;

        Ok(())
    }
}
