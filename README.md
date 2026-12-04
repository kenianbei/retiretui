# RetireTui

[![Crate Badge]][Crate] [![Docs Badge]][Docs] [![CI Badge]][CI]
[![Deps Badge]][Deps] [![License Badge]][License]

A local-first retirement planner for the terminal and the browser.

You describe a household in one plain TOML file - people, accounts and what they
hold, contributions, income, expenses, and the milestones that start and stop
them - and RetireTui projects it year by year under U.S. federal and state
income tax. The same plan runs through many random or historical markets to show
how surely the money lasts, and searches for a better Roth conversion ladder,
Social Security claim ages or withdrawal order, and for the most you could
spend. A scenario is a small file stating only what differs from a base plan, so
alternatives compare side by side.

Everything runs locally; no plan leaves your machine. RetireTui is a model under
the assumptions you give it, not financial advice.

![The interactive planner opening an example plan: the overview, the year-by-year
ledger, a Monte Carlo run, and an account opened for editing][Demo]

## Requirements

- **Rust 1.97.1** or newer, to build.
- **A terminal.** Truecolor and the kitty keyboard protocol are used where the
  terminal offers them.

## Install

```sh
cargo install retiretui
```

Or download a prebuilt archive from the [releases page][Releases]. Each holds
the `retiretui` command and the `retiretui-desktop` window:

- Linux, x86_64 or aarch64, as a tarball:

  ```sh
  curl -LO https://github.com/kenianbei/retiretui/releases/latest/download/retiretui-x86_64-unknown-linux-gnu.tar.gz
  tar xzf retiretui-x86_64-unknown-linux-gnu.tar.gz
  ```

  The binaries are inside the `retiretui-x86_64-unknown-linux-gnu/` directory it
  unpacks to.

- Windows, x86_64, as `retiretui-x86_64-pc-windows-msvc.zip`: unzip it and open
  `retiretui-desktop.exe`. The executable is not signed, so the first run shows
  SmartScreen's warning; choose "More info", then "Run anyway".

- macOS, Apple silicon or Intel, as `retiretui-universal-apple-darwin.zip`:
  unzip it and open `RetireTui.app`. The app is not notarized, so the first open
  is refused; open System Settings, Privacy & Security, and choose "Open Anyway"
  beside the refusal, then open the app again.

## Usage

### Interactive planner

```sh
retiretui tui examples/
```

Opens a plan, a scenario, or a directory to pick one from. With no plan, a short
form builds a first one from the household's basics. The
[example
plans][Examples]
are invented households, from a first job to a retired couple, to try it on from
a clone of the repository.

### Settings

The planner keeps its settings in `config.toml`, in `~/.config/retiretui/` or
under `$XDG_CONFIG_HOME` where that is set. It writes the file itself when
`theme` or `motion` is run from the `:` command palette, and all of it can be
written by hand:

```toml
[tui]
motion = "reduced" # or "full", or "off"

[tui.theme]
name = "gruvbox" # a theme, or a family that follows a light or dark terminal
accent = "#fabd2f" # any role of a theme, painted over it

[tui.keys]
save = "ctrl-w" # a command as the palette lists it, and the keys it answers to
```

A theme of your own is a file in `themes/` beside `config.toml`, named by its
file name and chosen like any other. `retiretui theme list` names every theme
there is, and `retiretui theme dump` prints one to start from:

```sh
mkdir -p ~/.config/retiretui/themes
retiretui theme dump nord > ~/.config/retiretui/themes/mine.toml
```

The theme picker reads that directory again each time it opens, so a theme being
written is tried on without leaving the planner. The [changelog][Changelog] says
how a key is spelled and what a `[tui.keys]` entry may state.

### In a browser

The web app at <https://kenianbei.github.io/retiretui/>, published with each
release, is the planner for a phone or a desktop browser: the overview, the
year-by-year ledger, plans compared side by side, the searches, the market runs
and the tax tables, and every part of a plan edited in a form. It is tested in
Chromium, Firefox and WebKit, at desktop and phone sizes. After one visit every
page works offline, and the browser can install it as an app. Plans are kept in
the browser's own storage and never leave it unless downloaded; clearing the
browser's site data deletes them. To build and serve it yourself, with
[wasm-pack](https://wasm-bindgen.github.io/wasm-pack/) and Node 26 installed:

```sh
cd web
npm ci
npm run dev
```

The whole terminal planner also runs in a browser canvas, as an experiment, at
<https://kenianbei.github.io/retiretui/ratzilla/>: `upload` and `download`, from
the `:` command palette, bring a plan or a Social Security statement in and take
a plan back out. To build and serve it:

```sh
crates/retiretui_web/build.sh
python3 -m http.server -d crates/retiretui_web/dist
```

### Command line

| command           | what it does                                                          |
| ----------------- | --------------------------------------------------------------------- |
| `validate`        | Check a plan for schema and consistency errors                        |
| `project`         | Print the year-by-year ledger, as a table or JSON                     |
| `actions`         | List one year's to-dos: conversions, RMDs, and more                   |
| `compare`         | Compare plans or scenarios side by side                               |
| `optimize`        | Search conversions, claims, withdrawals, spending or a retirement age |
| `monte-carlo`     | Run the plan through many random markets                              |
| `historical`      | Run the plan from every historical start year                         |
| `import-earnings` | Record an ssa.gov earnings statement on a person                      |
| `estimate`        | Propose the plan's expenses from a bank's exports                     |
| `tui`             | Open the interactive planner                                          |
| `theme`           | List the planner's themes, or print one to copy                       |
| `mcp`             | Serve plans to AI agents over stdio                                   |

`retiretui <command> --help` lists each command's options. From a clone of the
repository:

```sh
retiretui project examples/starter.toml
retiretui compare examples/early-retiree.toml examples/early-retiree-no-ladder.toml
retiretui monte-carlo examples/market-mix.toml
```

### AI agents

`retiretui mcp` serves the same tools over the Model Context Protocol, sandboxed
to one directory of plans, with a schema reference for writing them. Register it
with an MCP client:

```json
{
  "mcpServers": {
    "retiretui": {
      "command": "retiretui",
      "args": ["mcp", "--dir", "/path/to/plans"]
    }
  }
}
```

## Status

Pre-1.0: the plan schema and the commands still change between minor versions,
and [CHANGELOG.md][Changelog] records what did. Tax law is embedded for 2026 and
2027; later years are extended by inflation, and `--tax-dir` adds parameter
files for others. [ARCHITECTURE.md][Architecture] describes how the system fits
together.

## Contributing

Changes arrive as pull requests. The checks CI runs are in [`ci.yml`][Checks];
run them locally before opening one.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE][Apache])
- MIT license ([LICENSE-MIT][MIT])

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall be
dual licensed as above, without any additional terms or conditions.

[Crate]: https://crates.io/crates/retiretui
[Crate Badge]:
  https://img.shields.io/crates/v/retiretui?logo=rust&style=flat-square&color=E05D44
[Docs]: https://docs.rs/retiretui_engine
[Docs Badge]:
  https://img.shields.io/docsrs/retiretui_engine?logo=rust&style=flat-square&label=engine%20docs
[CI]: https://github.com/kenianbei/retiretui/actions/workflows/ci.yml
[CI Badge]:
  https://img.shields.io/github/actions/workflow/status/kenianbei/retiretui/ci.yml?style=flat-square&logo=github
[Deps]: https://deps.rs/repo/github/kenianbei/retiretui
[Deps Badge]:
  https://deps.rs/repo/github/kenianbei/retiretui/status.svg?style=flat-square
[License]: #license
[License Badge]:
  https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue?style=flat-square
[Demo]:
  https://raw.githubusercontent.com/kenianbei/retiretui/HEAD/assets/demo.gif
[Releases]: https://github.com/kenianbei/retiretui/releases
[Examples]: https://github.com/kenianbei/retiretui/blob/HEAD/examples/README.md
[Changelog]: https://github.com/kenianbei/retiretui/blob/HEAD/CHANGELOG.md
[Architecture]: https://github.com/kenianbei/retiretui/blob/HEAD/ARCHITECTURE.md
[Checks]:
  https://github.com/kenianbei/retiretui/blob/HEAD/.github/workflows/ci.yml
[Apache]: https://github.com/kenianbei/retiretui/blob/HEAD/LICENSE-APACHE
[MIT]: https://github.com/kenianbei/retiretui/blob/HEAD/LICENSE-MIT
