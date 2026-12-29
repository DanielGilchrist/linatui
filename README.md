# linatui
<img width="900" alt="Tickets, a queue and an inbox on the left, with the selected ticket open on the right" src="docs/images/list.png">

Read, triage and update [Linear](https://linear.app) tickets without leaving the terminal.

This is an unofficial client and isn't affiliated with Linear.

## Installation

You will need a Linear account and `curl`. [`gh`](https://cli.github.com/) is optional and shows details of linked GitHub pull requests. On Linux, copying links needs `xclip`.

Download the [latest release](https://github.com/DanielGilchrist/linatui/releases/latest) to somewhere on your `PATH`
```sh
mkdir -p ~/.local/bin
curl -fL https://github.com/DanielGilchrist/linatui/releases/latest/download/linatui-macos-aarch64 -o ~/.local/bin/linatui
chmod +x ~/.local/bin/linatui
```

Swap `linatui-macos-aarch64` for the build that matches your machine

| Machine | Build |
|---|---|
| macOS (Apple silicon) | `linatui-macos-aarch64` |
| Linux (x86_64) | `linatui-linux-x86_64` |
| Linux (ARM) | `linatui-linux-aarch64` |

### Updating
```sh
linatui update
```
`--nightly` switches to builds of the latest commit and `--stable` switches back.

### Building from source
Install Rust with [`rustup`](https://rustup.rs/), which picks up the right version by itself, then clone the repository and run
```sh
./install.sh
```
It installs to `~/.local/bin/linatui`. To update, run `git pull` and the same command again. `linatui update` only replaces a source build if you pass `--stable` or `--nightly`.

### Uninstalling
Delete `~/.local/bin/linatui` and [what it remembers](#where-things-live).

## Usage
Run `linatui`. The first time, it asks you to sign in with the browser, paste an [API key](https://linear.app/docs/api-and-webhooks) or name an environment variable that holds one. If `LINEAR_API_KEY` is set, it uses that.

| Key | |
|---|---|
| `j` `k` | Move |
| `enter` | Read the ticket |
| `m` | Its conversation, sub-issues and pull requests |
| `esc` | Go back |
| `space` | Add to your queue, or take it off |
| `e` | Edit status, assignee, priority or labels |
| `c` | Comment |
| `a` | Go to the next new thing |
| `go` | Open any ticket, view or filter |
| `gs` | Search every ticket |
| `w` | Switch or add workspaces |
| `?` | Every other key |

Read the conversation with `m`, then reply with `r` or react with `+`

<img width="900" alt="A ticket's conversation, with its linked pull request above" src="docs/images/conversation.png">

Press `enter` on a sub-issue, parent or mentioned ticket to open it over the one you were reading. `esc` takes you back

<img width="900" alt="A sub-issue open in a window over its parent, with the tickets alongside it listed" src="docs/images/sub-issue.png">

Change a ticket from any list with `e`

<img width="900" alt="Choosing a new status for a ticket" src="docs/images/status.png">

Jump to anything with `go`: a ticket, a saved view, a team, a pasted Linear link or a [filter](#filters)

<img width="900" alt="The open picker, listing views, filters and teams" src="docs/images/open.png">

## Configuration

### Tabs and panels
Press `T` to add, rename, move and remove the tabs and panels on the left

<img width="900" alt="The menu for setting up tabs and panels" src="docs/images/setup.png">

They're saved for each workspace in a file you can edit with `e` from that menu. For example
```toml
[[panel]]
[[panel.tab]]
show = "assignee:me"

[[panel.tab]]
show = "team:donuts type:started,unstarted -label:blocked"
name = "Donuts"
group = "priority"
sort = "updated"

[[panel]]
[[panel.tab]]
show = "inbox"
```

| | |
|---|---|
| `show` | `inbox`, `queue`, `recent`, a ticket like `ENG-12` for its sub-issues, a link to a view, or a [filter](#filters) |
| `name` | What to call the tab |
| `group` | `status`, `priority`, `assignee`, `parent` or `none` |
| `sort` | `manual`, `priority`, `title` or `updated` |

### Filters
A filter is one or more of these, separated by spaces. Tickets have to match all of them

| | |
|---|---|
| `assignee:` | `me`, `none` or a name |
| `team:` `state:` `label:` | A name |
| `type:` | `triage`, `backlog`, `unstarted`, `started`, `completed` or `canceled` |
| `priority:` | `urgent`, `high`, `medium`, `low` or `none` |
| `cycle:` | `current`, `next`, `previous`, `none` or a number |
| `under:` | A ticket like `ENG-12`, for everything beneath it |

Separate values with commas to match any of them, write spaces as `_`, and put `-` in front to leave tickets out. For example, `state:in_review -assignee:me`. `under:` can't be left out.

### Colours
Colours follow your terminal's. To change some, point `LINATUI_THEME` at a JSON file
```json
{
  "accent": "#f7a182",
  "error": "lightred",
  "selection_bg": "#3a4449"
}
```
Each is `#rrggbb`, `default` or one of your terminal's colours, like `cyan` or `lightcyan`. The names you can set are

- `accent`, `dim`, `error`, `done`, `link`, `code`, `selection_bg`
- `person`, `workspace`, `heading`, `marker`, `group_header`, `menu_header`
- `priority_urgent`, `priority_high`, `priority_medium`, `priority_low`
- `state_triage`, `state_started`, `state_completed`, `state_cancelled`

Setting `NO_COLOR` turns colour off.

### Where things live
Logins, tabs, your queue and recently viewed tickets are stored in

| | |
|---|---|
| macOS | `~/Library/Application Support/linatui` |
| Linux | `~/.local/state/linatui`, or under `XDG_STATE_HOME` if you set it |

Logins are kept in `accounts.json`, unencrypted and readable only by you. To keep an API key out of it, use an environment variable.

## Development
```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```
To see a screen without a Linear account, draw one from made-up tickets
```sh
cargo run -- render --fixture fixtures/dans-donuts.json --keys "j enter m"
```

### Screenshots
When the TUI changes, redraw the screenshots in this README with
```sh
docs/images/shoot.py
```
It needs Python, Chrome and the JetBrains Mono font, and uses the same made-up tickets.

### Releasing
1. Change `version` in `Cargo.toml`, run `cargo check` so `Cargo.lock` follows, and commit both to `main`
2. Run `./release.sh`, which needs `gh` and `jq`

Once CI has passed, it runs the tests and builds your machine's binary, then pushes the tag `v<version>`. GitHub builds the other platforms and publishes. Pushing the tag yourself builds them all on GitHub. `main` is also published as a nightly each day it has changed.

## Contributing

1. Clone repo
2. Implement your idea / fix bug
3. Make a pull request

For significant features, please first make an issue with a proposal.
