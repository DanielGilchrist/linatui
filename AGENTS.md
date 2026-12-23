# linatui

A ratatui client for Linear.

Type-driven design comes first: every invariant the code relies on lives in a type, so the wrong call doesn't compile. Then responsiveness: drawing and key handling never wait on the network. Then staying generic: nothing about one team's workflow is built in.

## Definition of done

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- A bug fix ships with a regression test that was seen to fail without the fix.
- A snapshot change is read before it is accepted.
- A change to what the README shows or says updates it, and its screenshots, in the same change.
- A key change goes in the bindings, never in a hand-written hint.

## Tools

```sh
cargo run -- render --fixture fixtures/dans-donuts.json --keys "3 enter m"   # one screen as text, no network, --format ansi keeps the colours
docs/images/shoot.py                       # redraw the README's screenshots, needs Chrome
```

Checks against real Linear are read-only, with `HOME` pointing at a scratch directory. Never use the real state directory, print a credential, or put real workspace data in the repo.

Rows can look right in ratatui's `TestBackend` and still break in a terminal. Check a change to `run/screen.rs` in a real one, including Neovim's `:terminal`, which loses a column when half a wide character is overwritten.

## Architecture

```
keys, messages ──▶ update(&mut App) ──▶ Commands ──▶ run (network, disk, clipboard, editor)
                        │                                   │
                        ▼                                   └──▶ Message, back to update
                 render(&mut App)
```

- `src/api/model`: domain types. No GraphQL (except the id conversion in `id.rs`), no ratatui.
- `src/api/queries`, `src/api/client`: cynic fragments and the live client. GraphQL shapes stop at `client/map.rs`.
- `src/api/fixture`: the offline client behind the same traits. A new API method gets a fixture implementation.
- `src/build.rs`, `src/update.rs`: which build this is, and `linatui update`. They belong to the binary, not the library.
- `src/github.rs`: asks the `gh` command about linked pull requests.
- `src/tui/update`, `*/update.rs`: handle keys and messages, and return `Commands`.
- `src/tui/run`: carries commands out. `run/session.rs` owns logins and switching workspace, `run/screen.rs` writes to the terminal and keeps rows aligned around emoji.
- `src/tui/render`: draws.
- `src/tui/action`: `bindings.rs` holds the browsing keys and `guide.rs` says what each key does here, which the footer, help and key handling all read. An overlay's keys sit beside its feature (`*/keys.rs`, `panels/setup_menu.rs`).
- `src/store.rs`, `src/store/`: files on disk. `store/watched.rs` guards files another running copy or the user can change. Bump a file's version constant when its shape changes (`MEMORY_VERSION` is in `panels/memory.rs`).

### Invariants

- Moving to another panel or tab leaves the reading pane first. The `Panels` methods that move take a `LeftMain`, which only `App::leave_main` makes. Go through `App::visit`.
- A key that is listed does something, and one that can't act says why. `guide::Answer` holds which.
- Logins, setup and memory that couldn't be read are never overwritten. Broken logins or memory are set aside first, and a broken setup file is left for the user to fix.
- Removing a workspace deletes its login everywhere, only adding it again brings it back, and an open workspace is never closed by a save.

## Principles

Every bug gets one question first: what representation makes this unrepresentable? "Call the right accessor" and "add a guard" are rejected when a type change makes the wrong call impossible. A guard needs a stated reason a type change isn't practical.

### Make illegal states unrepresentable

If a field only means something in some states, or two fields can contradict, use an enum with the data inside its variant. No sentinels, and no `unwrap_or_default()` that turns a missing value into a plausible one.

```rust
// Bad: reading with no ticket, or a ticket kept after leaving, both compile
struct Ui { focused: bool, issue: Option<IssueSummary>, face: Face }

// Good
enum Attention {
    List,
    Reading { issue: Box<IssueSummary>, face: Face },
}
```

A collection that must not be empty is a `NonEmpty` (`src/non_empty.rs`).

### Parse, don't validate

Turn raw input into a typed value once, at the boundary: typed filters, `panels.toml`, API replies, files on disk. Past it nothing re-checks the value or matches on its text.

```rust
pub enum IssueFilter {
    Ids(NonEmpty<IssueId>),
    Terms(NonEmpty<FilterTerm>),
}
```

### Proofs, not booleans

A check that returns `bool` throws away what it checked. Return a value the next step requires, as `LeftMain` does. Treat a `bool` field, or an `is_some()` that decides something, as a suspect. Two bools that only make sense together are one enum.

### No primitives where a type belongs

A `bool`, number or `String` that stands for a concept gets a type: `IssueId`, `Generation`, `Timestamp`, `Direction`.

### Record what happened, don't infer it

If two events leave the same trace, store which one happened. A login missing from the accounts file could have been removed, or the file could have been replaced. Guessing from its absence lost logins, so the file carries an id, and an add is saved as an add.

```rust
pub enum Standing { Added, FirstRun, Stored }
```

### One fact, one place

If two fields can disagree about the same fact, one is a bug waiting. Anything that follows from other state is a function, such as `App::listing`. Search before adding a helper.

### Effects are described, not performed

`update` and `render` do no network, disk or process work. A handler returns a command, `run` carries it out, and the answer comes back as a `Message`. Every request settles: success, failure and a stale reply each land somewhere.

### Correlate replies with what asked

A reply can arrive after the user has moved on, so it carries what it was for and is checked before it is written.

```rust
fn is_stale(lane: Lane, generation: Generation) -> bool {
    match lane {
        Lane::Workspace(sent) => sent != generation,
        Lane::Host => false,
    }
}
```

### Exhaustive dispatch

A match that picks behaviour lists every variant, so a new one breaks the build there. `_ =>` is only for a projection whose fallback is right for every future variant, and for foreign enums such as `KeyCode`.

### Drawing decides nothing

What a frame shows follows from `App`, so a test can reproduce it: no clock, environment or disk. Drawing may record what it measured in `Ui::drawn`, and nothing else.

### One clock

`App::now` is set by the tick. Nothing in `update` or `render` reads the time itself, so tests can drive it.

### Nothing fails silently

An error reaches `Status`, a `CacheStatus::Failed` or the problems log, and says what happened without quoting a credential. The feed and recently viewed caches are the exception, since losing one costs a reload.

### Lints are met, not silenced

No `#[allow]` or `#[expect]`, except for raw colours in `render/theme.rs` and in tests that check them. `pub` only where another module or a test needs it.

## Interface

- `j`/`k` stay in the current panel, `enter` opens the ticket and `m` the conversation from every list, and `esc` goes back to exactly where the user was. The one exception: a sub-issue opened from its neighbour replaces it, so `esc` goes to their parent. A key means the same thing everywhere.
- Colours come from `render::theme`, and `clippy.toml` denies raw ones elsewhere. Colour never carries a state alone: everything reads in monochrome.
- Our own symbols are ones every terminal draws one column wide. Reactions are the only emoji the app adds itself.
- Messages say what happened or what a key does, in the fewest words.

## Comments

Code that needs a comment to say what it does gets renamed or restructured. A comment is only for a reason the code can't show, such as an outside constraint.

## Testing

- `tests/navigation.rs` presses keys and checks where the user ends up, `tests/update.rs` applies messages, `tests/render.rs` holds snapshots, and `tests/keymap.rs` checks bindings. Shared setup is in `tests/support/`.
- `themed.rs` and `monochrome.rs` are separate because the theme is set once per process.
- A test name is a sentence saying what holds: `an_unread_message_comes_before_a_newer_read_one`.
- Don't sleep to wait on async work. Drive time through the tick and apply the message the work would send.
- Tests use temp directories, the fixture and made-up credentials.

## Commits

One concise title line, with no body and no attribution.
