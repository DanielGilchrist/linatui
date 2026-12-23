use std::ffi::OsString;
use std::fmt::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use anyhow::{bail, ensure, Context, Result};
use linatui::APP_NAME;
use sha2::{Digest, Sha256};

use crate::build::{Build, Channel, THIS};

const RELEASES: &str = "https://github.com/DanielGilchrist/linatui/releases";
const RELEASES_VARIABLE: &str = "LINATUI_RELEASES";
const DOWNLOADING: &str = ".linatui-update.";
const CHECKSUMS: &str = "SHA256SUMS";
const BUILD_DIRECTORY_MARK: &str = "CACHEDIR.TAG";

#[derive(clap::Args)]
pub struct Wanted {
    #[arg(
        long,
        conflicts_with = "nightly",
        help = "The newest release, now and for later updates"
    )]
    stable: bool,

    #[arg(
        long,
        help = "The newest build of the main branch, now and for later updates"
    )]
    nightly: bool,
}

impl Wanted {
    fn channel(&self) -> Option<Channel> {
        match (self.stable, self.nightly) {
            (true, _) => Some(Channel::Stable),
            (false, true) => Some(Channel::Nightly),
            (false, false) => None,
        }
    }
}

pub fn run(wanted: &Wanted) -> Result<()> {
    let channel = channel(THIS, wanted.channel())?;
    let program = std::env::current_exe()
        .and_then(|exe| exe.canonicalize())
        .context("Could not locate this program")?;

    ensure!(
        !in_build_directory(&program),
        "{} is in a build directory. Run the installed {APP_NAME} to update it",
        program.display()
    );

    let published = Published::on(channel);
    let expected = published.checksum()?;

    if checksum_of(&program)? == expected {
        println!("Already the newest {channel} build, {THIS}");
        return Ok(());
    }

    println!("Downloading the newest {channel} build");
    let version = install(&published, &expected, &program)?;
    println!("Installed {version}, was {THIS}");

    Ok(())
}

fn channel(build: Build, asked: Option<Channel>) -> Result<Channel> {
    asked.or(build.channel()).with_context(|| {
        format!(
            "This was built from a checkout, {build}. Run ./install.sh there to update it, \
             or pass --stable or --nightly to replace it with a published build"
        )
    })
}

fn in_build_directory(program: &Path) -> bool {
    program
        .ancestors()
        .any(|directory| directory.join(BUILD_DIRECTORY_MARK).exists())
}

fn install(published: &Published, expected: &Checksum, program: &Path) -> Result<String> {
    let directory = program.parent().context("The program has no directory")?;
    discard_interrupted(directory);

    let fresh = tempfile::Builder::new()
        .prefix(DOWNLOADING)
        .tempfile_in(directory)
        .with_context(|| format!("Could not write to {}", directory.display()))?
        .into_temp_path();
    published.fetch(&published.program, Destination::File(&fresh))?;

    ensure!(
        checksum_of(&fresh)? == *expected,
        "The download doesn't match its checksum, so nothing was changed. \
         A build may be being published, try again in a minute"
    );

    std::fs::set_permissions(&fresh, std::fs::Permissions::from_mode(0o755))
        .context("Could not make the download executable")?;
    let version = version_of(&fresh)?;
    fresh
        .persist(program)
        .with_context(|| format!("Could not replace {}", program.display()))?;

    Ok(version)
}

fn discard_interrupted(directory: &Path) {
    for entry in std::fs::read_dir(directory).into_iter().flatten().flatten() {
        if entry.file_name().to_string_lossy().starts_with(DOWNLOADING) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

fn version_of(program: &Path) -> Result<String> {
    let output = Command::new(program)
        .arg("--version")
        .output()
        .context("The download doesn't run on this machine, so nothing was changed")?;
    let said = String::from_utf8_lossy(&output.stdout);

    match said.trim().split_once(' ') {
        Some((_, version)) if output.status.success() => Ok(version.to_owned()),
        _ => bail!("The download doesn't run on this machine, so nothing was changed"),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Checksum(String);

fn checksum_of(file: &Path) -> Result<Checksum> {
    let bytes =
        std::fs::read(file).with_context(|| format!("Could not read {}", file.display()))?;
    let mut hex = String::new();

    for byte in Sha256::digest(bytes) {
        write!(hex, "{byte:02x}")?;
    }

    Ok(Checksum(hex))
}

fn listed(sums: &str, file: &str) -> Option<Checksum> {
    sums.lines().find_map(|line| {
        let (sum, name) = line.split_once(char::is_whitespace)?;
        let named = name.trim_start().trim_start_matches('*') == file;
        let whole = sum.len() == 64 && sum.chars().all(|c| c.is_ascii_hexdigit());

        (named && whole).then(|| Checksum(sum.to_ascii_lowercase()))
    })
}

struct Published {
    channel: Channel,
    location: OsString,
    program: String,
}

enum Destination<'a> {
    Output,
    File(&'a Path),
}

impl Published {
    fn on(channel: Channel) -> Self {
        let mut location =
            std::env::var_os(RELEASES_VARIABLE).unwrap_or_else(|| OsString::from(RELEASES));
        location.push(match channel {
            Channel::Stable => "/latest/download/",
            Channel::Nightly => "/download/nightly/",
        });

        Self {
            channel,
            location,
            program: format!(
                "{APP_NAME}-{}-{}",
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        }
    }

    fn checksum(&self) -> Result<Checksum> {
        let sums = self.fetch(CHECKSUMS, Destination::Output)?;

        listed(&sums, &self.program).with_context(|| {
            format!(
                "The newest {} build has no {} to download",
                self.channel, self.program
            )
        })
    }

    fn fetch(&self, file: &str, destination: Destination) -> Result<String> {
        let mut url = self.location.clone();
        url.push(file);

        let mut curl = Command::new("curl");
        curl.args(["--fail", "--silent", "--show-error", "--location"])
            .args(["--proto-redir", "=https", "--connect-timeout", "15"])
            .args(["--speed-limit", "1", "--speed-time", "60"]);

        match destination {
            Destination::Output => {}
            Destination::File(path) => {
                curl.arg("--output").arg(path);
            }
        }

        let output = curl.arg(&url).output().context("Could not run curl")?;

        ensure!(
            output.status.success(),
            "Could not download the {} build from {}: {}",
            self.channel,
            url.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        );

        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_checkouts_build_is_only_replaced_when_a_channel_is_asked_for() {
        let checkout = Build::Checkout { commit: None };
        let nightly = Build::Nightly {
            commit: "337f5dd",
            date: "2026-12-23",
        };

        assert!(channel(checkout, None).is_err());
        assert_eq!(
            channel(checkout, Some(Channel::Stable)).ok(),
            Some(Channel::Stable)
        );
        assert_eq!(channel(nightly, None).ok(), Some(Channel::Nightly));
        assert_eq!(
            channel(nightly, Some(Channel::Stable)).ok(),
            Some(Channel::Stable)
        );
    }

    #[test]
    fn a_checksum_is_read_for_the_exact_file_only() {
        let (one, two) = ("a".repeat(64), "B".repeat(64));
        let sums =
            format!("{one}  linatui-linux-x86_64\n{two} *linatui-macos-aarch64\nshort  odd\n");

        assert_eq!(
            listed(&sums, "linatui-macos-aarch64"),
            Some(Checksum("b".repeat(64)))
        );
        assert_eq!(listed(&sums, "linatui-macos"), None);
        assert_eq!(listed(&sums, "odd"), None);
    }
}
