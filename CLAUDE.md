# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

## What this is

panework is a prototype of a modular desktop shell, in the spirit of the NetBeans Platform. The shell
gains its features from separately compiled native modules, loaded through the `rustbridge` crate, with
a UI built on egui. Targets: macOS, Linux (X11 and Wayland) and Windows.

**Names:** the crate `panework` is the SDK, the only one that modules use. The others have the prefix
`pw-`, such as `pw-shell` for the program, and the IDs of modules start with `pw.`. Until 2027-01-01,
the project was called modshell.

**Read `PLAN.md` first.** It holds the goal, architecture, module contract, risks, phases and open
questions. This file holds the rules for working on it.

**Current state:** phases 1 to 4 passed on macOS. Phase 5 is done except for what needs a person or another system:
Japanese input, several monitors, and trying it on Linux and Windows. On Linux, the tests pass and the window opens on
one computer, but nobody has gone through `docs/LINUX.md` yet. On Windows, the window opens on one computer. Some
tests failed there and were changed since, but not run there again. Nobody has gone through `docs/WINDOWS.md` yet.
`FINDINGS.md` has the results and what to do next.
Phase 6 passed on macOS. The tasks of phase 7 (drag and drop) are done; dropping files was not tried in the window
yet. Phase 8 (GPU canvas) has been started: modules can draw with wgpu on macOS (Metal), Linux (Vulkan) and Windows
(Direct3D 12). The project owner saw `scene` draw in a window on all three. The other tasks of the phase are open.
From phase 10 on, a data historian drives the roadmap. Phase 10 (several panels of one kind) passed on Linux. The
tasks of phase 11 are done: services can answer later, and the shell shows dialogs, progress and notifications for
modules. Nobody has gone through its gate yet. The tasks of phase 12 are done too: shortcuts, standard commands such
as Save and Undo, a search for commands, and menus from the keyboard. Nobody has gone through its gate yet. Phase 13
passed on Linux: the modules `source`, `tags`, `trend` and `table` are a historian with calculated values. Phase 14
passed on Linux: options with pages of modules, light and dark, and a file with the name and icon of the program. The
tasks of phase 15 (historian on Postgres) are done, and its gate was measured on Linux without a window. The project
owner used it in a window with phase 17, but whether the server was stopped meanwhile was not recorded. Phase 16 (a
test harness for modules) passed on Linux. `docs/TESTING.md` says which kind of test is for what. Phase 17 (current
values and alarms from bulkhead) passed on Linux. The app that writes values to Postgres is in the bulkhead
repository, in the branch `feature/scada-recorder`. The tasks of phase 18 (a client for a cluster of bulkhead) are
done, with the modules `cluster` and `topology`, and its gate passed on Linux without a window. Nobody has tried it in
a window yet. `cluster` gets its client crate from the branch `feature/admin-client` of the bulkhead repository on
GitHub. The tasks of phase 19 (the window and its panels as the operator left them, and context menus) are done: the
window keeps its size, panels can be minimized into a strip, layouts can be saved under a name, and a right click
opens a menu with the commands of all modules. Nobody has gone through its gate at a desk yet. Phase 20 (properties of
what is selected, and alarms that are told without their panel) passed on Linux without a screen. Nobody has tried it
at a desk yet. The tasks of phase 21 (what every program has) are done: Close, Exit, Cut, Copy and Paste in the menus,
`File/New`, `Help/Documentation` with F1, and `Tools/Modules…`, which turns modules off and on. It was tried on Linux
without a screen, and nobody has gone through its gate at a desk yet. The SDK was cleaned up after that: modules call
and provide services with types, and only the SDK sees their bytes. The gate passed on Linux. The module contract then
got version 2 (`abi` 2), which can grow without breaking modules. Bundles from before have to be built again. The gate
passed on Linux without a screen. Touch works there, but nobody has tried a real touch screen. The tasks of phase 23 (a
text editor, the module `editor`) are done, with the keys of Vim as an option and colours for the syntax. With it came
`File/Open…`, `File/Save as…`, panels that take keys of the shell, and modules that close their own tabs. It was tried on
Linux without a screen. Its gate needs the project owner. What comes next is in `PLAN.md`, under "Order of work".
`docs/CONVENTIONS.md` has the rules for menus and everything else that users see. Links of modules open in the browser
of the system, and the SDK can show Markdown in panels, as `Help/Charts` does. Both were not tried on macOS and
Windows yet. The branch `web-window` has a prototype with `wry` that the user decided against. It is not to be merged.
`docs/NETBEANS.md` has the research behind it. There is no CI, and none is planned: `cargo xtask check` is the only
gate. Update this section and the commands below as that changes.

## Working through the plan

- Do one phase at a time, and stop at its gate. Report what passed, what failed and what was not
  tested. Do not start the next phase until the user agrees.
- `PLAN.md` section 11 lists open questions with defaults. Questions 1 (who writes modules)
  and 4 (GPU content) are decided.
- Tick off tasks in `PLAN.md` as they are done. If the design changes, change the plan too.
- Never report a platform as working because it compiles. Say which systems were run, and by whom.
  Looking at a window, IME and multi-monitor checks need the user.

## The spike

`spike/` proves the core design without a window: a host on egui 0.38 loads a module built with egui
0.35. It has its own workspace and lock file. Treat it as reference code: it uses `unwrap`, has no
input validation, and must not be copied into production crates as it is.

```bash
# macOS. On Linux the library is libmodule.so, on Windows module.dll (neither has been tried).
cd spike
cargo build --release
cp target/release/libmodule.dylib target/release/libmodule_b.dylib   # a second, separate instance
target/release/host "$PWD/target/release/libmodule.dylib" "$PWD/target/release/libmodule_b.dylib"
```

Expect `typed` to show `text="héllo"`, `clicked` to show `svc="svc:héllo"`, and the panic to leave one
module `Failed` and the other `Active`. A `repaint_ms` of 18446744073709551615 means "no repaint".

## Design rules

These hold the design together. Do not break one without asking.

- **No egui type crosses the module boundary.** Only the bytes and `#[repr(C)]` types in
  `pw-abi` do. That crate must not depend on egui.
- **No Rust ABI across the boundary.** No trait objects, `String`, `Vec` or Rust references.
- **Memory is freed by the side that allocated it.** Host functions return data through the caller's
  sink callback.
- **The ABI is additive.** Append to `HostApi`, never reorder or change a field. Check `size` and `abi`
  before using it. A breaking change bumps `abi`.
- **Frames and `HostApi` calls run on the UI thread**, except `request_repaint`.
- **Never discard a `FrameOut`.** Its texture patches are incremental.
- **A panel is drawn only for a reason** (`Panel::reuse`). Anything new that can change what a panel shows
  has to reach `Module::request_redraw`, and needs a test. Otherwise the panel shows old content.
- **Modules are never unloaded.** Keep every `NativePlugin` until the process exits.
- **A module's failure stays in its own panel.** A bad manifest, missing dependency or panic is shown
  to the user and never stops the shell.
- **Everything a module returns is untrusted input.** Validate lengths, indices, texture sizes and IDs
  before painting. This guards against bugs; it is not a sandbox, since modules are native code.
- **Use the published `rustbridge` crates, unmodified.** If something seems to need a change there,
  stop and propose it. Do not fork it or edit its checkout (see "Reference projects").
- **Modules stay outside the shell's workspace.** Most are in one workspace in `modules/`, with one `Cargo.lock`, so that
  they are built quickly. `search`, `scene` and `cluster` need another version of egui, wgpu or Rust, and have a workspace
  and a `Cargo.lock` of their own. At least one has to stay on another egui version. The root manifest must `exclude`
  `spike`, `modules` and each directory in `libs/`. `libs/` holds what several modules share, such as the methods of a
  service with their types (`Method` in `pw-service`). It must not depend on the shell or on egui, and the shell must
  not depend on it. Of the crates here, it uses only `pw-service`.

## FFI safety

Every function crossing the boundary:

1. Is `unsafe extern "C"` with a `# Safety` section.
2. Checks pointers for null, and lengths, before reading.
3. Wraps its body in `catch_unwind`. A panic that reaches the boundary aborts the process.
4. Returns a stable numeric code for errors.

Never set `panic = "abort"` in any profile: it removes all isolation between modules.

**Never call external code while holding a lock or a `RefCell` borrow.** That includes module calls,
host callbacks and logging. Copy out what is needed, release, then call. For the same reason, never
call back into an egui `Context` from inside a `ctx.input(|i| ...)` closure: it takes the lock again
and freezes the window.

The module side has one unavoidable case: a panel calls the host while its own UI state is borrowed.
That is why the host must refuse re-entrant calls with `busy` (see the risks in `PLAN.md`).

## Licensing

- The project is `MIT OR Apache-2.0`, like rustbridge and anyprobe. Workspace crates use
  `license.workspace = true`; each module states it in its own manifest.
- Phase 0 adds `LICENSE-MIT` ("Copyright (c) 2026 James Howard") and `LICENSE-APACHE`.
  Copy the Apache text from rustbridge.
- **Dependencies must be permissive only.** `deny.toml` is an allow-list. MPL, LGPL, GPL, CDDL and EPL
  are left out on purpose. Needing one is a decision for the user, never a silent `exceptions` entry.
- Font files can be under OFL-1.1, decided on 2027-01-01. The Ubuntu font licence is not accepted. One of egui's
  bundled fonts is under it, so `default_fonts` stays off. In `deny.toml`, only `pw-fonts` may have OFL. Another
  crate that brings a font needs an entry of its own in `exceptions`, which the user has to agree to.
- Do not copy code from projects under other licences.
- Modules are outside the workspace, so run `cargo deny check` in each of their workspaces too.

## Toolchain and workspace

- Edition 2024, `resolver = "3"`, `rust-version = "1.95"` (needed by rustbridge 3.2 and egui 0.38).
- Shared versions go in `[workspace.dependencies]`, package fields in `[workspace.package]`, lints in
  `[workspace.lints]`. Every crate has `[lints] workspace = true`. Relax a lint with a scoped
  `#[allow]` and a reason, not a crate-local table. The workspaces of the modules repeat the
  lints in their manifests.
- `Cargo.lock` is committed.
- Starting lints:

```toml
[workspace.lints.rust]
unsafe_op_in_unsafe_fn = "forbid"
missing_debug_implementations = "warn"

[workspace.lints.clippy]
unwrap_used = "warn"
expect_used = "warn"
await_holding_lock = "deny"
undocumented_unsafe_blocks = "warn"
cognitive_complexity = "warn"
exhaustive_enums = "warn"
cast_possible_truncation = "warn"
cast_ptr_alignment = "warn"
```

- `clippy.toml`: `allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`, `msrv = "1.95"`.
- `deny.toml`: it began as a copy of the one of rustbridge. Check changes to its allow-list against the rules above.
- `#![forbid(unsafe_code)]` in every crate that does not need `unsafe`. Only the ABI, host and SDK
  crates should.

## Commands

```bash
cargo xtask run                                           # bundle the modules, open them in the shell
cargo xtask bundle                                        # only bundle them, into target/modules
cargo run --release -p pw-shell -- target/modules         # open the bundles that are there
cargo xtask measure                                       # frame times, memory, startup; about a minute
cargo xtask measure <database>                            # how long charts wait for Postgres (docs/POSTGRES.md)
cargo xtask check                                         # all the checks below, in modules too
scripts/cluster.sh start                                  # three nodes of bulkhead, for trials (docs/CLUSTER.md)
cargo build --workspace
cargo test --workspace --locked
cargo test --locked -- --include-ignored --skip system_keychain   # with Postgres, in modules/source and libs/historian-postgres
cargo test -p pw-host some____test____name                # one test
cargo fmt --all
cargo clippy --workspace --all-targets --locked -- -Dwarnings
cargo deny check
cargo +1.95 check --workspace --all-targets --locked      # MSRV. 1.99 in modules/cluster
RUSTDOCFLAGS="-Dwarnings" cargo doc --workspace --no-deps --locked
```

`cargo xtask bundle` needs `cargo install rustbridge-cli`. Bundles are unsigned unless `--sign-key <path>`
is added; the shell checks signatures only with `--trusted-key <public key file>`.

`cargo xtask bundle` adds the Markdown files that a manifest lists under `docs`, from the module's directory `docs/`.
`crashy` is off until it is turned on in `Tools/Modules…`, which counts from the next start.

The shell saves the notes and layout in the user's application data (on macOS
`~/Library/Application Support/panework`). For trials, use `--state <directory>` to leave those alone. With
`--program programs/historian/program.json`, the shell has another name and icon, and a directory for data of its own.

The crate `panework` supports two egui versions through Cargo features that exclude each other, so
`--all-features` can't be used. The default is `egui-038`. The other one needs its own runs of clippy and
the tests: `-p panework --no-default-features --features egui-035,markdown-035,testing`. `crashy` has the same two
features, for tests that need a module on each version. The features `wgpu`, `markdown` and `testing` are
off by default, and need their own runs too: `-p panework --features wgpu,markdown,testing`. `markdown` is only for egui
0.38, and `markdown-035` for egui 0.35. `testing` has the harness for tests of modules, and is
only for `dev-dependencies`.

`docs/LINUX.md` has the packages and a checklist for the first run on Linux. It also says how to run Vulkan's
validation layers. Do that after changes to canvases or a wgpu version: the tests don't notice every mistake.

**Never set `RUSTFLAGS=-Dwarnings`**: it applies to dependencies too. Pass `-Dwarnings` to clippy.

## Conventions

**Errors.** `thiserror` in library crates, `anyhow` only in binaries and `xtask`. Use `?`: no `unwrap`,
`expect` or `panic!` in production code. The test module `crashy`, which panics on purpose, is the
exception. Do not expose a dependency's error type in a public API.

**Public API.** Default to `pub(crate)`. New public enums and public-field structs are
`#[non_exhaustive]`, except `#[repr(C)]` types and the serialized types in `pw-abi`. No stubs for
later. The SDK is the one place that exposes egui to module authors, on purpose.

**Serialized types.** `postcard` is not self-describing: adding, removing or reordering a field or enum
variant changes the format. Treat that as an ABI change and pin the encoding with a test. `UiEvent` and `UiOutput` can
grow at their end, and so can some messages. The documentation of `pw-abi` says what is possible.

**Unsafe.** Every `unsafe` block has a `// SAFETY:` comment saying why it is sound: what the pointer
refers to, who owns it and how long it lives.

**Style.** Prefer imports over fully qualified paths. Prefer `parking_lot` over `std::sync` locks.
Platform code goes behind `#[cfg(...)]`, and the project must compile on all three systems.

**Tests.**
- Unit tests go in a separate `foo_tests.rs`, registered at the bottom of `foo.rs`:
  ```rust
  #[cfg(test)]
  #[path = "foo_tests.rs"]
  mod foo_tests;
  ```
- Integration tests go in `crates/<crate>/tests/*_tests.rs`.
- Names are `subject____condition____result`, with **four** underscores, as in anyprobe
  (rustbridge uses three). Test files start with `#![allow(non_snake_case)]`.
- Arrange, act, assert, separated by blank lines.
- What a panel shows and does is tested in the module's own `src/panel_tests.rs`, with `panework::testing`. Tests in
  `crates/pw-host/tests` are for the shell, and for several modules together.
- A new rule for what modules may do goes into `pw-rules` if it can, and needs a step in
  `modules/crashy/src/steps.rs`. The harness and the real shell both run that list.
- `rstest` for parameterized tests, `proptest` for properties, `tempfile` for files.
- Anything decoded from a module or a bundle gets a test with arbitrary input: it must never crash or
  hang the shell.
- Keep drawing one frame separate from `eframe::App`, so tests can run real frames on a headless
  `egui::Context`. Tests can't judge how it looks: take a screenshot or ask the user.
- A test that cannot run says why. It does not pass silently.

**Performance.** The target is under 2 ms per frame at p99 for a typical panel, in a release build.
Report measured numbers with the machine they came from. Never invent output or numbers.

**Documentation.** Plain words and short sentences. State limits plainly, and say what was not tested.
No selling and no decorative icons. In `README.md`, `docs/` and rustdoc, describe the project rather
than addressing "you" or saying "we". Known limitations go in `docs/GAPS.md`, user-visible changes in
`CHANGELOG.md`.

## Git

The user controls git.

- Do not run `git init`, `git commit` or `git push`, or create branches, tags or pull requests, unless
  asked.
- Work in modest steps: one feature, fix or doc change each, with its tests and docs. Each step builds
  and passes. Stop after each one so it can be committed.
- When a step is done, `git add` its files by name (once there is a repository) and suggest a message.
- Messages: one plain imperative subject line that says what changes, with no `type:` prefix and no
  trailers. Add a short body only when the reason is not clear.

## Definition of done

- Tests, clippy, `cargo fmt --all -- --check`, `cargo doc`, `cargo deny check` and the MSRV check pass.
- The same checks pass in every module that changed, or that uses a changed SDK or ABI.
- No `unwrap`, `expect` or `panic!` in production code.
- `PLAN.md`, `CHANGELOG.md` and `docs/` match the change.
- What was verified on each system, and what was not, is stated plainly.

## Reference projects

Same author and conventions. Read them for patterns; do not modify them.

- rustbridge (<https://github.com/jrobhoward/rustbridge>, on the Linux computer in `~/github/public/rustbridge`):
  `docs/ARCHITECTURE.md`, `docs/BUNDLE_FORMAT.md`, `docs/PLUGIN_LIFECYCLE.md`,
  `docs/MEMORY_MODEL.md`, `docs/SKILLS.md`, `docs/TESTING_RUST_CONSUMER.md`, and
  `examples/hello-plugin` for binary message handlers.
- anyprobe (<https://github.com/jrobhoward/anyprobe>): lint, CI and documentation conventions.
