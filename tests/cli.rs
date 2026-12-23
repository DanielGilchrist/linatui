use std::process::Command;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn headless_render_shows_the_ticket_beside_its_conversation() -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_linatui"))
        .args([
            "render",
            "--show",
            "view/kitchen-bugs-0b1c2d3e4f5a",
            "--fixture",
            "fixtures/dans-donuts.json",
            "--width",
            "160",
            "--height",
            "40",
        ])
        .output()?;

    assert!(
        output.status.success(),
        "render exited with failure: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(
        stdout.contains("Suspect"),
        "detail render should include the markdown description body, got:\n{stdout}"
    );
    assert!(
        stdout.contains("Confirmed the flue damper"),
        "detail render should include a markdown comment body, got:\n{stdout}"
    );
    assert!(
        stdout.contains("🚀"),
        "detail render should include the issue's reaction chips, got:\n{stdout}"
    );

    Ok(())
}

#[test]
fn headless_render_presses_the_keys_it_is_given() -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_linatui"))
        .args([
            "render",
            "--fixture",
            "fixtures/dans-donuts.json",
            "--keys",
            "3 enter m",
            "--width",
            "78",
            "--height",
            "24",
        ])
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success());
    assert!(stdout.contains("esc back to Inbox"), "got:\n{stdout}");

    Ok(())
}

#[test]
fn headless_render_keeps_colours_when_asked_for_ansi() -> TestResult {
    let render = |format: &str| {
        Command::new(env!("CARGO_BIN_EXE_linatui"))
            .args(["render", "--fixture", "fixtures/dans-donuts.json"])
            .args(["--format", format])
            .env_remove("NO_COLOR")
            .output()
    };
    let text = String::from_utf8(render("text")?.stdout)?;
    let ansi = String::from_utf8(render("ansi")?.stdout)?;

    assert!(!text.contains('\u{1b}'));
    assert!(ansi.contains("\u{1b}["));

    Ok(())
}
