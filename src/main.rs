use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::ExitCode;

use anyhow::{Context, bail};
use teenager::examples::EXAMPLES;
use teenager::{ChoreState, Interpreter, RunConfig, inspect_source, parse_program, studio};

fn main() -> ExitCode {
    match try_main() {
        Ok(code) => code,
        Err(err) => {
            eprintln!("teenager: {err:#}");
            ExitCode::from(2)
        }
    }
}

fn try_main() -> anyhow::Result<ExitCode> {
    let mut args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        return run_repl(RunConfig::default(), false);
    }

    let mut headphones = false;
    let mut grounded = false;
    let mut host = "127.0.0.1".to_string();
    let mut port_override: Option<u16> = None;

    let mut positional = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-h" | "--help" | "help" => {
                print_help();
                return Ok(ExitCode::SUCCESS);
            }
            "-V" | "--version" | "version" => {
                println!("teenager {}", teenager::version());
                return Ok(ExitCode::SUCCESS);
            }
            "--headphones" => headphones = true,
            "--ground" => grounded = true,
            "--host" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    bail!("`--host` expects an address");
                };
                host.clone_from(val);
            }
            "--port" => {
                i += 1;
                let Some(val) = args.get(i) else {
                    bail!("`--port` expects a port number");
                };
                port_override = Some(val.parse::<u16>().context("invalid `--port` number")?);
            }
            flag if flag.starts_with('-') => {
                bail!("unknown flag `{flag}` (try `teenager --help`)");
            }
            _ => positional.push(std::mem::take(&mut args[i])),
        }
        i += 1;
    }

    let config = RunConfig { grounded };

    if positional.is_empty() {
        return run_repl(config, headphones);
    }

    match positional[0].as_str() {
        "run" => {
            let Some(path) = positional.get(1) else {
                bail!("`teenager run` needs a `.teen` file path");
            };
            run_file(path, config, headphones)
        }
        "eval" => {
            let Some(code) = positional.get(1) else {
                bail!("`teenager eval` needs a code string");
            };
            Ok(execute_snippet("<eval>", code, config, headphones))
        }
        "check" => {
            let Some(path) = positional.get(1) else {
                bail!("`teenager check` needs a `.teen` file path");
            };
            check_file(path)
        }
        "repl" => run_repl(config, headphones),
        "examples" => {
            for ex in EXAMPLES {
                println!("{:<20} {}", ex.slug, ex.summary);
            }
            Ok(ExitCode::SUCCESS)
        }
        "studio" => {
            let port = match port_override {
                Some(p) => p,
                None => match env::var("PORT") {
                    Ok(raw) => raw
                        .parse::<u16>()
                        .with_context(|| format!("invalid PORT={raw:?}"))?,
                    Err(_) => {
                        bail!(
                            "missing port: run via `portal run -- teenager studio` or pass `--port`"
                        )
                    }
                },
            };
            studio::serve(&host, port)?;
            Ok(ExitCode::SUCCESS)
        }
        maybe_file => run_file(maybe_file, config, headphones),
    }
}

fn run_file(
    path: impl AsRef<Path>,
    config: RunConfig,
    headphones: bool,
) -> anyhow::Result<ExitCode> {
    let path_ref = path.as_ref();
    let display = path_ref.display().to_string();
    let source = fs::read_to_string(path_ref)
        .with_context(|| format!("couldn't open `{display}` (did the dog eat it?)"))?;
    Ok(execute_snippet(&display, &source, config, headphones))
}

fn check_file(path: impl AsRef<Path>) -> anyhow::Result<ExitCode> {
    let path_ref = path.as_ref();
    let display = path_ref.display().to_string();
    let source =
        fs::read_to_string(path_ref).with_context(|| format!("couldn't read `{display}`"))?;
    match parse_program(&source) {
        Ok(prog) => {
            println!(
                "k, skimmed `{display}` ({} top-level statement(s)). didn't actually do any of it though.",
                prog.stmts.len()
            );
            Ok(ExitCode::SUCCESS)
        }
        Err(err) => {
            eprintln!("{}", err.format_diagnostic(&display, &source));
            Ok(ExitCode::from(1))
        }
    }
}

fn execute_snippet(name: &str, source: &str, config: RunConfig, headphones: bool) -> ExitCode {
    let outcome = inspect_source(name, source, config);

    if !headphones {
        for entry in &outcome.report.backtalk {
            eprintln!(
                "[{} {:>3}/100] {}",
                entry.mood.label(),
                entry.patience,
                entry.message
            );
        }
    }

    for line in &outcome.report.stdout {
        println!("{line}");
    }

    if let Some(diag) = outcome.diagnostic {
        eprintln!("{diag}");
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

fn run_repl(config: RunConfig, headphones: bool) -> anyhow::Result<ExitCode> {
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut interp = Interpreter::new(config);

    eprintln!(
        "teenager {} — type code, `:floor`, `:mood`, `:cram`, `:help`, or `:quit`.",
        teenager::version()
    );

    let mut reader = stdin.lock();
    let mut line = String::new();
    loop {
        line.clear();
        print!("teenager [{}]> ", interp.mood().label());
        stdout.flush()?;
        if reader.read_line(&mut line)? == 0 {
            eprintln!("\nk bye.");
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        match trimmed {
            ":q" | ":quit" | ":exit" => {
                eprintln!("finally. leaving.");
                break;
            }
            ":help" => {
                println!(
                    "commands: :floor (inspect stalled chores), :mood (patience meter), :cram (force all), :quit"
                );
                continue;
            }
            ":mood" => {
                let snap = interp.snapshot_report();
                println!(
                    "mood: {} ({}/100 patience, {}m screen time)",
                    snap.mood.label(),
                    snap.patience,
                    snap.screen_time_mins
                );
                continue;
            }
            ":floor" => {
                let snap = interp.snapshot_report();
                let open: Vec<_> = snap
                    .floor
                    .iter()
                    .filter(|r| r.state == ChoreState::OnTheFloor)
                    .collect();
                if open.is_empty() {
                    println!("bedroom floor is shockingly clear.");
                } else {
                    for rec in open {
                        println!(" - {} (line {}): \"{}\"", rec.label, rec.line, rec.excuse);
                    }
                }
                continue;
            }
            ":cram" => {
                match interp.eval_repl_line("please cram") {
                    Ok(rep) => print_repl_turn(&rep, headphones),
                    Err(err) => eprintln!("{}", err.format_diagnostic("<repl>", "please cram")),
                }
                continue;
            }
            _ => {}
        }

        match interp.eval_repl_line(trimmed) {
            Ok(rep) => print_repl_turn(&rep, headphones),
            Err(err) => eprintln!("{}", err.format_diagnostic("<repl>", trimmed)),
        }
    }

    Ok(ExitCode::SUCCESS)
}

fn print_repl_turn(rep: &teenager::RunReport, headphones: bool) {
    if !headphones {
        for entry in &rep.backtalk {
            eprintln!(
                "[{} {:>3}/100] {}",
                entry.mood.label(),
                entry.patience,
                entry.message
            );
        }
    }
    for out in &rep.stdout {
        println!("{out}");
    }
    if let Some(val) = &rep.last_value {
        println!("=> {val}");
    }
}

fn print_help() {
    println!(
        "\
teenager {} — a programming language that procrastinates and talks back

usage:
  teenager [file.teen] [--headphones] [--ground]
  teenager run <file.teen> [--headphones] [--ground]
  teenager eval \"<code>\" [--headphones] [--ground]
  teenager check <file.teen>
  teenager repl [--headphones] [--ground]
  teenager examples
  teenager studio [--host 127.0.0.1] [--port <port>]

flags:
  --headphones   mute eye-rolls and backtalk on stderr
  --ground       disable lazy procrastination and force every chore immediately
  -h, --help     show this help
  -V, --version  print version",
        teenager::version()
    );
}
