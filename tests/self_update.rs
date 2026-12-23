use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROGRAM: &str = env!("CARGO_BIN_EXE_linatui");
const RELEASE: &str = "#!/bin/sh\necho linatui 0.9.0\n";
const STABLE: &str = "latest/download";

type TestResult = Result<(), Box<dyn std::error::Error>>;

struct Machine {
    home: tempfile::TempDir,
}

struct Reply {
    succeeded: bool,
    said: String,
}

impl Machine {
    fn new() -> std::io::Result<Self> {
        let machine = Self {
            home: tempfile::tempdir()?,
        };
        std::fs::create_dir(machine.bin())?;
        std::fs::copy(PROGRAM, machine.installed())?;

        Ok(machine)
    }

    fn bin(&self) -> PathBuf {
        self.home.path().join("bin")
    }

    fn installed(&self) -> PathBuf {
        self.bin().join("linatui")
    }

    fn publish(&self, at: &str, program: &[u8], described: &[u8]) -> TestResult {
        let directory = self.home.path().join("releases").join(at);
        std::fs::create_dir_all(&directory)?;

        let name = format!(
            "linatui-{}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        std::fs::write(directory.join(&name), described)?;

        let summed = Command::new("sh")
            .args([
                "-c",
                "if command -v sha256sum >/dev/null; then sha256sum \"$1\"; else shasum -a 256 \"$1\"; fi > SHA256SUMS",
                "sh",
                &name,
            ])
            .current_dir(&directory)
            .status()?;
        assert!(summed.success());

        std::fs::write(directory.join(&name), program)?;

        Ok(())
    }

    fn run(&self, program: &Path, args: &[&str]) -> std::io::Result<Reply> {
        let releases = self.home.path().join("releases");
        let output = Command::new(program)
            .args(args)
            .env("HOME", self.home.path())
            .env("LINATUI_RELEASES", format!("file://{}", releases.display()))
            .output()?;
        let said = [output.stdout, output.stderr].concat();

        Ok(Reply {
            succeeded: output.status.success(),
            said: String::from_utf8_lossy(&said).into_owned(),
        })
    }

    fn update(&self, args: &[&str]) -> std::io::Result<Reply> {
        self.run(&self.installed(), &[&["update"], args].concat())
    }

    fn assert_untouched(&self) -> TestResult {
        assert!(std::fs::read(self.installed())? == std::fs::read(PROGRAM)?);
        assert_eq!(std::fs::read_dir(self.bin())?.count(), 1);

        Ok(())
    }
}

#[test]
fn a_channel_replaces_the_program_with_its_newest_build() -> TestResult {
    for (flag, at) in [("--stable", STABLE), ("--nightly", "download/nightly")] {
        let machine = Machine::new()?;
        machine.publish(at, RELEASE.as_bytes(), RELEASE.as_bytes())?;

        let reply = machine.update(&[flag])?;

        assert!(reply.succeeded, "{}", reply.said);
        assert!(
            reply.said.contains("Installed 0.9.0, was dev"),
            "{}",
            reply.said
        );
        assert_eq!(std::fs::read_to_string(machine.installed())?, RELEASE);
        let mode = std::fs::metadata(machine.installed())?.permissions().mode();
        assert_eq!(mode & 0o777, 0o755);
        assert_eq!(std::fs::read_dir(machine.bin())?.count(), 1);
    }

    Ok(())
}

#[test]
fn the_newest_build_is_left_as_it_is() -> TestResult {
    let machine = Machine::new()?;
    let this = std::fs::read(PROGRAM)?;
    machine.publish(STABLE, &this, &this)?;

    let reply = machine.update(&["--stable"])?;

    assert!(reply.succeeded, "{}", reply.said);
    assert!(
        reply.said.contains("Already the newest stable build"),
        "{}",
        reply.said
    );
    machine.assert_untouched()
}

#[test]
fn a_checkouts_build_is_not_replaced_unless_a_channel_is_given() -> TestResult {
    let machine = Machine::new()?;
    machine.publish(STABLE, RELEASE.as_bytes(), RELEASE.as_bytes())?;

    let reply = machine.update(&[])?;

    assert!(!reply.succeeded);
    assert!(reply.said.contains("./install.sh"), "{}", reply.said);
    machine.assert_untouched()
}

#[test]
fn a_program_in_a_build_directory_is_not_replaced() -> TestResult {
    let machine = Machine::new()?;
    machine.publish(STABLE, RELEASE.as_bytes(), RELEASE.as_bytes())?;
    let target = machine.home.path().join("target");
    let built = target.join("debug/linatui");
    std::fs::create_dir_all(target.join("debug"))?;
    std::fs::write(target.join("CACHEDIR.TAG"), "")?;
    std::fs::copy(PROGRAM, &built)?;

    let reply = machine.run(&built, &["update", "--stable"])?;

    assert!(!reply.succeeded);
    assert!(
        reply.said.contains("is in a build directory"),
        "{}",
        reply.said
    );

    Ok(())
}

#[test]
fn a_download_that_is_wrong_changes_nothing() -> TestResult {
    let broken = b"#!/bin/sh\nexit 1\n";

    for (program, described, why) in [
        (&b"cut sho"[..], RELEASE.as_bytes(), "match its checksum"),
        (broken, broken, "doesn't run on this machine"),
    ] {
        let machine = Machine::new()?;
        machine.publish(STABLE, program, described)?;

        let reply = machine.update(&["--stable"])?;

        assert!(!reply.succeeded);
        assert!(reply.said.contains(why), "{}", reply.said);
        machine.assert_untouched()?;
    }

    Ok(())
}

#[test]
fn a_channel_with_nothing_published_says_so() -> TestResult {
    let machine = Machine::new()?;

    let reply = machine.update(&["--nightly"])?;

    assert!(!reply.succeeded);
    assert!(
        reply.said.contains("Could not download the nightly build"),
        "{}",
        reply.said
    );
    machine.assert_untouched()
}

#[test]
fn updating_through_a_link_replaces_what_it_points_at() -> TestResult {
    let machine = Machine::new()?;
    machine.publish(STABLE, RELEASE.as_bytes(), RELEASE.as_bytes())?;
    let link = machine.home.path().join("linked");
    std::os::unix::fs::symlink(machine.installed(), &link)?;

    let reply = machine.run(&link, &["update", "--stable"])?;

    assert!(reply.succeeded, "{}", reply.said);
    assert!(link.is_symlink());
    assert_eq!(std::fs::read_to_string(machine.installed())?, RELEASE);

    Ok(())
}

#[test]
fn what_an_interrupted_update_left_is_cleared_by_the_next() -> TestResult {
    let machine = Machine::new()?;
    machine.publish(STABLE, RELEASE.as_bytes(), RELEASE.as_bytes())?;
    let left = machine.bin().join(".linatui-update.abc123");
    std::fs::write(&left, "half")?;

    let reply = machine.update(&["--stable"])?;

    assert!(reply.succeeded, "{}", reply.said);
    assert!(!left.exists());

    Ok(())
}
