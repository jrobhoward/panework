# panework

> **A personal research project, not production software.** It is free to use, and questions, comments and ideas are
> welcome as issues, but there is no support, and an answer is not certain. The APIs, the module contract and the file
> formats change without notice. There are no releases, and no plans to publish it on crates.io. The project may stop
> and be archived at any time. Use it at your own risk.

panework is a prototype of a modular shell for desktop programs, in the spirit of the NetBeans Platform. The shell
itself has no features. It gives modules a window with docked panels, menus, shortcuts, dialogs, options and saved
layouts. All else comes from the modules, which are separately compiled native libraries in Rust. There is no browser
in it.

The UI is built on [egui](https://github.com/emilk/egui), and modules are loaded through
[rustbridge](https://github.com/jrobhoward/rustbridge).

The question behind it: can modules that are built on their own share one window, without sharing a Rust ABI or an egui
version? They can, at a small cost for each frame. [`FINDINGS.md`](FINDINGS.md) has the results and measurements.

![A panework window with the nodes of a bulkhead cluster, a turning 3D scene and a live chart. The primary hands over to the standby, is then killed, and the other node takes over.](assets/panework_screencast.gif)

Panels of three modules in one window, in real time. The one on the left shows three nodes of bulkhead. First, alpha
hands over to beta after a question. Then beta is killed, and alpha takes over. The cubes are drawn by a module with its
own version of wgpu, and the values in the chart are made up. It was recorded on Linux, and a script moved the pointer.

## Together with bulkhead

[bulkhead](https://github.com/jrobhoward/bulkhead) is a clustered application server by the same author, and a personal
research project too. The two are expected to evolve together: bulkhead runs the apps, and panework is a place for the
programs that people use with them. What one needs often decides what the other gets next.

So far, modules show the nodes of a [cluster](docs/CLUSTER.md) and can switch its primary over, and the historian gets
[current values and alarms](docs/BULKHEAD.md) from an app that runs on bulkhead. The shell itself does not depend on it.
Some of this needs branches of bulkhead that are prototypes, and not merged yet.

## What it does

- **The UI is meant to be the same on every system.** The frame around the window belongs to the system. Inside it, egui
  draws everything, menus too, with fonts that come along, so that a panel looks and behaves the same on Linux, macOS
  and Windows. File dialogs are still those of the system, and shortcuts use Cmd instead of Ctrl on macOS. The systems
  were not compared side by side yet.
- **Modules are independent.** They are not built with the shell, and can use another egui or wgpu version. Only
  bytes and C types cross the boundary.
- **A manifest says what a module adds**: panels, commands, menus, shortcuts, pages with options or properties. The shell
  reads it without loading the module. That happens when something in it is first used.
- **Modules work together** through services with versions, a shared selection, drag and drop, and context menus. A
  module can also be only a service, without a panel.
- **A panic stays in its module.** Its panels show the error, and the others go on.
- **Modules can draw with the GPU** in a part of a panel, with wgpu.
- **The window stays as it was left.** Layouts can be saved under a name. Panels can float, or be put away into a strip.
- **Modules can be tested without the shell**, in a harness that clicks, types and reads what a panel shows.

## Status

| System | What was tried |
|---|---|
| Linux | Most of the development happens here, on one computer with KDE on Wayland. All tests pass. Some things were tried by hand, and more in sessions without a screen. Nobody has gone through the checklist in `docs/LINUX.md` yet |
| macOS | The first phases were tried by hand on one Mac with Apple Silicon, and the 3D scene. Most of what came later was not, such as the historian |
| Windows | It was built on one computer, the window opened, and the 3D scene was drawn. Some tests of the historian fail there, probably because they don't wait long enough |

Some limits matter more than others. [`docs/GAPS.md`](docs/GAPS.md) has the full list.

- **Modules are not sandboxed.** They are native code with all rights of the user, so only modules from a trusted source
  should be loaded. Signatures are checked only with `--trusted-key`.
- **Screen readers see nothing inside panels.**
- **Modules can't be unloaded or replaced** while the shell runs. That needs a restart.
- **A module that hangs freezes the shell**, since panels are drawn in the same process and on the same thread.
- The fonts cover only Latin, Greek and Cyrillic.

## Trying it

It needs Rust 1.99 or later, a C compiler, and the tool that makes bundles. On Linux,
[`docs/LINUX.md`](docs/LINUX.md) lists the packages. For Windows, there is [`docs/WINDOWS.md`](docs/WINDOWS.md).

```bash
cargo install --locked rustbridge-cli
cargo xtask run
```

That builds the modules, bundles them into `target/modules`, and opens the shell with them. Afterwards,
`target/release/pw-shell target/modules` opens it without building. Notes and the layout are kept in the usual place for
application data. `--state <directory>` names another one.

`View/Tags` lists the tags of a plant that does not exist, and a double click on one opens a chart. If the shell is
started with `--program programs/historian/program.json`, it has the name and the icon of a data historian.

## The modules

Except for `crashy`, they are examples. The historian also shows whether the shell is good enough for a real
application.

| Module | What it is |
|---|---|
| `notes`, `search` | Notes, and a search in them. They are built with different egui versions |
| `editor` | An editor for text files, with line numbers, colours for the syntax and, as an option, the keys of Vim |
| `scene` | A 3D scene, drawn with another wgpu version than that of the shell |
| `source` | The values of the historian: made up, from [Postgres](docs/POSTGRES.md) or from [bulkhead](docs/BULKHEAD.md). It has no panel |
| `tags`, `trend`, `table`, `alarms` | The panels of the historian: a tree of tags, charts, values as numbers and CSV, and alarms |
| `cluster`, `topology` | The state of a [cluster of bulkhead](docs/CLUSTER.md), and a switchover |
| `crashy` | Fails in all kinds of ways, for tests. It is off until it is turned on in `Tools/Modules…` |

## Writing a module

A module is a crate of its own with three files. This one counts clicks.

`modules/hello/Cargo.toml`:

```toml
[workspace]

[package]
name = "hello"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
panework = { path = "../../crates/panework" }
rustbridge = "3.2"
```

`modules/hello/module.json`:

```json
{
  "manifest_version": 1,
  "id": "example.hello",
  "version": "0.1.0",
  "abi": 2,
  "contributes": {
    "panels": [{ "id": "hello.main", "title": "Hello", "open": true }]
  }
}
```

`modules/hello/src/lib.rs`:

```rust
use panework::egui::{CentralPanel, Ui};
use panework::{Host, UiModule, export_module};

#[derive(Default)]
struct Hello {
    clicks: u32,
}

impl UiModule for Hello {
    fn ui(&mut self, _panel_id: &str, ui: &mut Ui, _host: &Host) {
        CentralPanel::default().show(ui, |ui| {
            if ui.button("Click").clicked() {
                self.clicks += 1;
            }
            ui.label(format!("{} clicks", self.clicks));
        });
    }
}

export_module!(Hello);
```

`cargo generate-lockfile` in the module's directory makes its lock file, which is needed once. Then `cargo xtask run`
takes it along. Most of the modules here share a workspace in `modules/`, so that egui is compiled only once. Without the
line `[workspace]`, and with its name in `members` in `modules/Cargo.toml`, this one can be in it too.

A module explains itself with Markdown files in its directory `docs/`. The manifest lists them, such as
`"docs": [{ "title": "Charts", "file": "charts.md" }]` under `contributes`. `Help/Documentation` shows them.

It can also show such a text in a panel, with `panework::markdown::show(ui, include_str!("../docs/charts.md"))`. This needs
the feature `markdown` of `panework`. `trend` does it for `Help/Charts`.

The rustdoc of `UiModule` and `Host` says what else a module can do (`cargo doc -p panework --open`). Section 5 of
[`PLAN.md`](PLAN.md) has the contract in full, and [`docs/TESTING.md`](docs/TESTING.md) is about tests.

## Where things are

| Place | What it has |
|---|---|
| `crates/panework` | The SDK. Modules depend on this crate only, apart from rustbridge |
| `crates/pw-shell` | The program |
| `crates/pw-host` | Finds and loads modules, connects them, and shows their panels |
| `crates/pw-markdown` | Draws texts in Markdown, for the shell and the SDK |
| `crates/pw-service` | Describes the services of modules with types. The SDK and the crates in `libs/` use it |
| `crates/pw-abi`, `pw-manifest`, `pw-rules` | The contract: types that cross the boundary, the format of `module.json`, and what modules may do |
| `modules/`, `libs/` | The modules, and what several of them share |
| [`PLAN.md`](PLAN.md) | The design, its reasons, and the phases of the work |
| [`FINDINGS.md`](FINDINGS.md) | What was learned and measured |
| [`docs/CONVENTIONS.md`](docs/CONVENTIONS.md) | How menus and everything else that users see should behave |
| [`docs/NETBEANS.md`](docs/NETBEANS.md) | A comparison with the NetBeans Platform |
| [`CHANGELOG.md`](CHANGELOG.md) | What changed |

`cargo xtask check` runs all checks. It also needs `cargo-deny`, and Rust 1.95 and 1.99. There is no CI.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or <http://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <http://opensource.org/licenses/MIT>)

at your option. Of the bundled fonts, Roboto is under the Apache License 2.0, and JetBrains Mono
under the [SIL Open Font License 1.1](crates/pw-fonts/assets/OFL.txt).

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
