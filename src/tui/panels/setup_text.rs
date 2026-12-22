use std::cmp::Reverse;
use std::collections::HashMap;

use toml_edit::{Array, DocumentMut, Item, Key, RawString, Table, TableLike, Value};

use super::setup::{Panel, Setup, Tab};
use super::source::Source;

const PANELS: &str = "panel";
const TABS: &str = "tab";
const SHOW: &str = "show";

pub(super) fn write_over(setup: &Setup, text: &str) -> Result<String, String> {
    let ending = LineEnding::of(text);
    let mut document: DocumentMut = ending.normalise(text).parse().map_err(explain)?;
    let mut panels = List::read(document.get(PANELS));
    let margins = match panels.style {
        Style::Tables => Some(Margins::take(&mut panels.entries, &mut document)),
        Style::Inline(_) => None,
    };
    let mut old = Old::read(panels.entries, ending);

    let rewritten = setup
        .panels()
        .iter()
        .map(|panel| old.rewrite(panel, &panels.style))
        .collect::<Result<Vec<_>, _>>()?;
    let mut entries = old.arrange(rewritten);

    if let Some(margins) = margins {
        margins.put_back(&mut entries, &mut document);
    }

    put(document.as_table_mut(), PANELS, panels.style.list(entries));
    number_tables(&mut document);

    Ok(ending.restore(document.to_string()))
}

#[derive(Clone, Copy)]
enum LineEnding {
    Lf,
    CrLf,
}

impl LineEnding {
    fn of(text: &str) -> Self {
        match text.split_once('\n') {
            Some((line, _)) if line.ends_with('\r') => Self::CrLf,
            Some(_) | None => Self::Lf,
        }
    }

    fn normalise(self, text: &str) -> String {
        match self {
            Self::Lf => text.to_string(),
            Self::CrLf => text.replace("\r\n", "\n"),
        }
    }

    fn restore(self, text: String) -> String {
        match self {
            Self::Lf => text,
            Self::CrLf => text.replace('\n', "\r\n"),
        }
    }
}

struct Margins {
    header: Option<String>,
    footer: String,
}

impl Margins {
    fn take(entries: &mut [Entry], document: &mut DocumentMut) -> Self {
        let header = entries.first_mut().and_then(|first| {
            let split = split_at_last_blank(&first.lead);
            let (header, lead) = match split {
                Some((header, lead)) => (Some(header.to_string()), lead.to_string()),
                None => (None, format!("\n{}", first.lead)),
            };
            first.lead = lead;

            header
        });
        let mut footer = text_of(Some(document.trailing()));
        let mut rest = entries;

        while let Some((entry, after)) = rest.split_first_mut() {
            if entry.has_no_tabs() {
                match after.first_mut() {
                    Some(next) => {
                        let (tail, lead) =
                            split_at_last_blank(&next.lead).unwrap_or((&next.lead, ""));
                        entry.tail = tail.to_string();
                        next.lead = lead.to_string();
                    }
                    None => entry.tail = std::mem::take(&mut footer),
                }
            }

            rest = after;
        }

        Self { header, footer }
    }

    fn put_back(self, entries: &mut [Entry], document: &mut DocumentMut) {
        let mut above = String::new();

        for (index, entry) in entries.iter_mut().enumerate() {
            let lead = std::mem::take(&mut entry.lead);

            entry.lead = match &self.header {
                _ if index > 0 => on_its_own_line(above) + &lead,
                Some(header) if lead.split_inclusive('\n').next().is_some_and(is_blank) => {
                    format!("{header}{lead}")
                }
                Some(header) => format!("{header}\n{lead}"),
                None => lead.trim_start_matches('\n').to_string(),
            };
            above = std::mem::take(&mut entry.tail);
        }

        document.set_trailing(above + &self.footer);
    }
}

fn on_its_own_line(mut text: String) -> String {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }

    text
}

fn is_blank(line: &str) -> bool {
    line.ends_with('\n') && line.trim().is_empty()
}

fn split_at_last_blank(text: &str) -> Option<(&str, &str)> {
    let mut start = 0;
    let mut last_blank = None;

    for line in text.split_inclusive('\n') {
        if is_blank(line) {
            last_blank = Some(start);
        }

        start += line.len();
    }

    text.split_at_checked(last_blank?)
}

fn explain(error: impl std::fmt::Display) -> String {
    error.to_string()
}

struct Old {
    panels: Vec<OldPanel>,
    tabs: HashMap<Source, OldTab>,
    tab_style: Style,
    ending: LineEnding,
}

enum OldPanel {
    Empty(Box<Entry>),
    Kept(Box<KeptPanel>),
    Taken,
}

impl OldPanel {
    fn likeness(&self, panel: &Panel) -> Option<(Reverse<usize>, usize)> {
        let OldPanel::Kept(old) = self else {
            return None;
        };
        let mut shared = panel
            .iter()
            .enumerate()
            .filter(|(_, tab)| old.shows.contains(&tab.show))
            .map(|(at, _)| at);
        let first = shared.next()?;

        Some((Reverse(shared.count() + 1), first))
    }
}

struct KeptPanel {
    entry: Entry,
    shows: Vec<Source>,
    tab_style: Style,
}

struct OldTab {
    entry: Entry,
    is_inline: bool,
}

impl Old {
    fn read(entries: Vec<Entry>, ending: LineEnding) -> Self {
        let mut tabs = HashMap::new();
        let mut tab_style = None;

        let panels = entries
            .into_iter()
            .map(|entry| {
                if entry.has_no_tabs() {
                    return OldPanel::Empty(Box::new(entry));
                }

                let list = List::read(entry.item.get(TABS));
                let is_inline = list.style.is_inline();
                let mut shows = Vec::new();

                for tab in list.entries {
                    let show = tab.item.get(SHOW).and_then(Item::as_str);

                    if let Some(Ok(source)) = show.map(Source::parse) {
                        let old = OldTab {
                            entry: tab,
                            is_inline,
                        };
                        shows.push(source.clone());
                        tabs.insert(source, old);
                    }
                }

                tab_style.get_or_insert(match list.style {
                    Style::Inline(_) => Style::Inline(Spacing::default()),
                    Style::Tables => Style::Tables,
                });

                OldPanel::Kept(Box::new(KeptPanel {
                    entry,
                    shows,
                    tab_style: list.style,
                }))
            })
            .collect();

        Self {
            panels,
            tabs,
            tab_style: tab_style.unwrap_or(Style::Tables),
            ending,
        }
    }

    fn take_panel(&mut self, panel: &Panel) -> Option<KeptPanel> {
        let (_, closest) = self
            .panels
            .iter_mut()
            .filter_map(|old| Some((old.likeness(panel)?, old)))
            .min_by_key(|(likeness, _)| *likeness)?;

        match std::mem::replace(closest, OldPanel::Taken) {
            OldPanel::Kept(old) => Some(*old),
            OldPanel::Empty(_) | OldPanel::Taken => None,
        }
    }

    fn arrange(self, rewritten: Vec<Entry>) -> Vec<Entry> {
        let mut rewritten = rewritten.into_iter();
        let mut arranged = Vec::new();

        for old in self.panels {
            match old {
                OldPanel::Empty(entry) => arranged.push(*entry),
                OldPanel::Taken => arranged.extend(rewritten.next()),
                OldPanel::Kept(_) => {}
            }
        }

        arranged.extend(rewritten);

        arranged
    }

    fn rewrite(&mut self, panel: &Panel, style: &Style) -> Result<Entry, String> {
        let (mut entry, tab_style) = match self.take_panel(panel) {
            Some(old) => (old.entry, old.tab_style),
            None => (
                style.fresh(Table::new(), Comments::default()),
                self.tab_style.clone(),
            ),
        };
        let tab_style = match (style, tab_style) {
            (Style::Inline(_), Style::Tables) => Style::Inline(Spacing::default()),
            (_, kept) => kept,
        };

        let tabs = panel
            .iter()
            .map(|tab| {
                let wanted = canonical(tab, self.ending)?;

                Ok(match self.tabs.remove(&tab.show) {
                    Some(old) if old.is_inline == tab_style.is_inline() => {
                        updated(old.entry, &wanted)
                    }
                    Some(old) => tab_style.fresh(wanted, Comments::of(&old.entry)),
                    None => tab_style.fresh(wanted, Comments::default()),
                })
            })
            .collect::<Result<Vec<_>, String>>()?;

        if let Some(table) = entry.item.as_table_like_mut() {
            put(table, TABS, tab_style.list(tabs));
        }

        Ok(entry)
    }
}

fn canonical(tab: &Tab, ending: LineEnding) -> Result<Table, String> {
    let tab = Tab {
        name: tab.name.as_deref().map(|name| ending.normalise(name)),
        ..tab.clone()
    };

    toml_edit::ser::to_document(&tab)
        .map(DocumentMut::into_table)
        .map_err(explain)
}

fn updated(mut entry: Entry, wanted: &Table) -> Entry {
    let Some(table) = entry.item.as_table_like_mut() else {
        return entry;
    };
    let dropped: Vec<String> = table
        .iter()
        .map(|(key, _)| key.to_string())
        .filter(|key| !wanted.contains_key(key))
        .collect();
    let mut keys_changed = !dropped.is_empty();

    for key in dropped {
        table.remove(&key);
    }

    for (key, value) in wanted.iter().filter(|(key, _)| *key != SHOW) {
        match table.get_mut(key).and_then(Item::as_value_mut) {
            Some(old) if old.as_str().is_some() && old.as_str() == value.as_str() => {}
            Some(old) => {
                let decor = old.decor().clone();

                if let Some(value) = value.as_value() {
                    *old = value.clone();
                    *old.decor_mut() = decor;
                }
            }
            None => {
                table.insert(key, value.clone());
                keys_changed = true;
            }
        }
    }

    if let Some(inline) = entry.item.as_inline_table_mut() {
        if keys_changed && !inline.to_string().contains('\n') {
            inline.fmt();
        }
    }

    entry
}

fn put(table: &mut dyn TableLike, key: &str, item: Item) {
    match table.get_mut(key) {
        Some(slot) => *slot = item,
        None => {
            table.insert(key, item);
        }
    }
}

fn number_tables(document: &mut DocumentMut) {
    let mut positions = 0..;
    let panels = document
        .get_mut(PANELS)
        .and_then(Item::as_array_of_tables_mut);

    for panel in panels.into_iter().flat_map(|panels| panels.iter_mut()) {
        panel.set_position(positions.next());

        let tabs = panel.get_mut(TABS).and_then(Item::as_array_of_tables_mut);

        for tab in tabs.into_iter().flat_map(|tabs| tabs.iter_mut()) {
            tab.set_position(positions.next());
        }
    }
}

#[derive(Clone)]
struct Entry {
    lead: String,
    item: Item,
    tail: String,
}

struct List {
    style: Style,
    entries: Vec<Entry>,
}

#[derive(Clone)]
enum Style {
    Tables,
    Inline(Spacing),
}

#[derive(Clone, Default)]
struct Spacing {
    emptied: Array,
    opening: String,
    between: Option<String>,
    closing: String,
}

impl List {
    fn read(item: Option<&Item>) -> Self {
        match item {
            Some(Item::Value(Value::Array(array))) => Self::read_inline(array),
            Some(Item::ArrayOfTables(tables)) => Self {
                style: Style::Tables,
                entries: tables
                    .iter()
                    .map(|table| Entry {
                        lead: text_of(table.decor().prefix()),
                        item: Item::Table(table.clone()),
                        tail: String::new(),
                    })
                    .collect(),
            },
            Some(Item::Value(_) | Item::Table(_) | Item::None) | None => Self {
                style: Style::Tables,
                entries: Vec::new(),
            },
        }
    }

    fn read_inline(array: &Array) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        let mut gap = String::new();

        for value in array {
            let decor = value.decor();
            gap.push_str(&text_of(decor.prefix()));
            let lead = leave_tail(entries.last_mut(), std::mem::take(&mut gap));
            gap.push_str(&text_of(decor.suffix()));

            let mut value = value.clone();
            value.decor_mut().clear();
            entries.push(Entry {
                lead,
                item: Item::Value(value),
                tail: String::new(),
            });
        }

        gap.push_str(&text_of(Some(array.trailing())));
        let closing = leave_tail(entries.last_mut(), gap);
        let mut emptied = array.clone();
        emptied.clear();

        let spacing = Spacing {
            emptied,
            opening: entries.first().map_or(String::new(), |e| e.lead.clone()),
            between: entries.get(1).map(|entry| entry.lead.clone()),
            closing,
        };

        Self {
            style: Style::Inline(spacing),
            entries,
        }
    }
}

fn leave_tail(before: Option<&mut Entry>, gap: String) -> String {
    match (before, gap.split_once('\n')) {
        (Some(before), Some((tail, rest))) => {
            before.tail = tail.to_string();

            format!("\n{rest}")
        }
        (Some(_) | None, _) => gap,
    }
}

fn text_of(raw: Option<&RawString>) -> String {
    raw.and_then(RawString::as_str).unwrap_or("").to_string()
}

impl Entry {
    fn has_no_tabs(&self) -> bool {
        List::read(self.item.get(TABS)).entries.is_empty()
    }
}

#[derive(Default)]
struct Comments {
    above: Vec<String>,
    beside: Option<String>,
}

impl Comments {
    fn of(entry: &Entry) -> Self {
        let mut above = comments_in(&entry.lead);
        let mut beside = Vec::new();

        if let Some(table) = entry.item.as_table() {
            beside.extend(comments_in(&text_of(table.decor().suffix())));
        }

        if let Some(table) = entry.item.as_table_like() {
            for (key, item) in table.iter() {
                let decors = [
                    table.key(key).map(Key::leaf_decor),
                    item.as_value().map(Value::decor),
                ];

                for decor in decors.into_iter().flatten() {
                    above.extend(comments_in(&text_of(decor.prefix())));
                    beside.extend(comments_in(&text_of(decor.suffix())));
                }
            }
        }

        if let Some(table) = entry.item.as_inline_table() {
            beside.extend(comments_in(&text_of(Some(table.trailing()))));
        }

        beside.extend(comments_in(&entry.tail));

        let mut beside = beside.into_iter();
        let nearest = beside.next();
        above.extend(beside);

        Self {
            above,
            beside: nearest,
        }
    }
}

fn comments_in(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|line| line.split_once('#'))
        .map(|(_, comment)| format!("#{}", comment.trim_end()))
        .collect()
}

impl Style {
    fn is_inline(&self) -> bool {
        matches!(self, Style::Inline(_))
    }

    fn fresh(&self, mut table: Table, comments: Comments) -> Entry {
        let beside = comments
            .beside
            .map_or_else(String::new, |comment| format!(" {comment}"));

        match self {
            Style::Tables => {
                if let Some(show) = table.get_mut(SHOW).and_then(Item::as_value_mut) {
                    show.decor_mut().set_suffix(beside);
                }

                Entry {
                    lead: format!("\n{}", on_its_own_line(comments.above.join("\n"))),
                    item: Item::Table(table),
                    tail: String::new(),
                }
            }
            Style::Inline(spacing) => {
                let lead = match comments.above.as_slice() {
                    [] => String::new(),
                    above => {
                        let new_line = spacing.own_new_line();

                        format!("{new_line}{}{new_line}", above.join(&new_line))
                    }
                };

                Entry {
                    lead,
                    item: Item::Value(Value::InlineTable(table.into_inline_table())),
                    tail: beside,
                }
            }
        }
    }

    fn list(&self, entries: Vec<Entry>) -> Item {
        match self {
            Style::Tables => Item::ArrayOfTables(
                entries
                    .into_iter()
                    .filter_map(|entry| {
                        let mut table = entry.item.into_table().ok()?;
                        table.decor_mut().set_prefix(entry.lead);

                        Some(table)
                    })
                    .collect(),
            ),
            Style::Inline(spacing) => Item::Value(Value::Array(spacing.list(entries))),
        }
    }
}

impl Spacing {
    fn list(&self, entries: Vec<Entry>) -> Array {
        let new_line = self.new_line(&entries);
        let mut array = self.emptied.clone();
        let mut tail = String::new();

        for (index, entry) in entries.into_iter().enumerate() {
            let lead = match &new_line {
                _ if index == 0 && entry.lead == self.opening => entry.lead,
                Some(_) if entry.lead.contains('\n') => entry.lead,
                Some(new_line) => new_line.clone(),
                None if index == 0 => self.opening.clone(),
                None => self.between.clone().unwrap_or_else(|| " ".into()),
            };

            if let Ok(mut value) = entry.item.into_value() {
                value.decor_mut().set_prefix(tail + &lead);
                array.push_formatted(value);
            }

            tail = entry.tail;
        }

        if tail.contains('#') && !self.closing.contains('\n') {
            tail.push('\n');
        }

        array.set_trailing(tail + &self.closing);

        array
    }

    fn own_new_line(&self) -> String {
        [Some(&self.opening), self.between.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|lead| lead.rsplit_once('\n'))
            .map_or_else(|| "\n  ".to_string(), |(_, indent)| format!("\n{indent}"))
    }

    fn new_line(&self, entries: &[Entry]) -> Option<String> {
        let indented = entries
            .iter()
            .filter_map(|entry| entry.lead.rsplit_once('\n'))
            .map(|(_, indent)| format!("\n{indent}"))
            .next();
        let is_split =
            self.closing.contains('\n') || entries.iter().any(|entry| entry.tail.contains('#'));

        indented.or_else(|| is_split.then(|| self.own_new_line()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tui::panels::Position;

    type TestResult = Result<(), String>;

    const TABLES: &str = "# my panels
[[panel]]

# what I should be doing
[[panel.tab]]
show = \"assignee:me\" # mine
name = 'Mine'

[[panel.tab]]
show = \"inbox\"

# for later
[[panel]]
[[panel.tab]]
show   =   \"queue\"
# the end
";

    const INLINE: &str = "# my panels
[[panel]]
tab = [
    # what I should be doing
    { show = \"assignee:me\", name = 'Mine' }, # mine
    { show = \"inbox\" } # what others want
]

[[panel]] # for later
tab = [{show=\"queue\"}]
";

    const ALL_INLINE: &str = "panel = [
  # my panels
  { tab = [{ show = \"assignee:me\", name = 'Mine' }, { show = \"inbox\" }] }, # mine
  { tab = [{ show = \"queue\" }] }, # for later
]
";

    const MIXED: &str = "# about the file

# my panels
[[panel]]
tab = [
    # what I should be doing
    { show = \"assignee:me\", name = 'Mine' }, # mine
    { show = \"inbox\" }
]
[[panel]]
# what is next
[[panel.tab]] # up next
show = \"queue\" # the queue
# how it is sorted
sort = \"priority\"
# the end
";

    const WITH_EMPTY: &str = "# about the file

[[panel]]
# [[panel.tab]]
# show = \"team:ops\"

# my panels
[[panel]]
tab = [{ show = \"assignee:me\" }, { show = \"inbox\" }]

[[panel]]
tab = [
  # { show = \"team:eng\" },
]

# for later
[[panel]]
tab = [{ show = \"queue\" }]

[[panel]]
# [[panel.tab]]
# show = \"team:it\"
";

    type Change = fn(&mut Setup) -> Option<()>;

    const CHANGES: [(&str, Change); 10] = [
        ("nothing", |_| Some(())),
        ("rename", |setup| {
            *setup.look_mut(at(0, 1)).ok()?.name = Some("In \"box\"".into());
            Some(())
        }),
        ("unname", |setup| {
            *setup.look_mut(at(0, 0)).ok()?.name = None;
            Some(())
        }),
        ("remove", |setup| {
            *setup = setup.without(at(0, 0)).ok()?;
            Some(())
        }),
        ("remove a panel", |setup| {
            *setup = setup.without(at(1, 0)).ok()?;
            Some(())
        }),
        ("add a tab", |setup| {
            setup.add_tab(1, Tab::new(Source::Recent)).ok()
        }),
        ("add a panel", |setup| {
            setup.add_panel(Tab::new(Source::Recent)).ok()
        }),
        ("move across", |setup| {
            *setup = setup.with_tab_moved(at(0, 0), 1).ok()?;
            Some(())
        }),
        ("move back", |setup| {
            *setup = setup.with_tab_moved(at(1, 0), 0).ok()?;
            Some(())
        }),
        ("swap everything", |setup| {
            setup.swap_tabs(0, 0, 1).ok()?;
            setup.swap_panels(0, 1);
            Some(())
        }),
    ];

    const fn at(panel: usize, tab: usize) -> Position {
        Position { panel, tab }
    }

    fn after(text: &str, change: Change) -> Result<(Setup, String), String> {
        let mut setup = Setup::parse(text)?;
        change(&mut setup).ok_or("the change was refused")?;
        let written = setup.written_over(text)?;

        Ok((setup, written))
    }

    #[test]
    fn every_change_reads_back_the_same_in_every_layout() -> TestResult {
        for text in ["", TABLES, INLINE, ALL_INLINE, MIXED, WITH_EMPTY] {
            for (name, change) in CHANGES {
                let (setup, written) = after(text, change)?;

                assert_eq!(
                    Setup::parse(&written).as_ref(),
                    Ok(&setup),
                    "{name}:\n{written}"
                );
            }
        }

        Ok(())
    }

    #[test]
    fn saving_without_a_change_leaves_the_text_alone() -> TestResult {
        for text in [TABLES, INLINE, ALL_INLINE, MIXED, WITH_EMPTY] {
            assert_eq!(after(text, |_| Some(()))?.1, text);
        }

        Ok(())
    }

    #[test]
    fn comments_go_only_with_the_tab_or_panel_they_belong_to() -> TestResult {
        let comments = |text: &str| -> Vec<String> {
            let mut found: Vec<String> = text
                .lines()
                .filter_map(|line| line.split_once("# "))
                .map(|(_, comment)| comment.to_string())
                .collect();
            found.sort();

            found
        };
        let keeps = |text, change, gone: &[&str]| -> TestResult {
            let mut expected = comments(text);
            expected.retain(|comment| !gone.contains(&comment.as_str()));

            assert_eq!(comments(&after(text, change)?.1), expected);

            Ok(())
        };

        for text in [TABLES, INLINE, ALL_INLINE, MIXED, WITH_EMPTY] {
            for (name, change) in CHANGES {
                let gone: &[&str] = match name {
                    "remove" if text != ALL_INLINE => &["what I should be doing", "mine"],
                    "remove a panel" => &[
                        "for later",
                        "what is next",
                        "up next",
                        "the queue",
                        "how it is sorted",
                    ],
                    "move back" => &["for later"],
                    _ => &[],
                };

                keeps(text, change, gone)?;
            }
        }

        Ok(())
    }

    #[test]
    fn a_change_touches_only_its_own_tab() -> TestResult {
        let (_, renamed) = after(INLINE, |setup| {
            *setup.look_mut(at(0, 1)).ok()?.name = Some("In".into());
            Some(())
        })?;

        assert_eq!(
            renamed,
            INLINE.replace(
                "{ show = \"inbox\" }",
                "{ show = \"inbox\", name = \"In\" }"
            )
        );

        Ok(())
    }

    #[test]
    fn a_comment_moved_into_a_one_line_list_puts_it_on_its_own_lines() -> TestResult {
        let (_, moved) = after(INLINE, |setup| {
            *setup = setup.with_tab_moved(at(0, 0), 1).ok()?;
            Some(())
        })?;

        assert!(
            moved.ends_with(
                "tab = [{show=\"queue\"},
    # what I should be doing
    { show = \"assignee:me\", name = 'Mine' } # mine
]
"
            ),
            "{moved}"
        );

        Ok(())
    }

    #[test]
    fn a_tab_moved_into_the_other_layout_brings_its_comments() -> TestResult {
        let (_, into_tables) = after(MIXED, |setup| {
            *setup = setup.with_tab_moved(at(0, 0), 1).ok()?;
            Some(())
        })?;
        let (_, into_a_list) = after(MIXED, |setup| {
            *setup = setup.with_tab_moved(at(1, 0), 0).ok()?;
            Some(())
        })?;

        assert!(
            into_tables.contains(
                "
# what I should be doing
[[panel.tab]]
show = \"assignee:me\" # mine
name = \"Mine\"
"
            ),
            "{into_tables}"
        );
        assert!(
            into_a_list.contains(
                "
    { show = \"inbox\" },
    # what is next
    # how it is sorted
    # the queue
    { show = \"queue\", sort = \"priority\" } # up next
]
"
            ),
            "{into_a_list}"
        );

        Ok(())
    }

    #[test]
    fn a_panel_with_no_tabs_stays_where_it_was() -> TestResult {
        let (_, removed) = after(WITH_EMPTY, |setup| {
            *setup = setup.without(at(1, 0)).ok()?;
            Some(())
        })?;
        let (_, added) = after(WITH_EMPTY, |setup| {
            setup.add_panel(Tab::new(Source::Recent)).ok()
        })?;
        let queue = "
# for later
[[panel]]
tab = [{ show = \"queue\" }]
";

        assert_eq!(removed, WITH_EMPTY.replace(queue, ""));
        assert_eq!(
            added,
            format!("{WITH_EMPTY}\n[[panel]]\ntab = [{{ show = \"recent\" }}]\n")
        );

        Ok(())
    }

    #[test]
    fn a_file_with_only_commented_out_tabs_keeps_them() -> TestResult {
        for text in [
            "[[panel]]\ntab = [\n  # { show = \"team:ops\" },\n]\n",
            "[[panel]]\n# [[panel.tab]]\n# show = \"team:ops\"",
        ] {
            let (setup, written) = after(text, |setup| {
                setup.add_tab(0, Tab::new(Source::Recent)).ok()
            })?;

            assert!(written.starts_with(text), "{written}");
            assert_eq!(Setup::parse(&written), Ok(setup));
        }

        Ok(())
    }

    #[test]
    fn the_file_header_outlives_the_first_panel() -> TestResult {
        let text = "# about the file

# my panel
[[panel]]
tab = [{ show = \"inbox\" }]
[[panel]]
tab = [{ show = \"queue\" }]
";
        let (_, removed) = after(text, |setup| {
            *setup = setup.without(at(0, 0)).ok()?;
            Some(())
        })?;
        let (_, moved) = after(text, |setup| {
            setup.swap_panels(0, 1);
            Some(())
        })?;

        assert_eq!(
            removed,
            "# about the file\n\n[[panel]]\ntab = [{ show = \"queue\" }]\n"
        );
        assert_eq!(
            moved,
            "# about the file

[[panel]]
tab = [{ show = \"queue\" }]

# my panel
[[panel]]
tab = [{ show = \"inbox\" }]
"
        );

        Ok(())
    }

    #[test]
    fn a_panel_keeps_its_comment_when_another_panels_only_tab_joins_it() -> TestResult {
        let text = "# for A\n[[panel]]\ntab = [{ show = \"inbox\" }]\n\n# for B\n[[panel]]\ntab = [{ show = \"queue\" }]\n";
        let (_, written) = after(text, |setup| {
            *setup = setup.with_tab_moved(at(0, 0), 1).ok()?;
            Some(())
        })?;

        assert!(written.contains("# for B\n[[panel]]"), "{written}");
        assert!(!written.contains("# for A"), "{written}");

        Ok(())
    }

    #[test]
    fn a_blank_line_stays_between_panels_that_trade_places() -> TestResult {
        let (_, moved) = after(INLINE, |setup| {
            setup.swap_panels(0, 1);
            Some(())
        })?;

        assert!(moved.starts_with("[[panel]] # for later\n"), "{moved}");
        assert!(moved.contains("]\n\n# my panels\n[[panel]]\n"), "{moved}");

        Ok(())
    }

    #[test]
    fn line_endings_stay_as_they_were() -> TestResult {
        for text in [TABLES, INLINE, ALL_INLINE, MIXED, WITH_EMPTY] {
            for (name, change) in CHANGES {
                let (_, expected) = after(text, change)?;
                let (_, written) = after(&text.replace('\n', "\r\n"), change)?;

                assert_eq!(written, expected.replace('\n', "\r\n"), "{name}");
            }
        }

        let text =
            "[[panel]]\r\n[[panel.tab]]\r\nshow = \"inbox\"\r\nname = \"\"\"a\r\nb\"\"\"\r\n";
        let (setup, written) = after(text, |_| Some(()))?;
        assert_eq!(Setup::parse(&written), Ok(setup));

        Ok(())
    }
}
