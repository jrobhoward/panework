//! Measures frame times, memory and startup with real modules, without a window. Run it with
//! `cargo xtask measure`, which makes release builds of everything. With the name of a Postgres database, it measures only
//! how long charts wait for that. `docs/POSTGRES.md` says how to fill one.
//!
//! Drawing on the screen is not part of the numbers: they end with the triangles for the GPU.
#![forbid(unsafe_code)]

use std::env;
use std::error::Error;
use std::fmt::Write as _;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::{self, Command};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use egui::epaint::Primitive;
use egui::{
    Context, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, RawInput, Rect,
    TouchPhase, UiBuilder, pos2, vec2,
};
use pw_host::{Catalogue, Panel, StateDir, Trust};
use pw_testing::{ModulesDir, button, click};
use rustbridge_bundle::BundleLoader;
use tempfile::TempDir;

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const SIZE: egui::Vec2 = vec2(1024.0, 700.0);
/// Frames before measuring, in which fonts are prepared and animations end.
const WARM_UP: u16 = 120;
const FRAMES: u16 = 3000;
/// Copies of a panel that are open at once.
const COPIES: usize = 20;

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [bundles] => all(Path::new(bundles)),
        // Started by `all`, since memory can only be measured in a new process.
        [bundles, "copies"] => copies(Path::new(bundles)),
        // Alone, for changes to the editor.
        [bundles, "editor"] => editor(Path::new(bundles)),
        [bundles, "database", name] => database(Path::new(bundles), name),
        [bundles, modules, panels] => scale(Path::new(bundles), modules.parse()?, panels.parse()?),
        _ => Err("usage: measure <directory with bundles> [editor | database <name>]".into()),
    }
}

fn all(bundles: &Path) -> Result<()> {
    println!(
        "Time for one frame, {FRAMES} frames each, in ms. The pointer moves in every frame.\n"
    );
    println!("| Panel | Panel p50 | Panel p99 | Panel max | Whole frame p99 |");
    println!("|---|---|---|---|---|");
    frames(bundles, "notes, 20 notes", "notes.main", (20, 500), false)?;
    frames(
        bundles,
        "notes, 20 notes, typing",
        "notes.main",
        (20, 500),
        true,
    )?;
    for (notes, length) in [(10, 500), (100, 500), (1000, 500), (1000, 5000)] {
        let name = format!("search, {notes} notes of {length} characters");
        frames(bundles, &name, "search.results", (notes, length), false)?;
    }

    editor(bundles)?;
    historian(bundles)?;

    println!(
        "\nModules with small panels, all shown at once. Median of 3 processes. The pointer moves in every\n\
         frame, so the module under it draws. The others show their last frame.\n"
    );
    println!(
        "| Modules | Panels each | Find, ms | Load, ms | First frame, ms | Frame p99, ms | Memory, MB |"
    );
    println!("|---|---|---|---|---|---|---|");
    for (modules, panels) in [(0, 0), (1, 1), (5, 1), (20, 1), (1, 5), (1, 20)] {
        let mut runs: Vec<Vec<f64>> = Vec::new();
        for _ in 0..3 {
            let line = in_new_process(bundles, &[&modules.to_string(), &panels.to_string()])?;
            let values = line.split_whitespace().map(str::parse);
            runs.push(values.collect::<std::result::Result<_, _>>()?);
        }
        let mut row = format!("| {modules} | {panels} |");
        for column in 0..5 {
            let mut values: Vec<f64> = runs.iter().map(|run| run[column]).collect();
            values.sort_by(f64::total_cmp);
            write!(row, " {:.1} |", values[1])?;
        }
        println!("{row}");
    }

    println!(
        "\nMemory while {COPIES} copies of a small panel are opened and closed again and again.\n"
    );
    println!("| Round | All open, MB | All closed, MB |");
    println!("|---|---|---|");
    print!("{}", in_new_process(bundles, &["copies"])?);
    Ok(())
}

/// What this program prints with other arguments.
fn in_new_process(bundles: &Path, args: &[&str]) -> Result<String> {
    let mut command = Command::new(env::current_exe()?);
    // On Linux, glibc would keep most of what is freed for later. It is to show what is really in use.
    if args == ["copies"] {
        command.env("MALLOC_MMAP_THRESHOLD_", "65536");
        command.env("MALLOC_TRIM_THRESHOLD_", "65536");
    }
    let output = command.arg(bundles).args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into());
    }
    Ok(String::from_utf8(output.stdout)?)
}

/// Measures one panel that fills the window. `notes` is their number and length.
fn frames(
    bundles: &Path,
    name: &str,
    panel_id: &str,
    (notes, length): (usize, usize),
    typing: bool,
) -> Result<()> {
    let state = TempDir::new()?;
    let text = "Some words to fill a note with. ".repeat(length / 32 + 1);
    let notes: Vec<String> = (1..=notes)
        .map(|id| {
            format!(
                r#"{{"id":{id},"text":"Note {id}\n{}"}}"#,
                &text[..length - 10]
            )
        })
        .collect();
    let notes = format!(
        r#"{{"version":1,"selected":1,"notes":[{}]}}"#,
        notes.join(",")
    );
    let state = StateDir::new(state.path());
    state.write("module-pw.notes.state", notes.as_bytes())?;
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, bundles, Trust::Anyone, Some(state));
    let mut panels = vec![catalogue.create_panel(panel_id)?];
    let mut window = Window::new(ctx);
    // In the editor, for the panel that has one.
    for event in click(pos2(600.0, 300.0)) {
        window.frame(&mut panels, vec![event])?;
    }
    for _ in 0..WARM_UP {
        window.frame(&mut panels, Vec::new())?;
    }
    row(name, &mut window, &mut panels, |frame| {
        let mut events = vec![pointer(frame)];
        if typing && frame % 4 == 0 {
            events.push(Event::Text("a".to_owned()));
        }
        events
    })
}

/// Measures the text editor with a large file.
fn editor(bundles: &Path) -> Result<()> {
    const LINES: u32 = 100_000;
    let dir = TempDir::new()?;
    let path = dir.path().join("large.rs");
    let lines: Vec<String> = (0..LINES)
        .map(|line| match line % 4 {
            0 => format!("/// Adds {line} to a number, and says \"done\"."),
            1 => format!("fn add_{line}(number: u64) -> u64 {{"),
            2 => format!("    number + {line} // as it is"),
            _ => "}".to_owned(),
        })
        .collect();
    fs::write(&path, lines.join("\n"))?;
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, bundles, Trust::Anyone, None);
    // Loading the module is not part of it.
    catalogue.run_command("editor.new")?;
    let start = Instant::now();
    catalogue.open_file(&path)?;
    let opened = ms(start.elapsed());
    let mut panels = vec![catalogue.create_panel("editor.text#2")?];
    let mut window = Window::new(ctx);
    for event in click(pos2(600.0, 300.0)) {
        window.frame(&mut panels, vec![event])?;
    }
    for _ in 0..WARM_UP {
        window.frame(&mut panels, Vec::new())?;
    }
    let name = "editor, 100,000 lines";
    row(name, &mut window, &mut panels, |frame| vec![pointer(frame)])?;
    let before = window.picture;
    row(
        &format!("{name}, scrolling"),
        &mut window,
        &mut panels,
        |frame| {
            // It does not end where it began.
            let delta = vec2(0.0, if frame % 1000 < 600 { -60.0 } else { 60.0 });
            vec![
                pointer(frame),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta,
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Wheel,
                    modifiers: Modifiers::NONE,
                },
            ]
        },
    )?;
    let scrolled = window.picture;
    row(
        &format!("{name}, typing"),
        &mut window,
        &mut panels,
        |frame| {
            let typed = (frame % 4 == 0).then(|| Event::Text("a".to_owned()));
            [pointer(frame)].into_iter().chain(typed).collect()
        },
    )?;
    // Otherwise the numbers would be for a text that stays as it is.
    if before == scrolled || scrolled == window.picture {
        return Err("the text in the editor did not change".into());
    }
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL | Modifiers::COMMAND,
    };
    // For the colours at the end, all lines have to be read again.
    row(
        &format!("{name}, a change at the start, then to the end"),
        &mut window,
        &mut panels,
        |frame| match frame % 20 {
            0 => vec![key(Key::Home), Event::Text("a".to_owned())],
            10 => vec![key(Key::End)],
            _ => vec![pointer(frame)],
        },
    )?;
    eprintln!("Opening the file with 100,000 lines took {opened:.0} ms.");
    Ok(())
}

/// Goes from left to right, again and again.
fn pointer(frame: u16) -> Event {
    Event::PointerMoved(pos2(300.0 + f32::from(frame % 400), 250.0))
}

/// Measures charts and the table of the data historian, each filling the window. The values are calculated.
fn historian(bundles: &Path) -> Result<()> {
    const HOUR: i64 = 3600 * 1_000_000;
    // Some day in 2026, so that all runs show the same.
    const END: i64 = 1_780_000_000 * 1_000_000;
    let boilers = ["Line 1/Boiler", "Line 2/Boiler"].map(|boiler| {
        ["Pressure", "Temperature", "Water level"].map(|name| format!("{boiler}/{name}"))
    });
    let mut tags = boilers.concat();
    tags.extend(["Line 1/Pump A/Speed", "Line 2/Pump A/Speed"].map(str::to_owned));
    for (name, hours) in [("an hour", 1), ("30 days", 30 * 24)] {
        let tags = tags.iter().enumerate();
        let tags = tags.map(|(color, name)| format!(r#"{{"name":"{name}","color":{color}}}"#));
        let tags = tags.collect::<Vec<_>>().join(",");
        let from = END - hours * HOUR;
        let state = TempDir::new()?;
        let charts = format!(r#"{{"trend.chart#1":{{"tags":[{tags}],"from":{from},"to":{END}}}}}"#);
        let state = StateDir::new(state.path());
        state.write("module-pw.trend.state", charts.as_bytes())?;
        let ctx = Context::default();
        let catalogue = Catalogue::scan(&ctx, bundles, Trust::Anyone, Some(state));
        let mut chart = [catalogue.create_panel("trend.chart#1")?];
        let mut table = [catalogue.create_panel("table.main")?];
        let mut window = Window::new(ctx);
        // The source works on a thread. Without values, this would measure an empty chart.
        let wait = |window: &mut Window, panels: &mut [Panel]| -> Result<()> {
            for _ in 0..WARM_UP {
                window.frame(panels, Vec::new())?;
                catalogue.deliver_changes();
                thread::sleep(Duration::from_millis(10));
            }
            Ok(())
        };
        wait(&mut window, &mut chart)?;
        // The table shows the chart that was clicked last.
        for event in click(pos2(600.0, 300.0)) {
            window.frame(&mut chart, vec![event])?;
        }
        wait(&mut window, &mut table)?;
        wait(&mut window, &mut chart)?;
        let title = format!("chart, 8 lines, {name}");
        row(&title, &mut window, &mut chart, |frame| {
            vec![pointer(frame)]
        })?;
        window.frame(&mut chart, vec![button(pos2(300.0, 250.0), true)])?;
        // Every frame that has new values by then has to take them over.
        let title = format!("{title}, moving");
        row(&title, &mut window, &mut chart, |frame| {
            catalogue.deliver_changes();
            vec![pointer(frame)]
        })?;
        window.frame(&mut chart, vec![button(pos2(300.0, 250.0), false)])?;
        wait(&mut window, &mut table)?;
        let title = format!("table, 8 columns, {name}");
        row(&title, &mut window, &mut table, |frame| {
            vec![pointer(frame)]
        })?;
    }
    Ok(())
}

/// Measures how long a chart takes to show new values from a database after another time range was chosen.
fn database(bundles: &Path, name: &str) -> Result<()> {
    const TAGS: [&str; 8] = [
        "Boiler/Pressure",
        "Boiler/Temperature",
        "Boiler/Water level",
        "Pump A/Speed",
        "Pump B/Speed",
        "Tank/Level",
        "Weather/Humidity",
        "Weather/Temperature",
    ];
    /// The buttons of the chart that set its time range.
    const RANGES: [(&str, Pos2); 5] = [
        ("an hour", pos2(32.0, 20.0)),
        ("8 hours", pos2(91.0, 20.0)),
        ("a day", pos2(146.0, 20.0)),
        ("a week", pos2(198.0, 20.0)),
        ("30 days", pos2(261.0, 20.0)),
    ];
    const TIMES: usize = 4;
    let host = env::var("PGHOST").unwrap_or_else(|_| "/var/run/postgresql".to_owned());
    let tags = TAGS.iter().enumerate();
    let tags = tags.map(|(color, tag)| format!(r#"{{"name":"Trial/{tag}","color":{color}}}"#));
    let tags = tags.collect::<Vec<_>>().join(",");
    let to = SystemTime::now().duration_since(UNIX_EPOCH)?;
    let (from, to) = ((to - Duration::from_secs(3600)).as_micros(), to.as_micros());
    let charts = format!(r#"{{"trend.chart#1":{{"tags":[{tags}],"from":{from},"to":{to}}}}}"#);
    let source = format!(
        r#"{{"version":1,"settings":{{"origin":"postgres","postgres":{{"host":"{host}","database":"{name}"}}}}}}"#
    );
    let state = TempDir::new()?;
    let state = StateDir::new(state.path());
    state.write("module-pw.trend.state", charts.as_bytes())?;
    state.write("module-pw.source.state", source.as_bytes())?;
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, bundles, Trust::Anyone, Some(state));
    let mut chart = [catalogue.create_panel("trend.chart#1")?];
    let mut window = Window::new(ctx);
    // Goes on for a while after the last change. An answer that is slower than that would be missed.
    let mut settle = |events: Vec<Event>| -> Result<Duration> {
        let start = Instant::now();
        let mut last = start;
        window.frame(&mut chart, events)?;
        while last.elapsed() < Duration::from_millis(1500) {
            thread::sleep(Duration::from_millis(16));
            catalogue.deliver_changes();
            let before = window.picture;
            window.frame(&mut chart, Vec::new())?;
            if window.picture != before {
                last = Instant::now();
            }
        }
        Ok(last - start)
    };
    settle(Vec::new())?;
    if let Some(problem) = catalogue.status_text() {
        return Err(problem.into());
    }

    println!(
        "Time from a click on a time range until a chart of 8 tags stands still with its new values, in ms. {TIMES} \
         times\neach, with 60 frames a second. The first one is listed apart, since the server may have to read from \
         the disk.\n"
    );
    println!("| Time range | First | Median of the others | Max of the others |");
    println!("|---|---|---|---|");
    for (index, (title, button)) in RANGES.into_iter().enumerate() {
        let (_, other) = RANGES[(index + 2) % RANGES.len()];
        let mut times = Vec::new();
        for _ in 0..TIMES {
            settle(click(other).into_iter().collect())?;
            times.push(settle(click(button).into_iter().collect())?);
        }
        let first = times.remove(0);
        times.sort_unstable();
        println!(
            "| {title} | {:.0} | {:.0} | {:.0} |",
            ms(first),
            ms(times[times.len() / 2]),
            ms(times[times.len() - 1]),
        );
    }
    Ok(())
}

/// Measures panels that are ready, and prints a row of the first table.
fn row(
    name: &str,
    window: &mut Window,
    panels: &mut [Panel],
    mut events: impl FnMut(u16) -> Vec<Event>,
) -> Result<()> {
    let mut times = Vec::new();
    for frame in 0..FRAMES {
        times.push(window.frame(panels, events(frame))?);
    }
    let (mut panel, mut whole): (Vec<Duration>, Vec<Duration>) = times.into_iter().unzip();
    panel.sort_unstable();
    whole.sort_unstable();
    let last = panel.len() - 1;
    println!(
        "| {name} | {:.2} | {:.2} | {:.2} | {:.2} |",
        ms(panel[last / 2]),
        ms(panel[last * 99 / 100]),
        ms(panel[last]),
        ms(whole[last * 99 / 100]),
    );
    Ok(())
}

/// Measures many small panels, and prints the numbers for `all`.
fn scale(bundles: &Path, modules: usize, panels: usize) -> Result<()> {
    let dir = bundle_copies(bundles, modules, panels)?;
    let ctx = Context::default();
    // egui loads its own fonts in the first frame. That is not the modules' doing.
    let mut window = Window::new(ctx);
    window.frame(&mut [], Vec::new())?;

    let start = Instant::now();
    let catalogue = Catalogue::scan(&window.ctx, dir.path(), Trust::Anyone, None);
    let find = start.elapsed();
    if let Some(problem) = catalogue.problems().first() {
        return Err(problem.to_string().into());
    }
    let start = Instant::now();
    let ids = catalogue.manifests().flat_map(|m| &m.contributes.panels);
    let created: std::result::Result<Vec<Panel>, _> =
        ids.map(|panel| catalogue.create_panel(&panel.id)).collect();
    let mut created = created?;
    let load = start.elapsed();
    let (_, first) = window.frame(&mut created, Vec::new())?;
    for _ in 0..WARM_UP {
        window.frame(&mut created, Vec::new())?;
    }
    let mut times = Vec::new();
    for frame in 0..1000_u16 {
        let x = f32::from(frame % 1000);
        times.push(
            window
                .frame(&mut created, vec![Event::PointerMoved(pos2(x, 250.0))])?
                .1,
        );
    }
    times.sort_unstable();
    println!(
        "{} {} {} {} {}",
        ms(find),
        ms(load),
        ms(first),
        ms(times[times.len() * 99 / 100]),
        memory_mb()?
    );
    Ok(())
}

/// Prints how much memory there is with copies of a panel open, and after they were closed.
fn copies(bundles: &Path) -> Result<()> {
    let manifest = r#"{ "manifest_version": 1, "id": "m", "version": "1.0.0", "abi": 2, "contributes": {
        "commands": [{ "id": "m.open-copy", "title": "Open" }],
        "panels": [{ "id": "m.main", "title": "Main" }, { "id": "m.copies", "title": "Copies", "many": true }]
    } }"#;
    let unpacked = TempDir::new()?;
    let library = crashy(bundles, &unpacked)?;
    let dir = ModulesDir::new().with_bundle("m", manifest, &library);
    let ctx = Context::default();
    let catalogue = Catalogue::scan(&ctx, dir.path(), Trust::Anyone, None);
    let mut window = Window::new(ctx);
    let mut main = vec![catalogue.create_panel("m.main")?];
    for _ in 0..WARM_UP {
        window.frame(&mut main, Vec::new())?;
    }
    println!("| before | | {:.1} |", memory_mb()?);
    for round in 1..=50 {
        for _ in 0..COPIES {
            catalogue.run_command("m.open-copy")?;
        }
        let ids = catalogue.take_panels_to_show();
        let panels: std::result::Result<Vec<Panel>, _> =
            ids.iter().map(|id| catalogue.create_panel(id)).collect();
        let mut panels = panels?;
        for _ in 0..10 {
            window.frame(&mut panels, Vec::new())?;
        }
        let open = memory_mb()?;
        drop(panels);
        for id in ids {
            catalogue.close_panel(&id);
        }
        for _ in 0..10 {
            window.frame(&mut main, Vec::new())?;
        }
        if [1, 2, 5, 10, 20, 50].contains(&round) {
            println!("| {round} | {open:.1} | {:.1} |", memory_mb()?);
        }
    }
    Ok(())
}

/// Unpacks the library of the `crashy` module.
fn crashy(bundles: &Path, to: &TempDir) -> Result<PathBuf> {
    let mut bundle = BundleLoader::open(bundles.join("crashy.rbp"))?;
    Ok(bundle.extract_library_for_current_platform(to.path())?)
}

/// Bundles the library of the `crashy` module several times, under different IDs. It draws the same for
/// any panel ID.
fn bundle_copies(bundles: &Path, modules: usize, panels: usize) -> Result<ModulesDir> {
    let unpacked = TempDir::new()?;
    let library = crashy(bundles, &unpacked)?;
    let mut dir = ModulesDir::new();
    for module in 0..modules {
        let panels: Vec<String> = (0..panels)
            .map(|panel| format!(r#"{{"id":"m{module}.p{panel}","title":"Panel"}}"#))
            .collect();
        let manifest = format!(
            r#"{{"manifest_version":1,"id":"m{module}","version":"1.0.0","abi":2,
                "contributes":{{"panels":[{}]}}}}"#,
            panels.join(",")
        );
        dir = dir.with_bundle(&format!("m{module}"), &manifest, &library);
    }
    Ok(dir)
}

struct Window {
    ctx: Context,
    time: f64,
    /// Stands for what was drawn last. It is the same number if that looks the same.
    picture: u64,
}

impl Window {
    fn new(ctx: Context) -> Self {
        Self {
            ctx,
            time: 0.0,
            picture: 0,
        }
    }

    /// Draws the panels in a grid. Returns the time for the panels, and for the whole frame up to and
    /// including the triangles.
    fn frame(&mut self, panels: &mut [Panel], events: Vec<Event>) -> Result<(Duration, Duration)> {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            focused: true,
            max_texture_side: Some(16 * 1024),
            events,
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(input.viewport_id).or_default();
        viewport.native_pixels_per_point = Some(2.0);
        let columns: u16 = if panels.len() > 1 { 5 } else { 1 };
        let rows = u16::try_from(panels.len())?.div_ceil(columns).max(1);
        let cell = SIZE / vec2(columns.into(), rows.into());
        let mut in_panels = Duration::ZERO;
        let start = Instant::now();
        let output = self.ctx.run_ui(input, |ui| {
            let start = Instant::now();
            for (index, panel) in (0_u16..).zip(panels.iter_mut()) {
                let place = vec2((index % columns).into(), (index / columns).into());
                let rect = Rect::from_min_size((place * cell).to_pos2(), cell);
                panel.show(&mut ui.new_child(UiBuilder::new().max_rect(rect)));
            }
            in_panels += start.elapsed();
        });
        let mut output = output;
        output.textures_delta.clear();
        let triangles = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        let whole = start.elapsed();
        let mut picture = DefaultHasher::new();
        for primitive in &triangles {
            if let Primitive::Mesh(mesh) = &primitive.primitive {
                for vertex in &mesh.vertices {
                    let place = [vertex.pos.x, vertex.pos.y].map(f32::to_bits);
                    (place, vertex.color).hash(&mut picture);
                }
            }
        }
        self.picture = picture.finish();
        // An empty frame would make the numbers meaningless.
        if triangles.is_empty() && !panels.is_empty() {
            return Err("nothing was drawn".into());
        }
        match panels.iter().find_map(Panel::error) {
            Some(error) => Err(error.to_string().into()),
            None => Ok((in_panels, whole)),
        }
    }
}

fn ms(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Memory of this process that no other one shares, on macOS. Elsewhere, the resident set, which Windows calls the
/// working set.
fn memory_mb() -> Result<f64> {
    let id = process::id().to_string();
    if cfg!(target_os = "macos") {
        let output = Command::new("footprint")
            .args(["-f", "bytes", &id])
            .output()?;
        let text = String::from_utf8(output.stdout)?;
        let mut words = text
            .split_whitespace()
            .skip_while(|word| *word != "Footprint:");
        let bytes: f64 = words.nth(1).ok_or("footprint printed no number")?.parse()?;
        return Ok(bytes / 1e6);
    }
    if cfg!(windows) {
        let script = format!("(Get-Process -Id {id}).WorkingSet64");
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", &script])
            .output()?;
        let bytes: f64 = String::from_utf8(output.stdout)?.trim().parse()?;
        return Ok(bytes / 1e6);
    }
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &id])
        .output()?;
    let kilobytes: f64 = String::from_utf8(output.stdout)?.trim().parse()?;
    Ok(kilobytes * 1024.0 / 1e6)
}
