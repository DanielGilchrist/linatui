use linatui::api::IssueFilter;
use linatui::tui::panels::Setup;
use linatui::tui::render::theme::Overrides;

type TestResult = Result<(), Box<dyn std::error::Error>>;

const README: &str = include_str!("../README.md");

fn example(language: &str) -> Option<&'static str> {
    let (_, after) = README.split_once(&format!("```{language}\n"))?;

    after.split_once("```").map(|(example, _)| example)
}

#[test]
fn the_example_panels_are_understood() -> TestResult {
    let setup = Setup::parse(example("toml").ok_or("an example")?)?;

    assert_eq!(setup.tabs().count(), 3);

    Ok(())
}

#[test]
fn the_example_colours_are_understood() -> TestResult {
    let overrides = Overrides::parse(example("json").ok_or("an example")?)?;

    assert!(overrides.accent.is_some());

    Ok(())
}

#[test]
fn every_colour_named_can_be_set() -> TestResult {
    let (_, after) = README
        .split_once("The names you can set are\n\n")
        .ok_or("the names")?;
    let (names, _) = after.split_once("\n\n").ok_or("an end to the names")?;
    let names: Vec<&str> = names.split('`').skip(1).step_by(2).collect();

    assert_eq!(names.len(), 21);
    for name in names {
        Overrides::parse(&format!("{{\"{name}\": \"cyan\"}}"))?;
    }

    Ok(())
}

#[test]
fn the_example_filter_is_understood() -> TestResult {
    let (_, after) = README
        .split_once("For example, `state:")
        .ok_or("a filter")?;
    let (filter, _) = after.split_once('`').ok_or("an end to the filter")?;

    IssueFilter::parse(&format!("state:{filter}"))?;

    Ok(())
}
